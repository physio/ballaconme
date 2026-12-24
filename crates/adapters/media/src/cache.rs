//! The temporary cache that holds reference videos while they are needed.
//!
//! Each download gets its own folder, so that deleting the folder also removes partial and
//! intermediate files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use choreography::VideoTitle;

/// The prefix of every download folder, so that [`VideoCache::purge`] never touches anything
/// else.
const FOLDER_PREFIX: &str = "download-";

/// Distinguishes the download folders created by this process.
static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);

/// A folder under which reference videos are downloaded and kept only while needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoCache {
    root: PathBuf,
}

impl VideoCache {
    /// A cache in `root`. The folder is created when the first download starts.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The folder that holds the download folders.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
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
                "{FOLDER_PREFIX}{}-{}",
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

    /// Deletes the download folders left behind by an earlier run that did not end cleanly.
    ///
    /// Call it when the app starts, before any download: it also deletes the folders of
    /// downloads in progress. Entries that are not download folders are left alone.
    ///
    /// # Errors
    ///
    /// Returns the first operating system error. A missing cache folder is not an error.
    pub fn purge(&self) -> io::Result<()> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let is_download = entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(FOLDER_PREFIX));
            if is_download && entry.file_type()?.is_dir() {
                fs::remove_dir_all(entry.path())?;
            }
        }
        Ok(())
    }
}

/// The folder of one download. Dropping it deletes the folder and everything in it.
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
}

impl Drop for DownloadFolder {
    fn drop(&mut self) {
        // Best effort: a file still open elsewhere is removed by the next purge.
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// A reference video in the cache, ready for decoding and playback.
///
/// Dropping it deletes the video: keep it only for as long as it is processed, or played
/// during the round.
#[derive(Debug)]
pub struct CachedVideo {
    file: PathBuf,
    title: Option<VideoTitle>,
    thumbnail: Option<PathBuf>,
    // Declared after the file so that it is dropped last, deleting the folder.
    folder: DownloadFolder,
}

impl CachedVideo {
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
    /// `file_name` of its download folder, deleted with it.
    #[must_use]
    pub fn with_thumbnail_file(self, file_name: Option<&str>) -> Self {
        let thumbnail = file_name.map(|name| self.folder.path().join(name));
        Self { thumbnail, ..self }
    }

    /// The picture the video site publishes for the video, as it was downloaded (any picture
    /// format, any size), when there is one. It lies in the download folder and is deleted
    /// with the video.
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

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// A cache in a fresh temporary folder, deleted with everything in it when dropped.
    pub struct TestCache {
        pub cache: VideoCache,
    }

    impl TestCache {
        pub fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "ballaconme-test-cache-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&root);
            Self {
                cache: VideoCache::new(root),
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
    use super::test_support::TestCache;
    use super::*;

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
            "{FOLDER_PREFIX}{}-{}",
            std::process::id(),
            NEXT_FOLDER.load(Ordering::Relaxed)
        );
        fs::create_dir(test.cache.root().join(&next_name)).unwrap();
        let second = test.cache.new_download_folder().unwrap();
        assert_ne!(second.path(), first.path());
        assert!(second.path().is_dir());
    }

    #[test]
    fn deletes_the_folder_and_its_files_when_dropped() {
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
        let blocked = VideoCache::new(test.cache.root().join("not-a-folder"));
        fs::write(blocked.root(), b"file").unwrap();
        assert!(blocked.new_download_folder().is_err());
    }

    #[test]
    fn deletes_the_video_and_its_folder_when_the_cached_video_is_dropped() {
        let test = TestCache::new();
        let folder = test.cache.new_download_folder().unwrap();
        fs::write(folder.path().join("video.mp4"), b"video").unwrap();
        let video = CachedVideo::new(folder, "video.mp4");
        assert!(video.path().is_file());
        assert_eq!(video.path().parent(), Some(video.folder()));
        drop(video);
        test.assert_empty();
    }

    #[test]
    fn keeps_the_title_with_the_video_until_it_is_deleted() {
        let test = TestCache::new();
        let folder = test.cache.new_download_folder().unwrap();
        fs::write(folder.path().join("video.mp4"), b"video").unwrap();
        let video = CachedVideo::new(folder, "video.mp4");
        assert_eq!(video.title(), None);
        let title = VideoTitle::new("Kids group dance").unwrap();
        let video = video.with_title(Some(title.clone()));
        assert_eq!(video.title(), Some(&title));
        assert!(video.path().is_file(), "naming it keeps the file");
        drop(video);
        test.assert_empty();
    }

    #[test]
    fn keeps_the_published_thumbnail_with_the_video_until_it_is_deleted() {
        let test = TestCache::new();
        let folder = test.cache.new_download_folder().unwrap();
        fs::write(folder.path().join("video.mp4"), b"video").unwrap();
        fs::write(folder.path().join("thumbnail.webp"), b"picture").unwrap();
        let video = CachedVideo::new(folder, "video.mp4");
        assert_eq!(video.thumbnail_file(), None);
        let video = video.with_thumbnail_file(Some("thumbnail.webp"));
        let thumbnail = video.thumbnail_file().unwrap().to_owned();
        assert_eq!(thumbnail, video.folder().join("thumbnail.webp"));
        assert!(thumbnail.is_file());
        drop(video);
        assert!(!thumbnail.exists());
        test.assert_empty();
    }

    #[test]
    fn purges_only_download_folders() {
        let test = TestCache::new();
        let leftover = test.cache.new_download_folder().unwrap();
        fs::write(leftover.path().join("video.mp4"), b"video").unwrap();
        std::mem::forget(leftover);
        fs::create_dir(test.cache.root().join("settings")).unwrap();
        fs::write(test.cache.root().join("download-notes.txt"), b"keep").unwrap();

        test.cache.purge().unwrap();

        assert_eq!(test.entries(), ["download-notes.txt", "settings"]);
    }

    #[test]
    fn purging_a_missing_cache_does_nothing() {
        let test = TestCache::new();
        assert!(!test.cache.root().exists());
        assert!(test.cache.purge().is_ok());
    }

    #[test]
    fn purging_an_empty_cache_does_nothing() {
        let test = TestCache::new();
        fs::create_dir_all(test.cache.root()).unwrap();
        test.cache.purge().unwrap();
        test.assert_empty();
    }
}
