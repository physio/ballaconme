//! The choreography store as one JSON file per video source id.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use choreography::{Cast, ChoreographyStore, ChoreographyStoreError, VideoSourceId};

use crate::format;

/// The longest readable part of a file name, before its hash.
const MAX_READABLE_NAME: usize = 48;

/// A choreography store that keeps one JSON file per video source id in a folder.
///
/// File names are derived from the video source id: a readable part, for whoever looks into
/// the folder, and a hash of the whole id, to keep different ids apart. The id itself is also
/// stored in the file, so that a file is never mistaken for another source's. A file is
/// replaced in one step, so a crash while saving never leaves a half-written cast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonChoreographyStore {
    folder: PathBuf,
}

impl JsonChoreographyStore {
    /// A store in `folder`. The folder is created when the first cast is saved.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// The folder that holds the choreography files.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The file that holds the cast of `source`.
    #[must_use]
    pub fn path_of(&self, source: &VideoSourceId) -> PathBuf {
        self.folder.join(file_name(source))
    }
}

impl ChoreographyStore for JsonChoreographyStore {
    fn load(&self, source: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError> {
        let path = self.path_of(source);
        let json = match fs::read(&path) {
            Ok(json) => json,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(unavailable("cannot read", &path, &error)),
        };
        format::decode(source, &json)
    }

    fn save(&self, source: &VideoSourceId, cast: &Cast) -> Result<(), ChoreographyStoreError> {
        let json = format::encode(source, cast)?;
        fs::create_dir_all(&self.folder)
            .map_err(|error| unavailable("cannot create", &self.folder, &error))?;
        let path = self.path_of(source);
        let partial = path.with_extension("json.partial");
        fs::write(&partial, json).map_err(|error| {
            let _ = fs::remove_file(&partial);
            unavailable("cannot write", &partial, &error)
        })?;
        fs::rename(&partial, &path).map_err(|error| {
            let _ = fs::remove_file(&partial);
            unavailable("cannot replace", &path, &error)
        })
    }
}

fn unavailable(action: &str, path: &Path, error: &io::Error) -> ChoreographyStoreError {
    ChoreographyStoreError::Unavailable(format!("{action} {}: {error}", path.display()))
}

/// A file name for `source` that is valid on every operating system: the id with anything
/// but ASCII letters, digits and `-` replaced by `_`, shortened, then the id's hash.
fn file_name(source: &VideoSourceId) -> String {
    let readable: String = source
        .as_str()
        .chars()
        .take(MAX_READABLE_NAME)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "{readable}-{:016x}.json",
        fnv1a_64(source.as_str().as_bytes())
    )
}

/// The 64-bit FNV-1a hash of `bytes`. Unlike the standard library's hasher, it never changes
/// between Rust versions, so file names stay the same across updates.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes.iter().fold(OFFSET_BASIS, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{TestFolder, cast_with_two_candidates, source, source_of};

    #[test]
    fn round_trips_a_cast_through_a_file() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        assert_eq!(store.load(&source()), Ok(Some(cast_with_two_candidates())));
    }

    #[test]
    fn remembers_the_reference_mirroring_the_teacher_chose_last() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let mut cast = cast_with_two_candidates();
        store.save(&source(), &cast).unwrap();
        cast.choose_reference_mirroring(choreography::ReferenceMirroring::AsIs);
        store.save(&source(), &cast).unwrap();
        let loaded = store.load(&source()).unwrap().unwrap();
        assert_eq!(
            loaded.reference_mirroring(),
            choreography::ReferenceMirroring::AsIs
        );
        assert_eq!(loaded, cast);
    }

    #[test]
    fn finds_nothing_for_a_source_never_saved() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        assert_eq!(store.load(&source()), Ok(None));
        assert!(
            !folder.path().exists(),
            "loading does not create the folder"
        );
    }

    #[test]
    fn creates_the_folder_on_the_first_save() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path().join("nested").join("deeper"));
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        assert!(store.path_of(&source()).is_file());
        assert_eq!(store.folder(), folder.path().join("nested").join("deeper"));
    }

    #[test]
    fn replaces_an_earlier_cast_and_leaves_no_partial_file() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let first = crate::test_support::single_candidate_cast(0.3);
        store.save(&source(), &first).unwrap();
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        assert_eq!(store.load(&source()), Ok(Some(cast_with_two_candidates())));
        assert_eq!(folder.entries(), vec![file_name(&source())]);
    }

    #[test]
    fn keeps_casts_of_different_sources_apart() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let other = source_of("https://youtu.be/aEOgKkd-4mM");
        let other_cast = crate::test_support::single_candidate_cast(0.7);
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        store.save(&other, &other_cast).unwrap();
        assert_eq!(store.load(&source()), Ok(Some(cast_with_two_candidates())));
        assert_eq!(store.load(&other), Ok(Some(other_cast)));
        assert_eq!(folder.entries().len(), 2);
    }

    #[test]
    fn reports_a_newer_version_in_the_file() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        fs::create_dir_all(folder.path()).unwrap();
        fs::write(
            store.path_of(&source()),
            br#"{"format_version": 3, "video_source": "youtube:cK-nxKOJUY8"}"#,
        )
        .unwrap();
        assert_eq!(
            store.load(&source()),
            Err(ChoreographyStoreError::UnsupportedVersion(3))
        );
    }

    #[test]
    fn treats_a_file_of_an_older_version_as_missing_and_replaces_it() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        fs::create_dir_all(folder.path()).unwrap();
        let path = store.path_of(&source());
        fs::write(
            &path,
            br#"{"format_version": 1, "video_source": "youtube:cK-nxKOJUY8", "samples": []}"#,
        )
        .unwrap();
        assert_eq!(store.load(&source()), Ok(None));
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        assert_eq!(store.load(&source()), Ok(Some(cast_with_two_candidates())));
    }

    #[test]
    fn reports_a_corrupted_file() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        let path = store.path_of(&source());
        let mut json = fs::read(&path).unwrap();
        json.truncate(json.len() - 10);
        fs::write(&path, json).unwrap();
        assert!(matches!(
            store.load(&source()),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn treats_a_file_of_another_source_with_the_same_name_as_missing() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let other = source_of("https://youtu.be/aEOgKkd-4mM");
        store.save(&other, &cast_with_two_candidates()).unwrap();
        // Simulate a hash collision: the other source's file sits under this source's name.
        fs::rename(store.path_of(&other), store.path_of(&source())).unwrap();
        assert_eq!(store.load(&source()), Ok(None));
    }

    #[test]
    fn reports_storage_that_cannot_be_written() {
        let folder = TestFolder::new();
        fs::create_dir_all(folder.path()).unwrap();
        let blocker = folder.path().join("not-a-folder");
        fs::write(&blocker, b"").unwrap();
        let store = JsonChoreographyStore::new(&blocker);
        assert!(matches!(
            store.save(&source(), &cast_with_two_candidates()),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
    }

    #[test]
    fn reports_storage_that_cannot_be_read() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        // A folder where the file should be cannot be read as a file.
        fs::create_dir_all(store.path_of(&source())).unwrap();
        assert!(matches!(
            store.load(&source()),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
    }

    #[test]
    fn reports_a_file_that_cannot_be_replaced() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        // A non-empty folder where the file should be cannot be replaced by a file.
        fs::create_dir_all(store.path_of(&source()).join("inside")).unwrap();
        assert!(matches!(
            store.save(&source(), &cast_with_two_candidates()),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
        let partial = store.path_of(&source()).with_extension("json.partial");
        assert!(!partial.exists(), "the partial file is removed");
    }

    #[test]
    fn names_files_after_the_source_safely_and_deterministically() {
        let name = file_name(&source());
        assert_eq!(name, file_name(&source()));
        assert!(name.starts_with("youtube_cK-nxKOJUY8-"), "{name}");
        assert!(
            Path::new(&name)
                .extension()
                .is_some_and(|extension| extension == "json")
        );
        let generic = file_name(&source_of("https://example.com/a/b?c=d:e*f|g\"h<i>j"));
        assert!(
            generic
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')),
            "{generic}"
        );
    }

    #[test]
    fn gives_different_sources_with_the_same_readable_part_different_names() {
        let first = source_of("https://example.com/a?b");
        let second = source_of("https://example.com/a_b");
        assert_ne!(file_name(&first), file_name(&second));
    }

    #[test]
    fn keeps_file_names_short_for_long_addresses() {
        let long = source_of(&format!("https://example.com/{}", "x".repeat(1500)));
        let name = file_name(&long);
        assert_eq!(name.len(), MAX_READABLE_NAME + 1 + 16 + ".json".len());
    }

    #[test]
    fn hashes_with_the_published_fnv_1a_values() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }
}
