//! The analysis files: `analyses/<first two digits>/<key>.json.gz` under the data folder, each
//! written to a temporary file, synced and renamed, and never changed afterwards.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use choreography::AnalysisKey;

use crate::ports::{AnalysisStore, CleanUp};

/// The extension of an analysis file.
const EXTENSION: &str = ".json.gz";

/// The extension of a temporary file, before it is renamed.
const TEMPORARY: &str = ".tmp";

/// The analysis files under one folder.
#[derive(Debug)]
pub struct FileAnalysisStore {
    root: PathBuf,
    /// Makes the name of each temporary file of this process unique.
    writes: AtomicU64,
}

impl FileAnalysisStore {
    /// The files under the folder `root`, made when missing.
    ///
    /// # Errors
    ///
    /// Returns the I/O error when the folder cannot be made.
    pub fn open(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root)?;
        Ok(Self {
            root: root.to_owned(),
            writes: AtomicU64::new(0),
        })
    }

    fn folder_of(&self, key: AnalysisKey) -> PathBuf {
        self.root.join(&key.to_string()[..2])
    }

    fn path_of(&self, key: AnalysisKey) -> PathBuf {
        self.folder_of(key).join(format!("{key}{EXTENSION}"))
    }

    /// Every file under the root, one folder deep.
    fn files(&self) -> io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for folder in fs::read_dir(&self.root)? {
            let folder = folder?.path();
            if folder.is_dir() {
                for file in fs::read_dir(&folder)? {
                    files.push(file?.path());
                }
            } else {
                files.push(folder);
            }
        }
        Ok(files)
    }
}

/// The analysis key a file named `name` holds, if it is an analysis file.
fn key_of_file(name: &str) -> Option<AnalysisKey> {
    AnalysisKey::parse(name.strip_suffix(EXTENSION)?).ok()
}

impl AnalysisStore for FileAnalysisStore {
    fn write(&self, key: AnalysisKey, gzip: &[u8]) -> io::Result<()> {
        let folder = self.folder_of(key);
        fs::create_dir_all(&folder)?;
        let write = self.writes.fetch_add(1, Ordering::Relaxed);
        let temporary = folder.join(format!(
            "{key}{EXTENSION}.{}-{write}{TEMPORARY}",
            std::process::id()
        ));
        let written = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(gzip)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, self.path_of(key))?;
            sync_folder(&folder)
        })();
        if written.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        written
    }

    fn open(&self, key: AnalysisKey) -> io::Result<Option<Box<dyn Read + Send>>> {
        match File::open(self.path_of(key)) {
            Ok(file) => Ok(Some(Box::new(file))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn exists(&self, key: AnalysisKey) -> bool {
        self.path_of(key).is_file()
    }

    fn remove(&self, key: AnalysisKey) -> io::Result<()> {
        match fs::remove_file(self.path_of(key)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn clean_up(&self, known: &BTreeSet<AnalysisKey>) -> io::Result<CleanUp> {
        let mut clean_up = CleanUp::default();
        for path in self.files()? {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            let wanted = key_of_file(name).is_some_and(|key| {
                known.contains(&key) && path.parent() == Some(self.folder_of(key).as_path())
            });
            if wanted || path.is_dir() {
                continue;
            }
            fs::remove_file(&path)?;
            if name.ends_with(TEMPORARY) {
                clean_up.temporaries += 1;
            } else {
                clean_up.orphans += 1;
            }
        }
        Ok(clean_up)
    }

    fn copy_new(&self, keys: &BTreeSet<AnalysisKey>, to: &Path) -> io::Result<u64> {
        let mut copied = 0;
        for key in keys {
            let from = self.path_of(*key);
            let folder = to.join(&key.to_string()[..2]);
            let target = folder.join(format!("{key}{EXTENSION}"));
            if target.exists() || !from.is_file() {
                continue;
            }
            fs::create_dir_all(&folder)?;
            let temporary = folder.join(format!("{key}{EXTENSION}{TEMPORARY}"));
            fs::copy(&from, &temporary)?;
            fs::rename(&temporary, &target)?;
            copied += 1;
        }
        Ok(copied)
    }
}

/// Makes a rename in `folder` durable. Windows cannot open a folder to sync it, and its file
/// system journals the rename itself.
fn sync_folder(folder: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(digit: char) -> AnalysisKey {
        AnalysisKey::parse(&digit.to_string().repeat(64)).unwrap()
    }

    fn store() -> (tempfile::TempDir, FileAnalysisStore) {
        let folder = tempfile::tempdir().unwrap();
        let store = FileAnalysisStore::open(&folder.path().join("analyses")).unwrap();
        (folder, store)
    }

    fn read(store: &FileAnalysisStore, key: AnalysisKey) -> Option<Vec<u8>> {
        store.open(key).unwrap().map(|mut reader| {
            let mut bytes = Vec::new();
            reader.read_to_end(&mut bytes).unwrap();
            bytes
        })
    }

    #[test]
    fn writes_a_file_under_the_first_two_digits_of_its_key() {
        let (folder, store) = store();
        store.write(key('a'), b"gzip").unwrap();
        let path = folder
            .path()
            .join("analyses")
            .join("aa")
            .join(format!("{}.json.gz", "a".repeat(64)));
        assert_eq!(fs::read(path).unwrap(), b"gzip");
        assert_eq!(read(&store, key('a')), Some(b"gzip".to_vec()));
        assert!(store.exists(key('a')));
    }

    #[test]
    fn leaves_no_temporary_file_behind() {
        let (folder, store) = store();
        store.write(key('b'), b"gzip").unwrap();
        let names: Vec<_> = fs::read_dir(folder.path().join("analyses").join("bb"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn opens_nothing_for_a_missing_file() {
        let (_folder, store) = store();
        assert_eq!(read(&store, key('c')), None);
        assert!(!store.exists(key('c')));
    }

    #[test]
    fn removes_a_file_and_ignores_a_missing_one() {
        let (_folder, store) = store();
        store.write(key('d'), b"gzip").unwrap();
        store.remove(key('d')).unwrap();
        store.remove(key('d')).unwrap();
        assert!(!store.exists(key('d')));
    }

    #[test]
    fn cleans_up_temporary_and_unknown_files_and_keeps_the_known_ones() {
        let (folder, store) = store();
        store.write(key('a'), b"known").unwrap();
        store.write(key('b'), b"orphan").unwrap();
        let root = folder.path().join("analyses");
        fs::write(
            root.join("aa")
                .join(format!("{}.json.gz.1-0.tmp", "a".repeat(64))),
            b"partial",
        )
        .unwrap();
        fs::write(root.join("stray.txt"), b"?").unwrap();
        let clean_up = store.clean_up(&BTreeSet::from([key('a')])).unwrap();
        assert_eq!(
            clean_up,
            CleanUp {
                temporaries: 1,
                orphans: 2
            }
        );
        assert!(store.exists(key('a')));
        assert!(!store.exists(key('b')));
        assert!(!root.join("stray.txt").exists());
    }

    #[test]
    fn cleans_up_an_empty_folder_without_trouble() {
        let (_folder, store) = store();
        assert_eq!(
            store.clean_up(&BTreeSet::new()).unwrap(),
            CleanUp::default()
        );
    }

    #[test]
    fn copies_only_the_files_the_backup_does_not_hold() {
        let (folder, store) = store();
        store.write(key('a'), b"one").unwrap();
        store.write(key('b'), b"two").unwrap();
        let backup = folder.path().join("backup");
        let keys = BTreeSet::from([key('a'), key('b'), key('c')]);
        assert_eq!(store.copy_new(&keys, &backup).unwrap(), 2);
        assert_eq!(store.copy_new(&keys, &backup).unwrap(), 0);
        let copy = FileAnalysisStore::open(&backup).unwrap();
        assert_eq!(read(&copy, key('b')), Some(b"two".to_vec()));
    }
}
