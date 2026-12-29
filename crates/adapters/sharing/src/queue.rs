//! The sharing queue: the analyses extracted on this computer, compressed, waiting to be offered
//! to the colleagues' server. It survives a restart, holds pose data only (like the
//! choreography store), at most [`MAX_ENTRIES`] entries and none older than [`MAX_AGE`].

use core::time::Duration;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use choreography::AnalysisKey;

/// The most entries the queue keeps: the oldest go first.
pub const MAX_ENTRIES: usize = 20;

/// The longest an entry waits: 14 days.
pub const MAX_AGE: Duration = Duration::from_hours(14 * 24);

/// The extension of an entry's file: `<analysis key>.json.gz`.
const ENTRY_EXTENSION: &str = ".json.gz";

/// The extension of an entry being written.
const PARTIAL_EXTENSION: &str = ".json.gz.part";

/// One analysis waiting in the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedAnalysis {
    key: AnalysisKey,
    path: PathBuf,
    queued_at: SystemTime,
}

impl QueuedAnalysis {
    /// The analysis key.
    #[must_use]
    pub const fn key(&self) -> AnalysisKey {
        self.key
    }

    /// When it was queued.
    #[must_use]
    pub const fn queued_at(&self) -> SystemTime {
        self.queued_at
    }

    /// The compressed analysis document, as it is uploaded.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the file cannot be read.
    pub fn read(&self) -> io::Result<Vec<u8>> {
        fs::read(&self.path)
    }
}

/// The **sharing queue**, one file per analysis key in its folder (`sharing/queue` in the app's
/// local data folder). An entry is dated by its file's modification time.
#[derive(Debug, Clone)]
pub struct SharingQueue {
    folder: PathBuf,
}

impl SharingQueue {
    /// The queue in `folder`.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// The queue's folder.
    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Queues the compressed analysis document `gzip` under `key`, dated `now`, replacing an
    /// entry of the same key, then forgets what is beyond the queue's limits.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the entry cannot be written; nothing is queued
    /// then.
    pub fn push(&self, key: AnalysisKey, gzip: &[u8], now: SystemTime) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let partial = self.folder.join(format!("{key}{PARTIAL_EXTENSION}"));
        let path = self.entry_path(key);
        let written = (|| {
            let mut file = fs::File::create(&partial)?;
            file.write_all(gzip)?;
            file.set_modified(now)?;
            file.sync_all()
        })();
        if let Err(error) = written.and_then(|()| fs::rename(&partial, &path)) {
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
        self.prune(now);
        Ok(())
    }

    /// The entries still within the limits at `now`, the oldest first. Entries beyond them,
    /// partial files and files of other names are deleted.
    #[must_use]
    pub fn entries(&self, now: SystemTime) -> Vec<QueuedAnalysis> {
        self.prune(now)
    }

    /// Removes the entry of `key`, if any. A file that cannot be deleted stays for later.
    pub fn remove(&self, key: AnalysisKey) {
        let _ = fs::remove_file(self.entry_path(key));
    }

    /// Empties the queue: deletes its folder.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the folder exists and cannot be deleted.
    pub fn clear(&self) -> io::Result<()> {
        match fs::remove_dir_all(&self.folder) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn entry_path(&self, key: AnalysisKey) -> PathBuf {
        self.folder.join(format!("{key}{ENTRY_EXTENSION}"))
    }

    /// Deletes what is beyond the limits at `now` and what is no entry; returns the entries
    /// kept, the oldest first.
    fn prune(&self, now: SystemTime) -> Vec<QueuedAnalysis> {
        let Ok(listing) = fs::read_dir(&self.folder) else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for item in listing.flatten() {
            let path = item.path();
            let entry = item
                .file_name()
                .to_str()
                .and_then(|name| name.strip_suffix(ENTRY_EXTENSION))
                .and_then(|key| AnalysisKey::parse(key).ok())
                .zip(item.metadata().ok().filter(fs::Metadata::is_file))
                .and_then(|(key, metadata)| {
                    let queued_at = metadata.modified().ok()?;
                    Some(QueuedAnalysis {
                        key,
                        path: path.clone(),
                        queued_at,
                    })
                });
            match entry {
                Some(entry) if !expired(entry.queued_at, now) => entries.push(entry),
                _ => {
                    let _ = fs::remove_file(&path);
                }
            }
        }
        entries.sort_by_key(|entry| (entry.queued_at, entry.key));
        let excess = entries.len().saturating_sub(MAX_ENTRIES);
        for dropped in entries.drain(..excess) {
            let _ = fs::remove_file(&dropped.path);
        }
        entries
    }
}

/// Whether an entry queued at `queued_at` is too old at `now`. An entry dated in the future (a
/// clock set back) is kept.
fn expired(queued_at: SystemTime, now: SystemTime) -> bool {
    now.duration_since(queued_at).is_ok_and(|age| age > MAX_AGE)
}

#[cfg(test)]
mod tests {
    use std::time::UNIX_EPOCH;

    use super::*;
    use crate::test_folder::TestFolder;

    fn key(n: u8) -> AnalysisKey {
        AnalysisKey::parse(&format!("{n:02x}").repeat(32)).unwrap()
    }

    fn day(n: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_798_000_000 + n * 24 * 60 * 60)
    }

    #[test]
    fn keeps_an_entry_until_it_is_removed() {
        let folder = TestFolder::new();
        let queue = SharingQueue::new(folder.path().join("sharing").join("queue"));
        assert_eq!(queue.entries(day(0)), []);
        queue.push(key(1), b"gzip", day(0)).unwrap();
        let entries = queue.entries(day(1));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key(), key(1));
        assert_eq!(entries[0].queued_at(), day(0));
        assert_eq!(entries[0].read().unwrap(), b"gzip");
        assert!(queue.folder().join(format!("{}.json.gz", key(1))).is_file());
        queue.remove(key(1));
        assert_eq!(queue.entries(day(1)), []);
        queue.remove(key(1));
    }

    #[test]
    fn survives_a_restart() {
        let folder = TestFolder::new();
        SharingQueue::new(folder.path())
            .push(key(2), b"a", day(0))
            .unwrap();
        let again = SharingQueue::new(folder.path());
        assert_eq!(again.entries(day(0))[0].key(), key(2));
    }

    #[test]
    fn lists_the_oldest_first_and_replaces_an_entry_of_the_same_key() {
        let folder = TestFolder::new();
        let queue = SharingQueue::new(folder.path());
        queue.push(key(3), b"old", day(2)).unwrap();
        queue.push(key(4), b"x", day(1)).unwrap();
        queue.push(key(3), b"new", day(3)).unwrap();
        let entries = queue.entries(day(3));
        let keys: Vec<_> = entries.iter().map(QueuedAnalysis::key).collect();
        assert_eq!(keys, [key(4), key(3)]);
        assert_eq!(entries[1].read().unwrap(), b"new");
    }

    #[test]
    fn keeps_at_most_twenty_entries_dropping_the_oldest() {
        let folder = TestFolder::new();
        let queue = SharingQueue::new(folder.path());
        for n in 0..=20_u8 {
            let at = day(0) + Duration::from_secs(u64::from(n));
            queue.push(key(n), b"g", at).unwrap();
        }
        let entries = queue.entries(day(1));
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].key(), key(1), "the oldest went first");
        assert!(!queue.folder().join(format!("{}.json.gz", key(0))).exists());
    }

    #[test]
    fn forgets_an_entry_older_than_fourteen_days() {
        let folder = TestFolder::new();
        let queue = SharingQueue::new(folder.path());
        queue.push(key(5), b"g", day(0)).unwrap();
        assert_eq!(queue.entries(day(14)).len(), 1, "fourteen days exactly");
        assert_eq!(queue.entries(day(14) + Duration::from_secs(1)).len(), 0);
        assert!(!queue.folder().join(format!("{}.json.gz", key(5))).exists());
    }

    #[test]
    fn keeps_an_entry_dated_in_the_future() {
        let folder = TestFolder::new();
        let queue = SharingQueue::new(folder.path());
        queue.push(key(6), b"g", day(10)).unwrap();
        assert_eq!(queue.entries(day(0)).len(), 1);
    }

    #[test]
    fn deletes_partial_files_and_files_of_other_names() {
        let folder = TestFolder::new();
        let queue = SharingQueue::new(folder.path());
        fs::write(folder.path().join(format!("{}.json.gz.part", key(7))), b"p").unwrap();
        fs::write(folder.path().join("notes.txt"), b"x").unwrap();
        fs::write(folder.path().join("ABC.json.gz"), b"x").unwrap();
        assert_eq!(queue.entries(day(0)), []);
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn empties_the_queue_and_emptying_nothing_succeeds() {
        let folder = TestFolder::new();
        let queue = SharingQueue::new(folder.path().join("queue"));
        queue.clear().unwrap();
        queue.push(key(8), b"g", day(0)).unwrap();
        queue.clear().unwrap();
        assert_eq!(queue.entries(day(0)), []);
        assert!(!queue.folder().exists());
    }

    #[test]
    fn tells_an_entry_that_cannot_be_written() {
        let folder = TestFolder::new();
        // A file where the queue's folder should be.
        fs::write(folder.path().join("queue"), b"x").unwrap();
        let queue = SharingQueue::new(folder.path().join("queue"));
        assert!(queue.push(key(9), b"g", day(0)).is_err());
        assert_eq!(queue.entries(day(0)), []);
    }
}
