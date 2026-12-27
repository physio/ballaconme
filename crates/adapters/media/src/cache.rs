//! The playback cache: the downloaded reference videos, kept on this computer for a while so
//! that dancing a video again needs no download (ADR 0028).
//!
//! The cache is one folder, private to the app, never shared, exported or uploaded:
//!
//! - `download-<process>-<n>/`: a download in progress, with its partial files. It is never a
//!   cached video: it is deleted when the download fails or is cancelled, and at the next start
//!   when the app did not end cleanly.
//! - `video-<readable id>-<hash>/`: a **cached video**, the folder of a finished download renamed
//!   at once: the video file, the picture the video site publishes for it (if any) and its record
//!   ([`RECORD_FILE`]), written before the rename. A folder whose record cannot be read, or whose
//!   video file is missing or of another size, is damaged: it is deleted, never used.
//!
//! What to delete is decided by the pure cache policy of the `choreography` crate
//! ([`CacheLimits::clean_up`]); this adapter lists the folders, passes the time in and deletes.
//! A cached video in use (prepared, or played) is never deleted: its handle, [`CachedVideo`],
//! marks it in use until it is dropped.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use choreography::{CacheEntry, CacheLimits, CacheTime, VideoSourceId, VideoTitle};

use crate::cache_entry::EntryRecord;
pub use crate::cache_entry::RECORD_FILE;

/// The prefix of every download folder, so that [`PlaybackCache::purge_downloads`] never
/// touches anything else.
const DOWNLOAD_PREFIX: &str = "download-";
/// The prefix of the folder of every cached video.
const ENTRY_PREFIX: &str = "video-";
/// The longest readable part of the folder name of a cached video, before its hash.
const MAX_READABLE_NAME: usize = 48;

/// Distinguishes the download folders created by this process.
static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

/// How many handles of each cached video are alive, by folder name.
type InUse = HashMap<String, usize>;

/// The cache time of the wall-clock time `now`: whole seconds since 1970, or 1970 itself for a
/// clock set before it.
#[must_use]
pub fn cache_time(now: SystemTime) -> CacheTime {
    CacheTime::from_unix_secs(
        now.duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs()),
    )
}

/// What deleting cached videos did: the bytes freed, and the folders that could not be deleted
/// (a file still open elsewhere, for example), which the next clean-up tries again.
#[derive(Debug, Default)]
pub struct Freed {
    /// The bytes the deleted cached videos took.
    pub bytes: u64,
    /// Why some could not be deleted, or listed.
    pub errors: Vec<io::Error>,
}

impl Freed {
    fn delete(&mut self, folder: &Path, bytes: u64) {
        match fs::remove_dir_all(folder) {
            Ok(()) => self.bytes = self.bytes.saturating_add(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => self.errors.push(error),
        }
    }
}

/// The playback cache: a folder that holds the downloads in progress and the cached videos,
/// kept within the [`CacheLimits`].
///
/// Clones share what is in use, so that one cache serves every thread.
#[derive(Debug, Clone)]
pub struct PlaybackCache {
    root: PathBuf,
    limits: CacheLimits,
    in_use: Arc<Mutex<InUse>>,
}

impl PlaybackCache {
    /// A cache in `root`, within the default limits (7 days, 5 GB). The folder is created when
    /// the first download starts.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self::with_limits(root, CacheLimits::default())
    }

    /// A cache in `root`, within `limits`.
    #[must_use]
    pub fn with_limits(root: impl Into<PathBuf>, limits: CacheLimits) -> Self {
        Self {
            root: root.into(),
            limits,
            in_use: Arc::new(Mutex::new(InUse::new())),
        }
    }

    /// The folder of the cache.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Its limits.
    #[must_use]
    pub const fn limits(&self) -> CacheLimits {
        self.limits
    }

    /// Creates an empty folder for one download.
    ///
    /// # Errors
    ///
    /// Returns the operating system error when the folder cannot be created.
    pub fn new_download_folder(&self) -> io::Result<DownloadFolder> {
        fs::create_dir_all(&self.root)?;
        loop {
            let name = format!(
                "{DOWNLOAD_PREFIX}{}-{}",
                std::process::id(),
                NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
            );
            let path = self.root.join(name);
            match fs::create_dir(&path) {
                Ok(()) => return Ok(DownloadFolder { path }),
                // Left over by an earlier run that had the same process id.
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
    }

    /// Deletes the download folders left behind by an earlier run that did not end cleanly:
    /// partial downloads are never cached videos.
    ///
    /// Call it when the app starts, before any download: it also deletes the folders of
    /// downloads in progress. Cached videos and anything else are left alone.
    ///
    /// # Errors
    ///
    /// Returns the first operating system error. A missing cache folder is not an error.
    pub fn purge_downloads(&self) -> io::Result<()> {
        for entry in read_root(&self.root)? {
            let entry = entry?;
            let is_download = entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(DOWNLOAD_PREFIX));
            if is_download && entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }

    /// The cached video of `source`, marked as used at `now`, when the cache holds it whole: a
    /// **cache hit**. A damaged copy (its record unreadable, its video file missing or of
    /// another size) is deleted, unless it is in use, and is a miss, so that the video is
    /// downloaded again.
    #[must_use]
    pub fn find(&self, source: &VideoSourceId, now: SystemTime) -> Option<CachedVideo> {
        let mut in_use = self.lock();
        let name = entry_folder_name(source);
        let folder = self.root.join(&name);
        match read_entry(&folder) {
            Entry::Missing => None,
            Entry::Damaged => {
                if !in_use.contains_key(&name) {
                    let _ = fs::remove_dir_all(&folder);
                }
                None
            }
            // Another video under the same name: keeping this one replaces it.
            Entry::Whole(record) if record.source != *source => None,
            Entry::Whole(mut record) => {
                record.last_used = cache_time(now);
                // Not dated is not fatal: the video is only deleted a little earlier.
                let _ = record.write(&folder);
                Some(self.kept(&mut in_use, name, folder, record))
            }
        }
    }

    /// Keeps `download`, the finished download of `source`, as the cached video of `source`,
    /// last used at `now`, replacing any earlier copy. When it cannot be kept (its copy in use,
    /// or the file system refusing), the video is still returned, as a temporary copy deleted
    /// once it is dropped, as before the cache existed.
    #[must_use]
    pub fn keep(
        &self,
        source: &VideoSourceId,
        download: DownloadedVideo,
        now: SystemTime,
    ) -> CachedVideo {
        let mut in_use = self.lock();
        let name = entry_folder_name(source);
        let folder = self.root.join(&name);
        if in_use.contains_key(&name) {
            return CachedVideo::temporary(download);
        }
        match store(&download, source, &folder, now) {
            Ok(record) => {
                download.folder.release();
                self.kept(&mut in_use, name, folder, record)
            }
            Err(_) => CachedVideo::temporary(download),
        }
    }

    /// The cached videos, whole, with their size and whether they are in use, for the
    /// choreography library and the cache policy. A cache that cannot be listed is empty.
    #[must_use]
    pub fn cached_videos(&self) -> Vec<CacheEntry> {
        let in_use = self.lock();
        self.scan(&in_use)
            .into_iter()
            .filter_map(|scanned| scanned.entry)
            .collect()
    }

    /// Cleans the cache up at `now`, as the cache policy decides: deletes the cached videos
    /// that have expired, those larger than the size limit on their own, then the least
    /// recently used ones while they take more than the limit, and the damaged ones. Videos in
    /// use are never deleted. Videos last used after `now` (the clock was set back) are dated
    /// `now` again.
    #[must_use = "tells the space freed and what could not be deleted"]
    pub fn clean_up(&self, now: SystemTime) -> Freed {
        let in_use = self.lock();
        let scanned = self.scan(&in_use);
        let entries: Vec<CacheEntry> = scanned
            .iter()
            .filter_map(|scanned| scanned.entry.clone())
            .collect();
        let now = cache_time(now);
        let plan = self.limits.clean_up(&entries, now);
        let mut freed = Freed::default();
        for scanned in &scanned {
            let deleted = match &scanned.entry {
                None => !scanned.in_use,
                Some(entry) => plan.deleted().any(|source| source == entry.source()),
            };
            if deleted {
                freed.delete(&scanned.folder, scanned.bytes);
            } else if let Some(mut record) = scanned.record.clone()
                && plan.redated().contains(&record.source)
            {
                record.last_used = now;
                if let Err(error) = record.write(&scanned.folder) {
                    freed.errors.push(error);
                }
            }
        }
        freed
    }

    /// Empties the cache: deletes every cached video, whole or damaged, but those in use.
    /// Partial downloads are left to their download.
    #[must_use = "tells the space freed and what could not be deleted"]
    pub fn empty(&self) -> Freed {
        let in_use = self.lock();
        let mut freed = Freed::default();
        for scanned in self.scan(&in_use) {
            if !scanned.in_use {
                freed.delete(&scanned.folder, scanned.bytes);
            }
        }
        freed
    }

    /// Deletes the cached video of `source`, if there is one and it is not in use.
    #[must_use = "tells the space freed and what could not be deleted"]
    pub fn forget(&self, source: &VideoSourceId) -> Freed {
        let in_use = self.lock();
        let name = entry_folder_name(source);
        let mut freed = Freed::default();
        if !in_use.contains_key(&name) {
            let folder = self.root.join(&name);
            let bytes = folder_bytes(&folder);
            freed.delete(&folder, bytes);
        }
        freed
    }

    fn lock(&self) -> MutexGuard<'_, InUse> {
        self.in_use.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A handle of the cached video `record` in `folder`, marked in use.
    fn kept(
        &self,
        in_use: &mut InUse,
        name: String,
        folder: PathBuf,
        record: EntryRecord,
    ) -> CachedVideo {
        *in_use.entry(name.clone()).or_insert(0) += 1;
        let guard = InUseGuard {
            registry: Arc::clone(&self.in_use),
            name,
        };
        CachedVideo {
            file: folder.join(&record.video),
            title: record.title.clone(),
            thumbnail: record
                .thumbnail
                .as_ref()
                .map(|name| folder.join(name))
                .filter(|path| path.is_file()),
            copy: Holding::Kept {
                folder,
                record: Mutex::new(record),
                _in_use: guard,
            },
        }
    }

    /// The folders of the cached videos, whole or damaged. Entries that cannot be read are
    /// left out.
    fn scan(&self, in_use: &InUse) -> Vec<Scanned> {
        let Ok(entries) = read_root(&self.root) else {
            return Vec::new();
        };
        let mut scanned = Vec::new();
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if !name.starts_with(ENTRY_PREFIX) || !entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                continue;
            }
            let folder = entry.path();
            let used = in_use.contains_key(&name);
            let bytes = folder_bytes(&folder);
            let record = match read_entry(&folder) {
                // Another video's name: damaged.
                Entry::Whole(record) if entry_folder_name(&record.source) == name => Some(record),
                _ => None,
            };
            let entry = record.as_ref().map(|record| {
                CacheEntry::new(record.source.clone(), bytes, record.last_used).in_use(used)
            });
            scanned.push(Scanned {
                folder,
                bytes,
                in_use: used,
                record,
                entry,
            });
        }
        scanned
    }
}

/// The folder of a cached video, as listed.
struct Scanned {
    folder: PathBuf,
    bytes: u64,
    in_use: bool,
    /// Its record, when the video is whole.
    record: Option<EntryRecord>,
    /// The cached video, when it is whole.
    entry: Option<CacheEntry>,
}

/// What the folder of a cached video holds.
enum Entry {
    /// No folder.
    Missing,
    /// A folder without a readable record, or whose video file is missing or of another size.
    Damaged,
    /// A whole cached video.
    Whole(EntryRecord),
}

fn read_entry(folder: &Path) -> Entry {
    if !folder.is_dir() {
        return Entry::Missing;
    }
    let Ok(record) = EntryRecord::read(folder) else {
        return Entry::Damaged;
    };
    let whole = fs::metadata(folder.join(&record.video))
        .is_ok_and(|video| video.is_file() && video.len() == record.video_bytes);
    if whole {
        Entry::Whole(record)
    } else {
        Entry::Damaged
    }
}

/// Writes the record of `download` and renames its folder to `folder`, replacing an earlier
/// copy.
fn store(
    download: &DownloadedVideo,
    source: &VideoSourceId,
    folder: &Path,
    now: SystemTime,
) -> io::Result<EntryRecord> {
    let file_name = |path: &Path| -> io::Result<String> {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))
    };
    let record = EntryRecord {
        source: source.clone(),
        video: file_name(download.path())?,
        video_bytes: fs::metadata(download.path())?.len(),
        last_used: cache_time(now),
        thumbnail: download.thumbnail_file().map(file_name).transpose()?,
        title: download.title().cloned(),
    };
    record.write(download.folder())?;
    match fs::remove_dir_all(folder) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::rename(download.folder(), folder)?;
    Ok(record)
}

/// The entries of the cache folder; none when it does not exist yet.
fn read_root(root: &Path) -> io::Result<Box<dyn Iterator<Item = io::Result<fs::DirEntry>>>> {
    match fs::read_dir(root) {
        Ok(entries) => Ok(Box::new(entries)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Box::new(std::iter::empty())),
        Err(error) => Err(error),
    }
}

/// How many bytes the files of `folder` take; zero for those that cannot be read.
fn folder_bytes(folder: &Path) -> u64 {
    fs::read_dir(folder).map_or(0, |entries| {
        entries
            .flatten()
            .filter_map(|entry| entry.metadata().ok())
            .filter(fs::Metadata::is_file)
            .fold(0, |total, file| total.saturating_add(file.len()))
    })
}

/// The folder name of the cached video of `source`, valid on every operating system: the id
/// with anything but ASCII letters, digits and `-` replaced by `_`, shortened, then the id's
/// hash, which keeps different ids apart.
fn entry_folder_name(source: &VideoSourceId) -> String {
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
        "{ENTRY_PREFIX}{readable}-{:016x}",
        fnv1a_64(source.as_str().as_bytes())
    )
}

/// The 64-bit FNV-1a hash of `bytes`. Unlike the standard library's hasher, it never changes
/// between Rust versions, so folder names stay the same across updates.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes.iter().fold(OFFSET_BASIS, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(PRIME)
    })
}

/// Marks a cached video in use while it is alive.
#[derive(Debug)]
struct InUseGuard {
    registry: Arc<Mutex<InUse>>,
    name: String,
}

impl Drop for InUseGuard {
    fn drop(&mut self) {
        let mut in_use = self.registry.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(count) = in_use.get_mut(&self.name) {
            *count -= 1;
            if *count == 0 {
                in_use.remove(&self.name);
            }
        }
    }
}

/// The folder of one download. Dropping it deletes the folder and everything in it, unless it
/// became a cached video.
#[derive(Debug)]
pub struct DownloadFolder {
    path: PathBuf,
}

impl DownloadFolder {
    /// Where the folder is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Lets go of the folder without deleting it: it was renamed into a cached video.
    fn release(self) {
        core::mem::forget(self);
    }
}

impl Drop for DownloadFolder {
    fn drop(&mut self) {
        // Best effort: a file still open elsewhere is removed by the next purge.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// A reference video just downloaded, in its download folder, with its title and the picture
/// the video site publishes for it. Dropping it deletes it, unless the playback cache kept it.
#[derive(Debug)]
pub struct DownloadedVideo {
    file: PathBuf,
    title: Option<VideoTitle>,
    thumbnail: Option<PathBuf>,
    // Declared after the file so that it is dropped last, deleting the folder.
    folder: DownloadFolder,
}

impl DownloadedVideo {
    /// The video file `file_name` inside `folder`.
    #[must_use]
    pub fn new(folder: DownloadFolder, file_name: &str) -> Self {
        Self {
            file: folder.path().join(file_name),
            title: None,
            thumbnail: None,
            folder,
        }
    }

    /// The same video, whose title is `title`.
    #[must_use]
    pub fn with_title(self, title: Option<VideoTitle>) -> Self {
        Self { title, ..self }
    }

    /// The title of the video, as the video source reported it, when known.
    #[must_use]
    pub const fn title(&self) -> Option<&VideoTitle> {
        self.title.as_ref()
    }

    /// The same video, with the picture the video site publishes for it in the file
    /// `file_name` of its download folder, kept and deleted with it.
    #[must_use]
    pub fn with_thumbnail_file(self, file_name: Option<&str>) -> Self {
        let thumbnail = file_name.map(|name| self.folder.path().join(name));
        Self { thumbnail, ..self }
    }

    /// The picture the video site publishes for the video, as it was downloaded (any picture
    /// format, any size), when there is one. It lies in the download folder.
    #[must_use]
    pub fn thumbnail_file(&self) -> Option<&Path> {
        self.thumbnail.as_deref()
    }

    /// Where the video file is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.file
    }

    /// The download folder that holds the video.
    #[must_use]
    pub fn folder(&self) -> &Path {
        self.folder.path()
    }
}

/// How a [`CachedVideo`] holds its copy.
#[derive(Debug)]
enum Holding {
    /// In the playback cache, marked in use while the handle lives.
    Kept {
        folder: PathBuf,
        record: Mutex<EntryRecord>,
        _in_use: InUseGuard,
    },
    /// A download the cache could not keep, deleted with the handle.
    Temporary(DownloadedVideo),
}

/// A reference video ready for decoding and playback: a cached video, marked in use while this
/// handle lives so that no clean-up deletes it, or a temporary copy the cache could not keep,
/// deleted when it is dropped.
#[derive(Debug)]
pub struct CachedVideo {
    file: PathBuf,
    title: Option<VideoTitle>,
    thumbnail: Option<PathBuf>,
    copy: Holding,
}

impl CachedVideo {
    /// `download` as a temporary copy, deleted when the handle is dropped.
    #[must_use]
    pub fn temporary(download: DownloadedVideo) -> Self {
        Self {
            file: download.path().to_owned(),
            title: download.title().cloned(),
            thumbnail: download.thumbnail_file().map(Path::to_owned),
            copy: Holding::Temporary(download),
        }
    }

    /// Where the video file is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.file
    }

    /// The title of the video, as the video source reported it, when known.
    #[must_use]
    pub const fn title(&self) -> Option<&VideoTitle> {
        self.title.as_ref()
    }

    /// The picture the video site publishes for the video, when there is one, next to it.
    #[must_use]
    pub fn thumbnail_file(&self) -> Option<&Path> {
        self.thumbnail.as_deref()
    }

    /// The folder that holds the video.
    #[must_use]
    pub fn folder(&self) -> &Path {
        match &self.copy {
            Holding::Kept { folder, .. } => folder,
            Holding::Temporary(download) => download.folder(),
        }
    }

    /// Whether the playback cache keeps the video after this handle is dropped.
    #[must_use]
    pub const fn is_kept(&self) -> bool {
        matches!(self.copy, Holding::Kept { .. })
    }

    /// Marks the video as used at `now` (a round of it started), so that it is kept the keep
    /// time from now. A temporary copy has nothing to mark.
    ///
    /// # Errors
    ///
    /// Returns the operating system error when its record cannot be written.
    pub fn mark_used(&self, now: SystemTime) -> io::Result<()> {
        let Holding::Kept { folder, record, .. } = &self.copy else {
            return Ok(());
        };
        let mut record = record.lock().unwrap_or_else(PoisonError::into_inner);
        record.last_used = cache_time(now);
        record.write(folder)
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// A cache in a fresh temporary folder, deleted with everything in it when dropped.
    pub struct TestCache {
        pub cache: PlaybackCache,
    }

    impl TestCache {
        pub fn new() -> Self {
            Self::with_limits(CacheLimits::default())
        }

        pub fn with_limits(limits: CacheLimits) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "ballaconme-test-cache-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&root);
            Self {
                cache: PlaybackCache::with_limits(root, limits),
            }
        }

        /// The names of the entries in the cache folder.
        pub fn entries(&self) -> Vec<String> {
            let Ok(entries) = fs::read_dir(self.cache.root()) else {
                return Vec::new();
            };
            let mut names: Vec<String> = entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }

        /// Asserts that nothing was left behind in the cache folder.
        pub fn assert_empty(&self) {
            assert_eq!(
                self.entries(),
                Vec::<String>::new(),
                "the cache still holds files"
            );
        }
    }

    impl Drop for TestCache {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.cache.root());
        }
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use choreography::VideoUrl;

    use super::test_support::TestCache;
    use super::*;

    const DAY: u64 = 24 * 60 * 60;
    /// 2026-12-23 12:00 UTC.
    const NOW: u64 = 1_798_027_200;

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn now() -> SystemTime {
        at(NOW)
    }

    fn source(video_id: &str) -> VideoSourceId {
        VideoSourceId::from_url(
            &VideoUrl::parse(&format!("https://www.youtube.com/watch?v={video_id}")).unwrap(),
        )
    }

    /// A finished download of a video of `bytes` bytes, with a thumbnail and a title.
    fn download(test: &TestCache, bytes: usize) -> DownloadedVideo {
        let folder = test.cache.new_download_folder().unwrap();
        fs::write(folder.path().join("video.mp4"), vec![7; bytes]).unwrap();
        fs::write(folder.path().join("thumbnail.webp"), b"picture").unwrap();
        DownloadedVideo::new(folder, "video.mp4")
            .with_title(Some(VideoTitle::new("Kids group dance").unwrap()))
            .with_thumbnail_file(Some("thumbnail.webp"))
    }

    /// Keeps a download of `bytes` bytes as the cached video of `video_id`, used at `when`,
    /// and lets go of it.
    fn cache_video(test: &TestCache, video_id: &str, bytes: usize, when: SystemTime) {
        let kept = test
            .cache
            .keep(&source(video_id), download(test, bytes), when);
        assert!(kept.is_kept());
    }

    fn cached_ids(test: &TestCache) -> Vec<String> {
        let mut ids: Vec<String> = test
            .cache
            .cached_videos()
            .iter()
            .map(|entry| entry.source().as_str().to_owned())
            .collect();
        ids.sort();
        ids
    }

    #[test]
    fn creates_an_empty_download_folder_inside_the_cache() {
        let test = TestCache::new();
        let folder = test.cache.new_download_folder().unwrap();
        assert!(folder.path().is_dir());
        assert!(folder.path().starts_with(test.cache.root()));
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn creates_a_distinct_folder_for_each_download() {
        let test = TestCache::new();
        let first = test.cache.new_download_folder().unwrap();
        let second = test.cache.new_download_folder().unwrap();
        assert_ne!(first.path(), second.path());
    }

    #[test]
    fn skips_a_folder_name_left_over_by_an_earlier_run() {
        let test = TestCache::new();
        let first = test.cache.new_download_folder().unwrap();
        let next_name = format!(
            "{DOWNLOAD_PREFIX}{}-{}",
            std::process::id(),
            NEXT_FOLDER.load(Ordering::Relaxed)
        );
        fs::create_dir(test.cache.root().join(&next_name)).unwrap();
        let second = test.cache.new_download_folder().unwrap();
        assert_ne!(second.path(), first.path());
        assert!(second.path().is_dir());
    }

    #[test]
    fn deletes_a_download_folder_and_its_partial_files_when_dropped() {
        let test = TestCache::new();
        let folder = test.cache.new_download_folder().unwrap();
        fs::write(folder.path().join("video.mp4.part"), b"partial").unwrap();
        drop(folder);
        test.assert_empty();
    }

    #[test]
    fn fails_when_the_cache_root_is_a_file() {
        let test = TestCache::new();
        fs::create_dir_all(test.cache.root()).unwrap();
        let blocked = PlaybackCache::new(test.cache.root().join("not-a-folder"));
        fs::write(blocked.root(), b"file").unwrap();
        assert!(blocked.new_download_folder().is_err());
    }

    #[test]
    fn deletes_a_download_that_was_not_kept_when_dropped() {
        let test = TestCache::new();
        let video = download(&test, 10);
        assert!(video.path().is_file());
        assert_eq!(video.path().parent(), Some(video.folder()));
        assert_eq!(
            video.title().map(VideoTitle::as_str),
            Some("Kids group dance")
        );
        assert_eq!(
            video.thumbnail_file(),
            Some(video.folder().join("thumbnail.webp").as_path())
        );
        drop(video);
        test.assert_empty();
    }

    #[test]
    fn keeps_a_download_as_a_cached_video_with_its_title_and_thumbnail() {
        let test = TestCache::new();
        let video = test
            .cache
            .keep(&source("cK-nxKOJUY8"), download(&test, 100), now());
        assert!(video.is_kept());
        assert!(video.path().is_file());
        assert_eq!(
            video.folder().file_name().unwrap().to_str().unwrap(),
            entry_folder_name(&source("cK-nxKOJUY8"))
        );
        assert_eq!(
            video.title().map(VideoTitle::as_str),
            Some("Kids group dance")
        );
        assert_eq!(
            video.thumbnail_file(),
            Some(video.folder().join("thumbnail.webp").as_path())
        );
        let folder = video.folder().to_owned();
        drop(video);
        assert!(folder.join("video.mp4").is_file(), "kept once dropped");
        let names = test.entries();
        assert_eq!(names.len(), 1);
        assert!(
            names[0].starts_with("video-youtube_cK-nxKOJUY8-"),
            "{names:?}"
        );
    }

    #[test]
    fn finds_a_cached_video_without_downloading_it_again() {
        let test = TestCache::new();
        cache_video(&test, "cK-nxKOJUY8", 100, at(NOW - DAY));
        let hit = test.cache.find(&source("cK-nxKOJUY8"), now()).unwrap();
        assert!(hit.is_kept());
        assert_eq!(fs::read(hit.path()).unwrap().len(), 100);
        assert_eq!(
            hit.title().map(VideoTitle::as_str),
            Some("Kids group dance")
        );
        assert!(hit.thumbnail_file().unwrap().is_file());
        // Dated now: it is kept seven days from now.
        let entry = test.cache.cached_videos().pop().unwrap();
        assert_eq!(entry.last_used(), cache_time(now()));
        assert!(entry.is_in_use());
    }

    #[test]
    fn misses_a_video_that_is_not_cached() {
        let test = TestCache::new();
        assert!(test.cache.find(&source("cK-nxKOJUY8"), now()).is_none());
        cache_video(&test, "aaaaaaaaaaa", 10, now());
        assert!(test.cache.find(&source("cK-nxKOJUY8"), now()).is_none());
    }

    #[test]
    fn never_counts_a_partial_download_as_cached() {
        let test = TestCache::new();
        let partial = test.cache.new_download_folder().unwrap();
        fs::write(partial.path().join("video.mp4.part"), b"partial").unwrap();
        std::mem::forget(partial);
        assert_eq!(test.cache.cached_videos(), []);
        assert!(test.cache.find(&source("cK-nxKOJUY8"), now()).is_none());
        // A clean-up leaves a download alone: it may be in progress.
        let _ = test.cache.clean_up(now());
        assert_eq!(test.entries().len(), 1);
        test.cache.purge_downloads().unwrap();
        test.assert_empty();
    }

    #[test]
    fn deletes_a_cached_video_whose_file_is_truncated_and_misses_it() {
        let test = TestCache::new();
        cache_video(&test, "cK-nxKOJUY8", 100, now());
        let folder = test
            .cache
            .root()
            .join(entry_folder_name(&source("cK-nxKOJUY8")));
        fs::write(folder.join("video.mp4"), vec![7; 40]).unwrap();
        assert_eq!(test.cache.cached_videos(), [], "not listed");
        assert!(test.cache.find(&source("cK-nxKOJUY8"), now()).is_none());
        test.assert_empty();
    }

    #[test]
    fn deletes_a_cached_video_whose_file_or_record_is_missing() {
        for missing in ["video.mp4", RECORD_FILE] {
            let test = TestCache::new();
            cache_video(&test, "cK-nxKOJUY8", 100, now());
            let folder = test
                .cache
                .root()
                .join(entry_folder_name(&source("cK-nxKOJUY8")));
            fs::remove_file(folder.join(missing)).unwrap();
            assert!(test.cache.find(&source("cK-nxKOJUY8"), now()).is_none());
            test.assert_empty();
        }
    }

    #[test]
    fn deletes_a_cached_video_whose_record_is_corrupted_on_clean_up() {
        let test = TestCache::new();
        cache_video(&test, "cK-nxKOJUY8", 100, now());
        let folder = test
            .cache
            .root()
            .join(entry_folder_name(&source("cK-nxKOJUY8")));
        fs::write(folder.join(RECORD_FILE), "garbage").unwrap();
        let freed = test.cache.clean_up(now());
        assert_eq!(freed.errors.len(), 0, "{:?}", freed.errors);
        assert!(freed.bytes > 100);
        test.assert_empty();
    }

    #[test]
    fn replaces_an_earlier_copy_of_the_same_video() {
        let test = TestCache::new();
        cache_video(&test, "cK-nxKOJUY8", 100, at(NOW - DAY));
        cache_video(&test, "cK-nxKOJUY8", 50, now());
        let entries = test.cache.cached_videos();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].last_used(), cache_time(now()));
        let hit = test.cache.find(&source("cK-nxKOJUY8"), now()).unwrap();
        assert_eq!(fs::read(hit.path()).unwrap().len(), 50);
    }

    #[test]
    fn keeps_a_download_only_for_now_when_its_copy_is_in_use() {
        let test = TestCache::new();
        cache_video(&test, "cK-nxKOJUY8", 100, now());
        let playing = test.cache.find(&source("cK-nxKOJUY8"), now()).unwrap();
        let again = test
            .cache
            .keep(&source("cK-nxKOJUY8"), download(&test, 50), now());
        assert!(!again.is_kept());
        assert!(again.path().is_file());
        let temporary = again.folder().to_owned();
        drop(again);
        assert!(!temporary.exists(), "deleted once dropped");
        assert_eq!(fs::read(playing.path()).unwrap().len(), 100);
    }

    #[test]
    fn keeps_a_download_for_now_when_the_cache_cannot_store_it() {
        let test = TestCache::new();
        let video = download(&test, 10);
        // A file where the folder of the cached video should go.
        fs::write(
            test.cache
                .root()
                .join(entry_folder_name(&source("cK-nxKOJUY8"))),
            b"in the way",
        )
        .unwrap();
        let kept = test.cache.keep(&source("cK-nxKOJUY8"), video, now());
        assert!(!kept.is_kept());
        assert!(kept.path().is_file());
        assert_eq!(kept.mark_used(now()).ok(), Some(()), "nothing to mark");
        let folder = kept.folder().to_owned();
        drop(kept);
        assert!(!folder.exists());
    }

    #[test]
    fn lists_the_cached_videos_with_their_size() {
        let test = TestCache::new();
        assert_eq!(test.cache.cached_videos(), [], "empty cache");
        cache_video(&test, "aaaaaaaaaaa", 1000, now());
        cache_video(&test, "bbbbbbbbbbb", 10, at(NOW - DAY));
        assert_eq!(
            cached_ids(&test),
            ["youtube:aaaaaaaaaaa", "youtube:bbbbbbbbbbb"]
        );
        let entries = test.cache.cached_videos();
        let a = entries
            .iter()
            .find(|entry| entry.source() == &source("aaaaaaaaaaa"))
            .unwrap();
        // The video, its thumbnail and its record.
        assert!(a.bytes() > 1000 && a.bytes() < 1200, "{}", a.bytes());
        assert!(!a.is_in_use());
    }

    #[test]
    fn deletes_videos_exactly_seven_days_after_they_were_last_used() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 10, at(NOW - 7 * DAY));
        cache_video(&test, "bbbbbbbbbbb", 10, at(NOW - 7 * DAY + 1));
        let freed = test.cache.clean_up(now());
        assert_eq!(freed.errors.len(), 0, "{:?}", freed.errors);
        assert!(freed.bytes > 10);
        assert_eq!(cached_ids(&test), ["youtube:bbbbbbbbbbb"]);
    }

    #[test]
    fn keeps_a_video_marked_used_when_a_round_starts() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 10, at(NOW - 6 * DAY));
        let video = test
            .cache
            .find(&source("aaaaaaaaaaa"), at(NOW - 6 * DAY))
            .unwrap();
        video.mark_used(at(NOW - DAY)).unwrap();
        drop(video);
        let _ = test.cache.clean_up(now());
        assert_eq!(cached_ids(&test), ["youtube:aaaaaaaaaaa"]);
        assert_eq!(
            test.cache.cached_videos()[0].last_used(),
            cache_time(at(NOW - DAY))
        );
    }

    #[test]
    fn evicts_the_least_recently_used_videos_past_the_size_limit() {
        let limits = CacheLimits::new(CacheLimits::KEEP_FOR, 3000).unwrap();
        let test = TestCache::with_limits(limits);
        cache_video(&test, "aaaaaaaaaaa", 1000, at(NOW - DAY));
        cache_video(&test, "bbbbbbbbbbb", 1000, at(NOW - 3 * DAY));
        cache_video(&test, "ccccccccccc", 1000, now());
        cache_video(&test, "ddddddddddd", 1000, at(NOW - 2 * DAY));
        let _ = test.cache.clean_up(now());
        assert_eq!(
            cached_ids(&test),
            ["youtube:aaaaaaaaaaa", "youtube:ccccccccccc"]
        );
    }

    #[test]
    fn keeps_a_video_larger_than_the_limit_only_while_it_is_in_use() {
        let limits = CacheLimits::new(CacheLimits::KEEP_FOR, 500).unwrap();
        let test = TestCache::with_limits(limits);
        let big = test
            .cache
            .keep(&source("aaaaaaaaaaa"), download(&test, 1000), now());
        assert!(big.is_kept());
        let _ = test.cache.clean_up(now());
        assert_eq!(cached_ids(&test), ["youtube:aaaaaaaaaaa"], "in use");
        drop(big);
        let _ = test.cache.clean_up(now());
        test.assert_empty();
    }

    #[test]
    fn dates_again_a_video_last_used_after_now_when_the_clock_went_back() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 10, at(NOW + 365 * DAY));
        let _ = test.cache.clean_up(now());
        assert_eq!(test.cache.cached_videos()[0].last_used(), cache_time(now()));
        let _ = test.cache.clean_up(at(NOW + 7 * DAY));
        test.assert_empty();
    }

    #[test]
    fn dates_a_clock_set_before_1970_at_1970() {
        assert_eq!(
            cache_time(UNIX_EPOCH - Duration::from_secs(5)),
            CacheTime::from_unix_secs(0)
        );
        assert_eq!(
            cache_time(at(NOW) + Duration::from_millis(999)),
            CacheTime::from_unix_secs(NOW)
        );
    }

    #[test]
    fn cleans_up_a_missing_or_empty_cache() {
        let test = TestCache::new();
        let freed = test.cache.clean_up(now());
        assert_eq!(freed.bytes, 0);
        assert_eq!(freed.errors.len(), 0, "{:?}", freed.errors);
        fs::create_dir_all(test.cache.root()).unwrap();
        assert_eq!(test.cache.clean_up(now()).bytes, 0);
        assert_eq!(test.cache.empty().bytes, 0);
    }

    #[test]
    fn empties_the_cache_and_tells_the_space_freed() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 1000, now());
        cache_video(&test, "bbbbbbbbbbb", 2000, now());
        let total: u64 = test
            .cache
            .cached_videos()
            .iter()
            .map(CacheEntry::bytes)
            .sum();
        let freed = test.cache.empty();
        assert_eq!(freed.bytes, total);
        assert_eq!(freed.errors.len(), 0, "{:?}", freed.errors);
        test.assert_empty();
        assert_eq!(test.cache.empty().bytes, 0, "nothing left");
    }

    #[test]
    fn empties_the_cache_but_the_videos_in_use() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 1000, now());
        cache_video(&test, "bbbbbbbbbbb", 2000, now());
        let playing = test.cache.find(&source("bbbbbbbbbbb"), now()).unwrap();
        let _ = test.cache.empty();
        assert_eq!(cached_ids(&test), ["youtube:bbbbbbbbbbb"]);
        assert!(playing.path().is_file());
        drop(playing);
        let _ = test.cache.empty();
        test.assert_empty();
    }

    #[test]
    fn empties_damaged_videos_too_but_leaves_downloads_alone() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 1000, now());
        let folder = test
            .cache
            .root()
            .join(entry_folder_name(&source("aaaaaaaaaaa")));
        fs::remove_file(folder.join(RECORD_FILE)).unwrap();
        let download = test.cache.new_download_folder().unwrap();
        let _ = test.cache.empty();
        assert_eq!(test.entries().len(), 1);
        drop(download);
        test.assert_empty();
    }

    #[test]
    fn forgets_the_cached_video_of_one_source() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 1000, now());
        cache_video(&test, "bbbbbbbbbbb", 1000, now());
        let freed = test.cache.forget(&source("aaaaaaaaaaa"));
        assert!(freed.bytes > 1000);
        assert_eq!(cached_ids(&test), ["youtube:bbbbbbbbbbb"]);
        assert_eq!(test.cache.forget(&source("aaaaaaaaaaa")).bytes, 0, "gone");
        let playing = test.cache.find(&source("bbbbbbbbbbb"), now()).unwrap();
        assert_eq!(test.cache.forget(&source("bbbbbbbbbbb")).bytes, 0, "in use");
        drop(playing);
    }

    #[test]
    fn counts_every_handle_of_a_video_in_use() {
        let test = TestCache::new();
        cache_video(&test, "aaaaaaaaaaa", 10, now());
        let first = test.cache.find(&source("aaaaaaaaaaa"), now()).unwrap();
        let second = test.cache.find(&source("aaaaaaaaaaa"), now()).unwrap();
        drop(first);
        let _ = test.cache.empty();
        assert_eq!(cached_ids(&test), ["youtube:aaaaaaaaaaa"], "still in use");
        drop(second);
        let _ = test.cache.empty();
        test.assert_empty();
    }

    #[test]
    fn purges_only_download_folders() {
        let test = TestCache::new();
        let leftover = test.cache.new_download_folder().unwrap();
        fs::write(leftover.path().join("video.mp4"), b"video").unwrap();
        std::mem::forget(leftover);
        cache_video(&test, "aaaaaaaaaaa", 10, now());
        fs::create_dir(test.cache.root().join("settings")).unwrap();
        fs::write(test.cache.root().join("download-notes.txt"), b"keep").unwrap();

        test.cache.purge_downloads().unwrap();

        let names = test.entries();
        assert_eq!(names.len(), 3);
        assert_eq!(&names[..2], ["download-notes.txt", "settings"]);
        assert!(names[2].starts_with(ENTRY_PREFIX));
    }

    #[test]
    fn purging_a_missing_cache_does_nothing() {
        let test = TestCache::new();
        assert!(!test.cache.root().exists());
        assert!(test.cache.purge_downloads().is_ok());
    }

    #[test]
    fn leaves_other_files_in_the_cache_folder_alone() {
        let test = TestCache::new();
        fs::create_dir_all(test.cache.root().join("settings")).unwrap();
        fs::write(test.cache.root().join("video-notes.txt"), b"keep").unwrap();
        let _ = test.cache.clean_up(at(NOW + 100 * DAY));
        let _ = test.cache.empty();
        assert_eq!(test.entries(), ["settings", "video-notes.txt"]);
    }

    #[test]
    fn names_folders_apart_for_every_source() {
        let youtube = entry_folder_name(&source("cK-nxKOJUY8"));
        assert!(
            youtube.starts_with("video-youtube_cK-nxKOJUY8-"),
            "{youtube}"
        );
        let long = VideoSourceId::from_url(
            &VideoUrl::parse(&format!("https://example.com/{}", "a/".repeat(100))).unwrap(),
        );
        let name = entry_folder_name(&long);
        assert!(
            name.len() < ENTRY_PREFIX.len() + MAX_READABLE_NAME + 20,
            "{name}"
        );
        assert!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
        assert_ne!(name, entry_folder_name(&source("cK-nxKOJUY8")));
    }

    #[test]
    fn hashes_with_the_published_fnv_1a_values() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
