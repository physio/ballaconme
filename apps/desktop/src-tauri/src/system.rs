//! The real ports of the engine: yt-dlp and the playback cache, ffmpeg (frames, video
//! thumbnails and candidate snapshots), the JSON choreography store, the ONNX pose estimator,
//! the webcam and the colleagues' server, in the app's folders, with the tools and pose models
//! the installer ships.

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use body::PoseEstimatorError;
use choreography::{
    CacheEntry, Cancellation, ChoreographyStore, DownloadProgress, FrameDecoder, SnapshotTaker,
    VideoSource, VideoSourceError, VideoSourceId, VideoThumbnail, VideoUrl,
};
use media::{
    CachedVideo, CaptureFormat, FfmpegFrameDecoder, FfmpegSnapshotTaker, FfmpegThumbnailMaker,
    ModelStore, OnnxPoseEstimator, PlaybackCache, PoseEstimatorConfig, PublishedThumbnailError,
    PublishedThumbnails, ThumbnailError, YtDlpUpdater, YtDlpVersion, YtDlpVideoSource,
};
use session::CameraError;
use sharing::ColleaguesClient;
use storage::JsonChoreographyStore;

use crate::engine::{Colleagues, EnginePorts};
use crate::tools::{SHIPPED_YT_DLP_VERSION, ToolSearch};

/// Where the app keeps its files.
///
/// On Windows the app cache and app local data folders are the same folder, so the folders
/// are distinct subfolders: the asset protocol serves only the video folder to the UI, which
/// must therefore hold nothing but the playback cache: reference videos, the pictures their
/// sites publish and their cache records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppFolders {
    /// The playback cache, which keeps the downloaded reference videos for a while:
    /// `<app cache>/videos`.
    pub videos: PathBuf,
    /// The model store: `<app local data>/models`.
    pub models: PathBuf,
    /// The choreography store: `<app local data>/choreographies`.
    pub choreographies: PathBuf,
    /// The copies of yt-dlp updated after the installation: `<app local data>/tools`.
    pub tools: PathBuf,
    /// The colleagues' server's files: the access file `colleagues-server.json` and the
    /// sharing queue in `sharing/queue`, right in `<app local data>`. Never served to the UI.
    pub colleagues: PathBuf,
}

impl AppFolders {
    /// The folders inside the app's `cache` and `local_data` folders.
    #[must_use]
    pub fn new(cache: &Path, local_data: &Path) -> Self {
        Self {
            videos: cache.join("videos"),
            models: local_data.join("models"),
            choreographies: local_data.join("choreographies"),
            tools: local_data.join("tools"),
            colleagues: local_data.to_owned(),
        }
    }
}

/// The real ports of the engine.
#[derive(Debug)]
pub struct SystemPorts {
    videos: PlaybackCache,
    store: JsonChoreographyStore,
    models: ModelStore,
    tools: ToolSearch,
    yt_dlp_updates: YtDlpUpdater,
    colleagues: ColleaguesClient,
    published: PublishedThumbnails,
}

impl SystemPorts {
    /// Ports keeping their files in `folders`, running the tools `tools` finds. A damaged access
    /// file of the colleagues' server is reported and read as no server: the teacher pastes the
    /// invitation again.
    #[must_use]
    pub fn new(folders: &AppFolders, tools: ToolSearch) -> Self {
        let (colleagues, problem) = ColleaguesClient::open(&folders.colleagues);
        if let Some(problem) = problem {
            eprintln!("the colleagues' server is forgotten: {problem}");
        }
        Self {
            colleagues,
            videos: PlaybackCache::new(&folders.videos),
            store: JsonChoreographyStore::new(&folders.choreographies),
            models: ModelStore::new(&folders.models),
            tools,
            yt_dlp_updates: YtDlpUpdater::new(&folders.tools),
            published: PublishedThumbnails::default(),
        }
    }

    /// The same ports, fetching the pictures youtube.com publishes from `base` instead of
    /// [`media::YOUTUBE_THUMBNAIL_BASE`]: a local server, in tests.
    #[must_use]
    pub fn with_published_thumbnails(mut self, base: &str) -> Self {
        self.published = PublishedThumbnails::new(base);
        self
    }

    /// The same ports, taking the pose models from `folder` first: the `models` folder the
    /// installer puts next to the app's executable. Without a model there, the model store
    /// downloads it.
    #[must_use]
    pub fn with_shipped_models(mut self, folder: &Path) -> Self {
        self.models = self.models.with_shipped_models(folder);
        self
    }

    /// Deletes the partial downloads left by a run that did not end cleanly, then cleans the
    /// playback cache up now: at start, before any download, and at exit.
    ///
    /// # Errors
    ///
    /// Returns the first operating system error.
    pub fn purge_videos(&self) -> io::Result<()> {
        self.videos.purge_downloads()?;
        let freed = self.videos.clean_up(self.now());
        freed.errors.into_iter().next().map_or(Ok(()), Err)
    }
}

impl EnginePorts for SystemPorts {
    type Video = CachedVideo;
    type Estimator = OnnxPoseEstimator;
    type Camera = camera::Webcam;

    fn fetch_video(
        &self,
        url: &VideoUrl,
        on_progress: &mut dyn FnMut(DownloadProgress),
        cancellation: &Cancellation,
    ) -> Result<CachedVideo, VideoSourceError> {
        let tools = self.tools.locate();
        let shipped_version = tools
            .yt_dlp_shipped
            .then(|| SHIPPED_YT_DLP_VERSION.parse::<YtDlpVersion>().ok())
            .flatten();
        let yt_dlp = self
            .yt_dlp_updates
            .preferred(&tools.yt_dlp, shipped_version);
        // yt-dlp breaks when video sites change: a failure a newer yt-dlp may fix updates it
        // into the user's folder once per run, and the download is tried again with it.
        let downloaded =
            self.yt_dlp_updates
                .fetch_updating_once(&yt_dlp, cancellation, &mut |executable| {
                    let mut source = YtDlpVideoSource::new(executable, self.videos.clone());
                    if tools.ffmpeg_found {
                        source = source.with_ffmpeg_location(&tools.ffmpeg);
                    }
                    source.fetch(url, on_progress, cancellation)
                })?;
        Ok(self
            .videos
            .keep(&VideoSourceId::from_url(url), downloaded, self.now()))
    }

    fn cached_video(&self, source: &VideoSourceId) -> Option<CachedVideo> {
        self.videos.find(source, self.now())
    }

    fn mark_video_used(&self, video: &CachedVideo) {
        // Not dated is not fatal: the video is only deleted a little earlier.
        let _ = video.mark_used(self.now());
    }

    fn cached_videos(&self) -> Vec<CacheEntry> {
        self.videos.cached_videos()
    }

    fn clean_up_video_cache(&self) {
        // What cannot be deleted now (a file still open) is deleted by a later clean-up.
        let _ = self.videos.clean_up(self.now());
    }

    fn empty_video_cache(&self) -> u64 {
        self.videos.empty().bytes
    }

    fn forget_cached_video(&self, source: &VideoSourceId) {
        let _ = self.videos.forget(source);
    }

    fn choreography_store(&self) -> &dyn ChoreographyStore {
        &self.store
    }

    fn colleagues(&self) -> &dyn Colleagues {
        &self.colleagues
    }

    fn make_thumbnail(
        &self,
        published: &Path,
        cancellation: &Cancellation,
    ) -> Result<VideoThumbnail, ThumbnailError> {
        FfmpegThumbnailMaker::new(self.tools.locate().ffmpeg).make(published, cancellation)
    }

    fn published_thumbnail(
        &self,
        source: &VideoSourceId,
    ) -> Result<VideoThumbnail, PublishedThumbnailError> {
        self.published.fetch(source)
    }

    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn frame_decoder(&self) -> Box<dyn FrameDecoder<Video = Path> + '_> {
        let tools = self.tools.locate();
        Box::new(FfmpegFrameDecoder::new(tools.ffmpeg, tools.ffprobe))
    }

    fn snapshot_taker(&self) -> Box<dyn SnapshotTaker<Video = Path> + '_> {
        let tools = self.tools.locate();
        Box::new(FfmpegSnapshotTaker::new(tools.ffmpeg, tools.ffprobe))
    }

    fn reference_pose_estimator(&self) -> Result<OnnxPoseEstimator, PoseEstimatorError> {
        OnnxPoseEstimator::load(&self.models, PoseEstimatorConfig::reference_video())
    }

    fn live_pose_estimator(&self) -> Result<OnnxPoseEstimator, PoseEstimatorError> {
        OnnxPoseEstimator::load(&self.models, PoseEstimatorConfig::live())
    }

    fn camera_names(&self) -> Result<Vec<String>, CameraError> {
        camera::names()
    }

    fn open_camera(&self, index: u32) -> Result<(camera::Webcam, CaptureFormat), CameraError> {
        camera::open(index)
    }
}

/// The webcam, through Media Foundation on Windows.
#[cfg(windows)]
mod camera {
    use media::CaptureFormat;
    use session::CameraError;

    pub use media::Webcam;

    pub fn names() -> Result<Vec<String>, CameraError> {
        Webcam::names()
    }

    pub fn open(index: u32) -> Result<(Webcam, CaptureFormat), CameraError> {
        let webcam = Webcam::open(index)?;
        let format = webcam.format();
        Ok((webcam, format))
    }
}

/// No webcam adapter exists for other systems yet: there is no camera.
#[cfg(not(windows))]
mod camera {
    use body::Frame;
    use media::CaptureFormat;
    use session::{Camera, CameraError};

    /// A camera that cannot exist.
    pub enum Webcam {}

    impl Camera for Webcam {
        fn next_frame(&mut self) -> Result<Frame, CameraError> {
            match *self {}
        }
    }

    pub fn names() -> Result<Vec<String>, CameraError> {
        Ok(Vec::new())
    }

    pub fn open(_index: u32) -> Result<(Webcam, CaptureFormat), CameraError> {
        Err(CameraError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use choreography::VideoSourceId;

    use super::*;
    use crate::test_support::TempFolder;
    use crate::tools::ToolEnvironment;

    fn ports(root: &Path) -> (SystemPorts, AppFolders) {
        let folders = AppFolders::new(&root.join("app"), &root.join("app"));
        let tools = ToolSearch::new(ToolEnvironment::default());
        (SystemPorts::new(&folders, tools), folders)
    }

    #[test]
    fn keeps_videos_apart_from_models_and_choreographies_in_a_shared_folder() {
        let shared = Path::new("C:/Users/teacher/AppData/Local/app");
        let folders = AppFolders::new(shared, shared);
        assert_eq!(folders.videos, shared.join("videos"));
        assert_eq!(folders.models, shared.join("models"));
        assert_eq!(folders.choreographies, shared.join("choreographies"));
        assert_eq!(folders.tools, shared.join("tools"));
        assert_eq!(folders.colleagues, shared);
        assert!(!folders.models.starts_with(&folders.videos));
        assert!(!folders.colleagues.starts_with(&folders.videos));
        assert!(!folders.choreographies.starts_with(&folders.videos));
        assert!(!folders.tools.starts_with(&folders.videos));
    }

    #[test]
    fn puts_each_folder_in_the_app_folder_it_belongs_to() {
        let folders = AppFolders::new(Path::new("cache"), Path::new("data"));
        assert!(folders.videos.starts_with("cache"));
        assert!(folders.models.starts_with("data"));
        assert!(folders.choreographies.starts_with("data"));
        assert!(folders.tools.starts_with("data"));
        assert!(folders.colleagues.starts_with("data"));
    }

    #[test]
    fn starts_without_a_colleagues_server() {
        let root = TempFolder::new();
        let (ports, folders) = ports(root.path());
        assert_eq!(ports.colleagues().connection(), None);
        assert!(!ports.colleagues().shares());
        assert!(ports.colleagues().lookup(&|_| {}).is_none());
        // Sending an empty queue without a server does nothing.
        ports.colleagues().send_queue();
        assert!(!folders.colleagues.join(sharing::ACCESS_FILE).exists());
    }

    #[test]
    fn reads_a_damaged_access_file_as_no_colleagues_server() {
        let root = TempFolder::new();
        let folders = AppFolders::new(&root.path().join("app"), &root.path().join("app"));
        fs::create_dir_all(&folders.colleagues).unwrap();
        fs::write(folders.colleagues.join(sharing::ACCESS_FILE), b"{").unwrap();
        let ports = SystemPorts::new(&folders, ToolSearch::new(ToolEnvironment::default()));
        assert_eq!(ports.colleagues().connection(), None);
    }

    #[test]
    fn purges_leftover_downloads_but_nothing_else() {
        let root = TempFolder::new();
        let (ports, folders) = ports(root.path());
        fs::create_dir_all(folders.videos.join("download-1-0")).unwrap();
        fs::write(folders.videos.join("download-1-0").join("video.mp4"), b"x").unwrap();
        fs::create_dir_all(&folders.models).unwrap();
        ports.purge_videos().unwrap();
        assert!(!folders.videos.join("download-1-0").exists());
        assert!(folders.models.exists());
    }

    #[test]
    fn starts_with_an_empty_playback_cache() {
        let root = TempFolder::new();
        let (ports, _folders) = ports(root.path());
        let url = VideoUrl::parse("https://youtu.be/abcdefghijk").unwrap();
        let source = VideoSourceId::from_url(&url);
        assert_eq!(ports.cached_videos(), []);
        assert!(ports.cached_video(&source).is_none());
        assert_eq!(ports.empty_video_cache(), 0);
        ports.clean_up_video_cache();
        ports.forget_cached_video(&source);
    }

    #[test]
    fn purging_without_a_video_folder_succeeds() {
        let root = TempFolder::new();
        let (ports, _folders) = ports(root.path());
        ports.purge_videos().unwrap();
    }

    #[test]
    fn stores_choreographies_in_their_own_folder() {
        let root = TempFolder::new();
        let (ports, folders) = ports(root.path());
        let url = VideoUrl::parse("https://youtu.be/abcdefghijk").unwrap();
        assert_eq!(
            ports
                .choreography_store()
                .load(&VideoSourceId::from_url(&url))
                .unwrap(),
            None
        );
        assert_eq!(ports.store.folder(), folders.choreographies);
    }

    #[test]
    fn reports_a_missing_yt_dlp_as_a_missing_tool() {
        let root = TempFolder::new();
        let folders = AppFolders::new(&root.path().join("app"), &root.path().join("app"));
        let nowhere = ToolEnvironment {
            path: Some(root.path().join("empty").into_os_string()),
            ..ToolEnvironment::default()
        };
        let ports = SystemPorts::new(&folders, ToolSearch::new(nowhere));
        let url = VideoUrl::parse("https://youtu.be/abcdefghijk").unwrap();
        // The bare name is still looked up on the real PATH by the operating system.
        if ToolSearch::of_this_process()
            .find(crate::tools::Tool::YtDlp)
            .is_some()
        {
            return;
        }
        let result = ports.fetch_video(&url, &mut |_| {}, &Cancellation::new());
        assert!(matches!(result, Err(VideoSourceError::ToolMissing)));
    }

    #[test]
    fn loads_the_live_pose_models_the_installation_ships() {
        // The shipped folder must hold real models; without them the store would download.
        let Some(models) = std::env::var_os("BALLACONME_MODELS_DIR") else {
            return;
        };
        let root = TempFolder::new();
        let folders = AppFolders::new(&root.path().join("app"), &root.path().join("app"));
        // A model store that cannot be written: only the shipped models can be used.
        fs::create_dir_all(root.path().join("app")).unwrap();
        fs::write(&folders.models, b"not a folder").unwrap();
        let ports = SystemPorts::new(&folders, ToolSearch::new(ToolEnvironment::default()))
            .with_shipped_models(Path::new(&models));
        assert!(ports.live_pose_estimator().is_ok());
    }

    #[test]
    fn ships_exactly_the_pose_models_the_model_store_knows() {
        let inputs: serde_json::Value =
            serde_json::from_str(include_str!("../../../../packaging/bundle-inputs.json")).unwrap();
        let shipped = inputs["models"].as_array().unwrap();
        assert_eq!(shipped.len(), media::ModelArchive::ALL.len());
        for (entry, model) in shipped.iter().zip(media::ModelArchive::ALL) {
            let hex = model.sha256().iter().fold(String::new(), |mut hex, byte| {
                use std::fmt::Write as _;
                let _ = write!(hex, "{byte:02x}");
                hex
            });
            assert_eq!(entry["name"], model.name());
            assert_eq!(entry["url"], model.url());
            assert_eq!(entry["sha256"], hex.as_str(), "{}", model.name());
            assert_eq!(entry["archiveSize"], model.archive_size());
            assert_eq!(entry["modelSize"], model.model_size());
        }
    }

    #[test]
    fn reports_missing_pose_models_without_the_network() {
        let root = TempFolder::new();
        let (ports, folders) = ports(root.path());
        // A model folder that cannot be created makes the store fail before any download.
        fs::create_dir_all(folders.models.parent().unwrap()).unwrap();
        fs::write(&folders.models, b"not a folder").unwrap();
        assert!(matches!(
            ports.live_pose_estimator(),
            Err(PoseEstimatorError::ModelUnavailable(_))
        ));
    }
}
