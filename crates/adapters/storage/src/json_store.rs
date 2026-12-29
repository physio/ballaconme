//! The choreography store as one JSON file per video source id.

use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};

use choreography::{
    Cast, ChoreographyStore, ChoreographyStoreError, StoredCasts, VideoSourceId, VideoThumbnail,
};

use crate::format;

/// The longest readable part of a file name, before its hash.
const MAX_READABLE_NAME: usize = 48;

/// A choreography store that keeps one JSON file per video source id in a folder.
///
/// File names are derived from the video source id: a readable part, for whoever looks into
/// the folder, and a hash of the whole id, to keep different ids apart. The id itself is also
/// stored in the file, so that a file is never mistaken for another source's. A file is
/// replaced in one step, so a crash while saving never leaves a half-written cast.
///
/// Listing reads every `.json` file of the folder, in file name order; a file whose name is not
/// the one its video source id gives (renamed or copied by hand) is reported, not listed, since
/// it could be neither loaded nor deleted under that id.
///
/// The video thumbnail of a cast is a `.jpg` file next to it, with the same name: it is
/// replaced in one step too, read back only up to [`VideoThumbnail::MAX_BYTES`] and checked,
/// and deleted with the cast.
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

    /// The file that holds the video thumbnail of `source`, next to its cast.
    #[must_use]
    pub fn thumbnail_path_of(&self, source: &VideoSourceId) -> PathBuf {
        self.path_of(source).with_extension("jpg")
    }

    /// Writes `bytes` to `path` in one step: into a partial file first, then renamed.
    fn replace(&self, path: &Path, bytes: &[u8]) -> Result<(), ChoreographyStoreError> {
        fs::create_dir_all(&self.folder)
            .map_err(|error| unavailable("cannot create", &self.folder, &error))?;
        let mut partial = path.as_os_str().to_owned();
        partial.push(".partial");
        let partial = PathBuf::from(partial);
        fs::write(&partial, bytes).map_err(|error| {
            let _ = fs::remove_file(&partial);
            unavailable("cannot write", &partial, &error)
        })?;
        fs::rename(&partial, path).map_err(|error| {
            let _ = fs::remove_file(&partial);
            unavailable("cannot replace", path, &error)
        })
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
        self.replace(&self.path_of(source), &json)
    }

    fn list(&self) -> Result<StoredCasts, ChoreographyStoreError> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(StoredCasts::default());
            }
            Err(error) => return Err(unavailable("cannot list", &self.folder, &error)),
        };
        let mut names: Vec<String> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| unavailable("cannot list", &self.folder, &error))?;
            let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
            if let Some(name) = entry.file_name().to_str()
                && is_file
                && Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension == "json")
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        let mut casts = Vec::new();
        let mut problems = Vec::new();
        for name in names {
            match self.read_entry(&name) {
                Ok(Some(entry)) => casts.push(entry),
                Ok(None) => {}
                Err(problem) => problems.push(problem),
            }
        }
        Ok(StoredCasts::new(casts, problems))
    }

    /// Whether the file of `source` is there, without reading it: a page of the community
    /// library asks it for each of its entries.
    fn contains(&self, source: &VideoSourceId) -> bool {
        self.path_of(source).is_file()
    }

    fn delete(&self, source: &VideoSourceId) -> Result<(), ChoreographyStoreError> {
        // The thumbnail first: when it cannot be deleted, the entry is still whole.
        remove_if_present(&self.thumbnail_path_of(source))?;
        remove_if_present(&self.path_of(source))
    }

    fn save_thumbnail(
        &self,
        source: &VideoSourceId,
        thumbnail: &VideoThumbnail,
    ) -> Result<(), ChoreographyStoreError> {
        self.replace(&self.thumbnail_path_of(source), thumbnail.as_jpeg())
    }

    fn load_thumbnail(
        &self,
        source: &VideoSourceId,
    ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError> {
        let path = self.thumbnail_path_of(source);
        let file = match fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(unavailable("cannot read", &path, &error)),
        };
        // One byte more than a thumbnail may hold, so that a larger file is told apart
        // without reading it all.
        let limit = u64::try_from(VideoThumbnail::MAX_BYTES).map_or(u64::MAX, |max| max + 1);
        let mut jpeg = Vec::new();
        file.take(limit)
            .read_to_end(&mut jpeg)
            .map_err(|error| unavailable("cannot read", &path, &error))?;
        VideoThumbnail::from_jpeg(jpeg).map(Some).map_err(|error| {
            ChoreographyStoreError::Corrupted(format!("{}: {error}", path.display()))
        })
    }
}

/// Deletes the file at `path`, if there is one.
fn remove_if_present(path: &Path) -> Result<(), ChoreographyStoreError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(unavailable("cannot delete", path, &error)),
    }
}

impl JsonChoreographyStore {
    /// The entry in the file `name` of the folder, or `None` when it is of an older format.
    fn read_entry(
        &self,
        name: &str,
    ) -> Result<Option<(VideoSourceId, Cast)>, ChoreographyStoreError> {
        let path = self.folder.join(name);
        let json = fs::read(&path).map_err(|error| unavailable("cannot read", &path, &error))?;
        let in_file = |problem: ChoreographyStoreError| match problem {
            ChoreographyStoreError::Corrupted(detail) => {
                ChoreographyStoreError::Corrupted(format!("{}: {detail}", path.display()))
            }
            other => other,
        };
        let Some((source, cast)) = format::decode_entry(&json).map_err(in_file)? else {
            return Ok(None);
        };
        if file_name(&source) != name {
            return Err(in_file(ChoreographyStoreError::Corrupted(format!(
                "it holds {source}, whose file is {}",
                file_name(&source)
            ))));
        }
        Ok(Some((source, cast)))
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
    use crate::test_support::{
        TestFolder, cast_with_two_candidates, described_cast, jpeg_of, source, source_of,
    };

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
    fn remembers_the_candidates_the_teacher_joined_and_lists_them_joined() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store
            .save(&source(), &crate::test_support::joined_cast())
            .unwrap();
        let loaded = store.load(&source()).unwrap().unwrap();
        assert_eq!(loaded, crate::test_support::joined_cast());
        let listed = store.list().unwrap();
        assert_eq!(listed.casts()[0].1.joins().len(), 1);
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
    fn lists_nothing_when_the_folder_does_not_exist_yet() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        assert_eq!(store.list(), Ok(StoredCasts::default()));
        assert!(
            !folder.path().exists(),
            "listing does not create the folder"
        );
    }

    #[test]
    fn lists_every_stored_cast_with_its_source() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let other = source_of("https://example.com/dance.mp4");
        let other_cast = crate::test_support::single_candidate_cast(0.7);
        store.save(&source(), &described_cast()).unwrap();
        store.save(&other, &other_cast).unwrap();
        let listed = store.list().unwrap();
        let mut casts = listed.casts().to_vec();
        casts.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(casts, [(other, other_cast), (source(), described_cast())]);
        assert_eq!(listed.problems(), &[]);
    }

    #[test]
    fn lists_the_readable_casts_and_reports_the_damaged_ones() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        let damaged = source_of("https://example.com/damaged");
        fs::write(store.path_of(&damaged), b"{ not json").unwrap();
        let newer = source_of("https://example.com/newer");
        fs::write(store.path_of(&newer), br#"{"format_version": 9}"#).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.casts(), &[(source(), cast_with_two_candidates())]);
        assert_eq!(listed.problems().len(), 2);
        assert!(listed.problems().iter().any(|problem| matches!(
            problem,
            ChoreographyStoreError::Corrupted(detail) if detail.contains("example_com_damaged")
        )));
        assert!(
            listed
                .problems()
                .contains(&ChoreographyStoreError::UnsupportedVersion(9))
        );
    }

    #[test]
    fn leaves_out_files_of_an_older_version_and_anything_but_cast_files() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        let old = source_of("https://example.com/old");
        fs::write(
            store.path_of(&old),
            br#"{"format_version": 1, "video_source": "url:https://example.com/old"}"#,
        )
        .unwrap();
        fs::write(folder.path().join("notes.txt"), b"hello").unwrap();
        fs::write(folder.path().join("left.json.partial"), b"{").unwrap();
        fs::create_dir_all(folder.path().join("folder.json")).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.casts().len(), 1);
        assert_eq!(listed.problems(), &[]);
    }

    #[test]
    fn reports_a_cast_file_under_another_name() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        fs::rename(store.path_of(&source()), folder.path().join("copy.json")).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.casts(), &[]);
        assert!(matches!(
            &listed.problems()[0],
            ChoreographyStoreError::Corrupted(detail) if detail.contains("youtube:cK-nxKOJUY8")
        ));
    }

    #[test]
    fn reports_a_store_that_cannot_be_listed() {
        let folder = TestFolder::new();
        fs::create_dir_all(folder.path()).unwrap();
        let blocker = folder.path().join("not-a-folder");
        fs::write(&blocker, b"").unwrap();
        let store = JsonChoreographyStore::new(&blocker);
        assert!(matches!(
            store.list(),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
    }

    #[test]
    fn deletes_a_stored_cast_and_only_that_one() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let other = source_of("https://example.com/dance.mp4");
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        store.save(&other, &cast_with_two_candidates()).unwrap();
        store.delete(&source()).unwrap();
        assert_eq!(store.load(&source()), Ok(None));
        assert!(store.load(&other).unwrap().is_some());
        assert_eq!(folder.entries(), vec![file_name(&other)]);
    }

    #[test]
    fn contains_a_saved_cast_until_it_is_deleted() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let other = source_of("https://example.com/dance.mp4");
        assert!(!store.contains(&source()), "no folder yet");
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        assert!(store.contains(&source()));
        assert!(!store.contains(&other));
        store.delete(&source()).unwrap();
        assert!(!store.contains(&source()));
    }

    #[test]
    fn does_not_contain_a_folder_in_place_of_a_cast_file() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        fs::create_dir_all(store.path_of(&source())).unwrap();
        assert!(!store.contains(&source()));
    }

    #[test]
    fn deleting_a_cast_that_is_not_stored_does_nothing() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        assert_eq!(store.delete(&source()), Ok(()));
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        store.delete(&source()).unwrap();
        assert_eq!(store.delete(&source()), Ok(()));
    }

    #[test]
    fn reports_a_cast_that_cannot_be_deleted() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        // A non-empty folder where the file should be cannot be deleted as a file.
        fs::create_dir_all(store.path_of(&source()).join("inside")).unwrap();
        assert!(matches!(
            store.delete(&source()),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
    }

    fn thumbnail(width: u16, height: u16) -> VideoThumbnail {
        VideoThumbnail::from_jpeg(jpeg_of(width, height)).unwrap()
    }

    #[test]
    fn keeps_a_video_thumbnail_next_to_its_cast() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        store
            .save_thumbnail(&source(), &thumbnail(320, 180))
            .unwrap();
        assert_eq!(
            store.load_thumbnail(&source()),
            Ok(Some(thumbnail(320, 180)))
        );
        let json = file_name(&source());
        let jpg = json.replace(".json", ".jpg");
        let mut expected = vec![json, jpg];
        expected.sort();
        assert_eq!(folder.entries(), expected, "no partial file is left");
    }

    #[test]
    fn replaces_an_earlier_video_thumbnail() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store
            .save_thumbnail(&source(), &thumbnail(320, 180))
            .unwrap();
        store
            .save_thumbnail(&source(), &thumbnail(180, 320))
            .unwrap();
        assert_eq!(
            store.load_thumbnail(&source()),
            Ok(Some(thumbnail(180, 320)))
        );
    }

    #[test]
    fn finds_no_video_thumbnail_for_a_cast_stored_without_one() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        assert_eq!(store.load_thumbnail(&source()), Ok(None));
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        assert_eq!(store.load_thumbnail(&source()), Ok(None));
    }

    #[test]
    fn keeps_video_thumbnails_of_different_sources_apart() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let other = source_of("https://example.com/dance.mp4");
        store
            .save_thumbnail(&source(), &thumbnail(320, 180))
            .unwrap();
        store.save_thumbnail(&other, &thumbnail(100, 100)).unwrap();
        assert_eq!(
            store.load_thumbnail(&source()),
            Ok(Some(thumbnail(320, 180)))
        );
        assert_eq!(store.load_thumbnail(&other), Ok(Some(thumbnail(100, 100))));
    }

    #[test]
    fn reports_a_damaged_video_thumbnail() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        fs::create_dir_all(folder.path()).unwrap();
        fs::write(
            store.thumbnail_path_of(&source()),
            b"<html>not a picture</html>",
        )
        .unwrap();
        assert!(matches!(
            store.load_thumbnail(&source()),
            Err(ChoreographyStoreError::Corrupted(detail)) if detail.contains("JPEG")
        ));
    }

    #[test]
    fn reports_an_oversized_video_thumbnail_without_reading_it_all() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        fs::create_dir_all(folder.path()).unwrap();
        let mut huge = jpeg_of(320, 180);
        huge.resize(5 * VideoThumbnail::MAX_BYTES, 0);
        huge.extend([0xFF, 0xD9]);
        fs::write(store.thumbnail_path_of(&source()), huge).unwrap();
        let expected = format!("{} bytes", VideoThumbnail::MAX_BYTES + 1);
        assert!(matches!(
            store.load_thumbnail(&source()),
            Err(ChoreographyStoreError::Corrupted(detail)) if detail.contains(&expected)
        ));
    }

    #[test]
    fn reports_a_video_thumbnail_that_cannot_be_read_or_written() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        // A non-empty folder where the picture should be can be neither read nor replaced.
        fs::create_dir_all(store.thumbnail_path_of(&source()).join("inside")).unwrap();
        assert!(matches!(
            store.load_thumbnail(&source()),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
        assert!(matches!(
            store.save_thumbnail(&source(), &thumbnail(320, 180)),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
        let mut partial = store.thumbnail_path_of(&source()).into_os_string();
        partial.push(".partial");
        assert!(!Path::new(&partial).exists(), "the partial file is removed");
    }

    #[test]
    fn deletes_the_video_thumbnail_with_its_cast() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        let other = source_of("https://example.com/dance.mp4");
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        store
            .save_thumbnail(&source(), &thumbnail(320, 180))
            .unwrap();
        store.save_thumbnail(&other, &thumbnail(320, 180)).unwrap();
        store.delete(&source()).unwrap();
        assert_eq!(store.load(&source()), Ok(None));
        assert_eq!(store.load_thumbnail(&source()), Ok(None));
        assert_eq!(store.load_thumbnail(&other), Ok(Some(thumbnail(320, 180))));
    }

    #[test]
    fn keeps_the_cast_when_its_video_thumbnail_cannot_be_deleted() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        fs::create_dir_all(store.thumbnail_path_of(&source()).join("inside")).unwrap();
        assert!(matches!(
            store.delete(&source()),
            Err(ChoreographyStoreError::Unavailable(_))
        ));
        assert_eq!(store.load(&source()), Ok(Some(cast_with_two_candidates())));
    }

    #[test]
    fn lists_casts_without_mistaking_their_video_thumbnails_for_entries() {
        let folder = TestFolder::new();
        let store = JsonChoreographyStore::new(folder.path());
        store.save(&source(), &cast_with_two_candidates()).unwrap();
        store
            .save_thumbnail(&source(), &thumbnail(320, 180))
            .unwrap();
        let orphan = source_of("https://example.com/orphan");
        store.save_thumbnail(&orphan, &thumbnail(320, 180)).unwrap();
        let listed = store.list().unwrap();
        assert_eq!(listed.casts(), &[(source(), cast_with_two_candidates())]);
        assert_eq!(listed.problems(), &[]);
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
