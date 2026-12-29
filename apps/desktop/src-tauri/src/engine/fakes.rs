//! Fake ports for the engine's tests: no network, no tools, no models, no camera.

use core::ops::ControlFlow;
use core::time::Duration;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use body::{Frame, Keypoint, Landmark, Pose, PoseEstimator, PoseEstimatorError};
use choreography::{
    AnalysisKey, AnalysisProfile, CacheEntry, Cancellation, Cast, ChoreographyStore,
    ChoreographyStoreError, CommunityEntry, CommunityPage, CommunityQuery, DecodedFrame,
    DownloadProgress, FrameDecoder, FrameDecoderError, FrameRate, FrameSize, Shared,
    SharedAnalyses, SharedAnalysesError, SharedAnalysis, SnapshotCrop, SnapshotError,
    SnapshotPicture, SnapshotTaker, StoredCasts, Timestamp, VideoInfo, VideoSourceError,
    VideoSourceId, VideoThumbnail, VideoTitle, VideoUrl,
};
use media::{CaptureFormat, PublishedThumbnailError, ThumbnailError};
use session::{Camera, CameraError};
use sharing::{ConnectError, Connection, ServerHealth, ServerInvitation, SwitchError};

use super::{Colleagues, EnginePorts, LocalVideo};

/// The capture format of the fake camera.
pub const CAMERA_FORMAT: (u32, u32, u32) = (640, 480, 30);

/// The wall-clock time of the fake ports: 2026-12-23 12:00 UTC.
pub const NOW_UNIX_SECS: u64 = 1_798_027_200;

/// A local copy of a video that counts how many copies are in use.
#[derive(Debug)]
pub struct FakeVideo {
    path: PathBuf,
    title: Option<VideoTitle>,
    thumbnail: Option<PathBuf>,
    source: VideoSourceId,
    alive: Arc<AtomicUsize>,
}

/// The size of every video the fake downloads, in bytes.
pub const VIDEO_BYTES: u64 = 100;

/// A video in the fake playback cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeCached {
    /// What it takes.
    pub bytes: u64,
    /// When it was last prepared or danced.
    pub last_used: SystemTime,
    /// Its title.
    pub title: Option<VideoTitle>,
}

impl LocalVideo for FakeVideo {
    fn path(&self) -> &Path {
        &self.path
    }

    fn title(&self) -> Option<&VideoTitle> {
        self.title.as_ref()
    }

    fn thumbnail_file(&self) -> Option<&Path> {
        self.thumbnail.as_deref()
    }
}

/// A JPEG image of `width` × `height` pixels as far as its headers tell, without picture data.
pub fn jpeg_of(width: u16, height: u16) -> Vec<u8> {
    let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08];
    jpeg.extend(height.to_be_bytes());
    jpeg.extend(width.to_be_bytes());
    jpeg.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
    jpeg
}

/// A video thumbnail of `width` × `height` pixels.
pub fn thumbnail_of(width: u16, height: u16) -> VideoThumbnail {
    VideoThumbnail::from_jpeg(jpeg_of(width, height)).unwrap()
}

impl Drop for FakeVideo {
    fn drop(&mut self) {
        self.alive.fetch_sub(1, Ordering::SeqCst);
    }
}

/// How the fake download goes.
#[derive(Debug, Clone)]
pub enum Download {
    /// Reports half, then all of 100 bytes, and succeeds.
    Succeeds,
    /// Fails at once.
    Fails(VideoSourceError),
    /// Reports progress until it is cancelled.
    UntilCancelled,
}

/// What the reference dancer does in the fake reference video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dancer {
    /// Swings their arms in every sampled frame: the whole video is danced.
    Dancing,
    /// Stands still: nothing is danced.
    Still,
    /// Is never found.
    Absent,
    /// Swings their arms in every sampled frame, next to a large poster of a person, which is
    /// found in every frame too, reported first.
    WithPoster,
    /// Sways from side to side with their left arm raised: the whole video is danced, always
    /// in the same, lopsided pose.
    LeftArmUp,
    /// Swings their arms in every sampled frame, at the centre for the first half of the
    /// video, then, after a camera cut, far to the right: person tracking and track stitching
    /// see two people, each on screen for half of the video.
    CutAway,
    /// Swings their arms in every sampled frame at the centre, while a second dancer, on the
    /// left, enters halfway through the video and swings theirs from then on: a duo whose
    /// second dancer enters late.
    WithLateEntry,
}

/// How the fake camera behaves.
#[derive(Debug, Clone)]
pub struct CameraScript {
    /// Why opening fails, if it does.
    pub open_error: Option<CameraError>,
    /// The time between two frames.
    pub frame_interval: Duration,
    /// After this many frames, the camera sends nothing for the given time, once.
    pub stall: Option<(u64, Duration)>,
    /// After this many frames, the camera is disconnected.
    pub disconnect_after: Option<u64>,
}

impl Default for CameraScript {
    fn default() -> Self {
        Self {
            open_error: None,
            frame_interval: Duration::from_millis(5),
            stall: None,
            disconnect_after: None,
        }
    }
}

/// How the fake colleagues' server answers a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connecting {
    /// It knows the key, labelled "Anna".
    Succeeds,
    /// It cannot be reached.
    Unreachable,
    /// It does not know the key.
    KeyRefused,
    /// It is no colleagues' server.
    NotAServer,
}

/// The size of every shared analysis the fake server sends, in bytes.
pub const ANALYSIS_BYTES: u64 = 4096;

/// A fake colleagues' server, scripted by the tests, which records what it is asked.
pub struct FakeColleagues {
    /// The server of this computer, if any.
    pub connection: Mutex<Option<Connection>>,
    /// How the next connection goes.
    pub connecting: Mutex<Connecting>,
    /// The analyses the server holds.
    pub analyses: Mutex<HashMap<AnalysisKey, SharedAnalysis>>,
    /// Why looking an analysis up fails, if it does.
    pub find_error: Mutex<Option<SharedAnalysesError>>,
    /// Whether looking an analysis up waits until it is cancelled.
    pub find_until_cancelled: AtomicBool,
    /// The analyses looked up, in order.
    pub looked_up: Mutex<Vec<AnalysisKey>>,
    /// The analyses offered, in order.
    pub offered: Mutex<Vec<SharedAnalysis>>,
    /// How many times the sharing queue was sent.
    pub queue_sends: AtomicUsize,
    /// The community library it lists, in its order, whatever the profile.
    pub community: Mutex<Vec<CommunityEntry>>,
    /// Why listing the community library fails, if it does.
    pub browse_error: Mutex<Option<SharedAnalysesError>>,
    /// The pages of the community library asked for, with whether the teacher asked again.
    pub browsed: Mutex<Vec<(CommunityQuery, bool)>>,
}

impl FakeColleagues {
    fn new() -> Self {
        Self {
            connection: Mutex::new(None),
            connecting: Mutex::new(Connecting::Succeeds),
            analyses: Mutex::new(HashMap::new()),
            find_error: Mutex::new(None),
            find_until_cancelled: AtomicBool::new(false),
            looked_up: Mutex::new(Vec::new()),
            offered: Mutex::new(Vec::new()),
            queue_sends: AtomicUsize::new(0),
            community: Mutex::new(Vec::new()),
            browse_error: Mutex::new(None),
            browsed: Mutex::new(Vec::new()),
        }
    }

    /// Connects this computer to the server, ready, sharing as `sharing` says.
    pub fn connect_ready(&self, sharing: bool) {
        *self.connection.lock().unwrap() = Some(Connection {
            host: "ballaconme.example.org".into(),
            label: "Anna".into(),
            sharing,
            health: ServerHealth::Ready,
        });
    }

    /// Sets how the server fared lately.
    pub fn set_health(&self, health: ServerHealth) {
        if let Some(connection) = self.connection.lock().unwrap().as_mut() {
            connection.health = health;
        }
    }

    /// How many times the sharing queue was sent.
    pub fn queue_sends(&self) -> usize {
        self.queue_sends.load(Ordering::SeqCst)
    }
}

impl Colleagues for FakeColleagues {
    fn lookup<'a>(
        &'a self,
        on_download: &'a dyn Fn(DownloadProgress),
    ) -> Option<Box<dyn SharedAnalyses + 'a>> {
        let ready = self
            .connection
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|connection| connection.health == ServerHealth::Ready);
        ready.then(|| {
            Box::new(FakeLookup {
                server: self,
                on_download,
            }) as Box<dyn SharedAnalyses + 'a>
        })
    }

    fn community(&self, retry: bool) -> Box<dyn SharedAnalyses + '_> {
        Box::new(FakeBrowsing {
            server: self,
            retry,
        })
    }

    fn shares(&self) -> bool {
        self.connection
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|connection| connection.sharing)
    }

    fn offer(&self, analysis: SharedAnalysis) {
        self.offered.lock().unwrap().push(analysis);
    }

    fn send_queue(&self) {
        self.queue_sends.fetch_add(1, Ordering::SeqCst);
    }

    fn connection(&self) -> Option<Connection> {
        self.connection.lock().unwrap().clone()
    }

    fn connect(&self, _invitation: ServerInvitation) -> Result<Connection, ConnectError> {
        match *self.connecting.lock().unwrap() {
            Connecting::Succeeds => {}
            Connecting::Unreachable => {
                return Err(ConnectError::Unreachable("timed out".into()));
            }
            Connecting::KeyRefused => return Err(ConnectError::KeyRefused),
            Connecting::NotAServer => return Err(ConnectError::NotAServer("404".into())),
        }
        let sharing = self
            .connection()
            .is_none_or(|connection| connection.sharing);
        self.connect_ready(sharing);
        Ok(self.connection().unwrap())
    }

    fn disconnect(&self) -> std::io::Result<()> {
        *self.connection.lock().unwrap() = None;
        Ok(())
    }

    fn set_sharing(&self, sharing: bool) -> Result<Connection, SwitchError> {
        let mut connection = self.connection.lock().unwrap();
        let connection = connection.as_mut().ok_or(SwitchError::NotConnected)?;
        connection.sharing = sharing;
        Ok(connection.clone())
    }
}

/// The fake server's analyses for one preparation.
struct FakeLookup<'a> {
    server: &'a FakeColleagues,
    on_download: &'a dyn Fn(DownloadProgress),
}

impl SharedAnalyses for FakeLookup<'_> {
    fn find(
        &self,
        key: &AnalysisKey,
        cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        self.server.looked_up.lock().unwrap().push(*key);
        if self.server.find_until_cancelled.load(Ordering::SeqCst) {
            while !cancellation.is_cancelled() {
                std::thread::sleep(Duration::from_millis(2));
            }
            return Err(SharedAnalysesError::Unreachable("cancelled".into()));
        }
        if let Some(error) = self.server.find_error.lock().unwrap().clone() {
            return Err(error);
        }
        let found = self.server.analyses.lock().unwrap().get(key).cloned();
        if found.is_some() {
            (self.on_download)(DownloadProgress::new(0, Some(ANALYSIS_BYTES)));
            (self.on_download)(DownloadProgress::new(ANALYSIS_BYTES, Some(ANALYSIS_BYTES)));
        }
        Ok(found)
    }

    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError> {
        self.server.offer(analysis.clone());
        Ok(Shared::Stored)
    }

    fn browse(
        &self,
        _profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        CommunityPage::new(query.page(), query.per_page(), 0, Vec::new())
            .map_err(|error| SharedAnalysesError::Invalid(error.to_string()))
    }
}

/// The fake server's community library, as the library grid browses it: a server that failed
/// a moment ago is not asked, unless the teacher asked again.
struct FakeBrowsing<'a> {
    server: &'a FakeColleagues,
    retry: bool,
}

impl SharedAnalyses for FakeBrowsing<'_> {
    fn find(
        &self,
        _key: &AnalysisKey,
        _cancellation: &Cancellation,
    ) -> Result<Option<SharedAnalysis>, SharedAnalysesError> {
        Ok(None)
    }

    fn share(&self, analysis: &SharedAnalysis) -> Result<Shared, SharedAnalysesError> {
        self.server.offer(analysis.clone());
        Ok(Shared::Stored)
    }

    fn browse(
        &self,
        _profile: &AnalysisProfile,
        query: &CommunityQuery,
    ) -> Result<CommunityPage, SharedAnalysesError> {
        let health = self.server.connection().map(|connection| connection.health);
        if health.is_none() || (health == Some(ServerHealth::Unreachable) && !self.retry) {
            return Err(SharedAnalysesError::Unreachable("left alone".into()));
        }
        self.server
            .browsed
            .lock()
            .unwrap()
            .push((query.clone(), self.retry));
        if let Some(error) = self.server.browse_error.lock().unwrap().clone() {
            return Err(error);
        }
        let matching: Vec<CommunityEntry> = self
            .server
            .community
            .lock()
            .unwrap()
            .iter()
            .filter(|entry| {
                query
                    .search()
                    .is_none_or(|search| search.matches(entry.title()))
            })
            .cloned()
            .collect();
        let start = usize::try_from(query.offset()).unwrap_or(usize::MAX);
        let entries = matching
            .iter()
            .skip(start)
            .take(query.per_page() as usize)
            .cloned()
            .collect();
        CommunityPage::new(
            query.page(),
            query.per_page(),
            matching.len() as u64,
            entries,
        )
        .map_err(|error| SharedAnalysesError::Invalid(error.to_string()))
    }
}

/// Fake ports, scripted by the tests, which also count what is alive.
pub struct FakePorts {
    /// How the next downloads go.
    pub download: Mutex<Download>,
    /// Set while a download reports progress.
    pub downloading: AtomicBool,
    /// How many local copies of videos are in use.
    pub videos_alive: Arc<AtomicUsize>,
    downloads: AtomicUsize,
    /// The fake playback cache, by video source id.
    pub cache: Mutex<HashMap<VideoSourceId, FakeCached>>,
    /// Whether the cache keeps the downloads.
    pub caches_downloads: AtomicBool,
    /// How many times the playback cache was cleaned up.
    pub cache_clean_ups: AtomicUsize,
    /// The videos marked as used when a round started, in order.
    pub marked_used: Mutex<Vec<VideoSourceId>>,
    /// The casts stored.
    pub store: Mutex<HashMap<VideoSourceId, Cast>>,
    /// Why saving in the store fails, if it does.
    pub store_save_error: Mutex<Option<ChoreographyStoreError>>,
    /// Why listing the store fails, if it does.
    pub store_list_error: Mutex<Option<ChoreographyStoreError>>,
    /// Why deleting from the store fails, if it does.
    pub store_delete_error: Mutex<Option<ChoreographyStoreError>>,
    /// The title the downloads report.
    pub video_title: Mutex<Option<VideoTitle>>,
    /// Whether the downloads bring the picture the video site publishes.
    pub publishes_thumbnail: AtomicBool,
    /// What making a video thumbnail of that picture gives.
    pub thumbnail_made: Mutex<Result<VideoThumbnail, ThumbnailError>>,
    /// The pictures made into video thumbnails, in order.
    pub thumbnails_made_from: Mutex<Vec<PathBuf>>,
    /// The video thumbnails stored.
    pub thumbnails: Mutex<HashMap<VideoSourceId, VideoThumbnail>>,
    /// Why saving a video thumbnail fails, if it does.
    pub thumbnail_save_error: Mutex<Option<ChoreographyStoreError>>,
    /// Why loading a video thumbnail fails, if it does.
    pub thumbnail_load_error: Mutex<Option<ChoreographyStoreError>>,
    /// The wall-clock time.
    pub now: Mutex<SystemTime>,
    /// How long the reference video lasts, in seconds.
    pub video_secs: u64,
    /// What the reference dancer does.
    pub dancer: Mutex<Dancer>,
    /// Why loading the reference pose estimator fails, if it does.
    pub reference_models_error: Mutex<Option<PoseEstimatorError>>,
    /// Why loading the live pose estimator fails, if it does.
    pub live_models_error: Mutex<Option<PoseEstimatorError>>,
    /// The camera names, or why they cannot be listed.
    pub cameras: Mutex<Result<Vec<String>, CameraError>>,
    /// How the camera behaves.
    pub camera: Mutex<CameraScript>,
    /// How many cameras are open.
    pub cameras_open: Arc<AtomicUsize>,
    /// The pose of the player the camera films.
    pub player_pose: Mutex<Pose>,
    /// The frame size the snapshot taker reads, or why it cannot read it.
    pub snapshot_frame: Mutex<Result<FrameSize, SnapshotError>>,
    /// What taking the picture of a candidate snapshot gives.
    pub snapshot_picture: Mutex<Result<SnapshotPicture, SnapshotError>>,
    /// Whether taking a picture waits until it is cancelled.
    pub snapshot_until_cancelled: AtomicBool,
    /// Set while a picture waits to be cancelled.
    pub snapshot_waiting: AtomicBool,
    /// The pictures taken: the video, the timestamp and the crop.
    pub snapshots_taken: Mutex<Vec<(PathBuf, Timestamp, SnapshotCrop)>>,
    /// The colleagues' server: none at first.
    pub colleagues: FakeColleagues,
    /// The pictures youtube.com publishes, by video.
    pub published: Mutex<HashMap<VideoSourceId, VideoThumbnail>>,
    /// Why fetching a published picture fails, if it does and the picture is not there.
    pub published_error: Mutex<Option<PublishedThumbnailError>>,
    /// The published pictures asked for, in order.
    pub published_asked: Mutex<Vec<VideoSourceId>>,
}

impl FakePorts {
    /// Fake ports whose reference video lasts `video_secs` seconds.
    pub fn lasting(video_secs: u64) -> Self {
        Self {
            video_secs,
            ..Self::new()
        }
    }

    /// Ports whose downloads succeed, with a 10 s video danced from start to end and one
    /// camera.
    pub fn new() -> Self {
        Self {
            download: Mutex::new(Download::Succeeds),
            downloading: AtomicBool::new(false),
            videos_alive: Arc::new(AtomicUsize::new(0)),
            downloads: AtomicUsize::new(0),
            cache: Mutex::new(HashMap::new()),
            caches_downloads: AtomicBool::new(true),
            cache_clean_ups: AtomicUsize::new(0),
            marked_used: Mutex::new(Vec::new()),
            store: Mutex::new(HashMap::new()),
            store_save_error: Mutex::new(None),
            store_list_error: Mutex::new(None),
            store_delete_error: Mutex::new(None),
            video_title: Mutex::new(Some(VideoTitle::new("Fake dance").unwrap())),
            publishes_thumbnail: AtomicBool::new(true),
            thumbnail_made: Mutex::new(Ok(thumbnail_of(320, 180))),
            thumbnails_made_from: Mutex::new(Vec::new()),
            thumbnails: Mutex::new(HashMap::new()),
            thumbnail_save_error: Mutex::new(None),
            thumbnail_load_error: Mutex::new(None),
            now: Mutex::new(UNIX_EPOCH + Duration::from_secs(NOW_UNIX_SECS)),
            video_secs: 10,
            dancer: Mutex::new(Dancer::Dancing),
            reference_models_error: Mutex::new(None),
            live_models_error: Mutex::new(None),
            cameras: Mutex::new(Ok(vec!["Front camera".into()])),
            camera: Mutex::new(CameraScript::default()),
            cameras_open: Arc::new(AtomicUsize::new(0)),
            player_pose: Mutex::new(person(false)),
            snapshot_frame: Mutex::new(Ok(FrameSize::new(1280, 720).unwrap())),
            snapshot_picture: Mutex::new(
                Ok(SnapshotPicture::from_jpeg(jpeg_of(180, 240)).unwrap()),
            ),
            snapshot_until_cancelled: AtomicBool::new(false),
            snapshot_waiting: AtomicBool::new(false),
            snapshots_taken: Mutex::new(Vec::new()),
            colleagues: FakeColleagues::new(),
            published: Mutex::new(HashMap::new()),
            published_error: Mutex::new(None),
            published_asked: Mutex::new(Vec::new()),
        }
    }

    /// How many local copies of videos are in use.
    pub fn videos(&self) -> usize {
        self.videos_alive.load(Ordering::SeqCst)
    }

    /// How many videos were downloaded.
    pub fn downloads(&self) -> usize {
        self.downloads.load(Ordering::SeqCst)
    }

    /// How many times the playback cache was cleaned up.
    pub fn clean_ups(&self) -> usize {
        self.cache_clean_ups.load(Ordering::SeqCst)
    }

    /// Puts the video of `url` in the playback cache, last used at `last_used`.
    pub fn cache_video(&self, url: &str, last_used: SystemTime) {
        let source = VideoSourceId::from_url(&VideoUrl::parse(url).unwrap());
        self.cache.lock().unwrap().insert(
            source,
            FakeCached {
                bytes: VIDEO_BYTES,
                last_used,
                title: self.video_title.lock().unwrap().clone(),
            },
        );
    }

    /// The local copy of the video of `source`, in use, as `folder` holds it.
    fn video(&self, source: VideoSourceId, folder: &str, title: Option<VideoTitle>) -> FakeVideo {
        self.videos_alive.fetch_add(1, Ordering::SeqCst);
        FakeVideo {
            path: PathBuf::from(format!("{folder}/video.mp4")),
            title,
            thumbnail: self
                .publishes_thumbnail
                .load(Ordering::SeqCst)
                .then(|| PathBuf::from(format!("{folder}/thumbnail.webp"))),
            source,
            alive: Arc::clone(&self.videos_alive),
        }
    }

    /// How many cameras are open.
    pub fn open_cameras(&self) -> usize {
        self.cameras_open.load(Ordering::SeqCst)
    }
}

impl EnginePorts for FakePorts {
    type Video = FakeVideo;
    type Estimator = FakeEstimator;
    type Camera = FakeCamera;

    fn fetch_video(
        &self,
        url: &VideoUrl,
        on_progress: &mut dyn FnMut(DownloadProgress),
        cancellation: &Cancellation,
    ) -> Result<FakeVideo, VideoSourceError> {
        let download = self.download.lock().unwrap().clone();
        match download {
            Download::Succeeds => {
                on_progress(DownloadProgress::new(50, Some(100)));
                on_progress(DownloadProgress::new(100, Some(100)));
            }
            Download::Fails(error) => return Err(error),
            Download::UntilCancelled => {
                self.downloading.store(true, Ordering::SeqCst);
                while !cancellation.is_cancelled() {
                    on_progress(DownloadProgress::new(1, None));
                    std::thread::sleep(Duration::from_millis(2));
                }
                self.downloading.store(false, Ordering::SeqCst);
                return Err(VideoSourceError::Cancelled);
            }
        }
        let number = self.downloads.fetch_add(1, Ordering::SeqCst);
        let source = VideoSourceId::from_url(url);
        let title = self.video_title.lock().unwrap().clone();
        if self.caches_downloads.load(Ordering::SeqCst) {
            self.cache.lock().unwrap().insert(
                source.clone(),
                FakeCached {
                    bytes: VIDEO_BYTES,
                    last_used: self.now(),
                    title: title.clone(),
                },
            );
        }
        Ok(self.video(source, &format!("C:/cache/videos/download-{number}"), title))
    }

    fn cached_video(&self, source: &VideoSourceId) -> Option<FakeVideo> {
        let now = self.now();
        let title = {
            let mut cache = self.cache.lock().unwrap();
            let cached = cache.get_mut(source)?;
            cached.last_used = now;
            cached.title.clone()
        };
        Some(self.video(source.clone(), "C:/cache/videos/video-cached", title))
    }

    fn mark_video_used(&self, video: &FakeVideo) {
        let now = self.now();
        if let Some(cached) = self.cache.lock().unwrap().get_mut(&video.source) {
            cached.last_used = now;
        }
        self.marked_used.lock().unwrap().push(video.source.clone());
    }

    fn cached_videos(&self) -> Vec<CacheEntry> {
        let mut entries: Vec<CacheEntry> = self
            .cache
            .lock()
            .unwrap()
            .iter()
            .map(|(source, cached)| {
                CacheEntry::new(
                    source.clone(),
                    cached.bytes,
                    media::cache_time(cached.last_used),
                )
            })
            .collect();
        entries.sort_by(|a, b| a.source().cmp(b.source()));
        entries
    }

    fn clean_up_video_cache(&self) {
        self.cache_clean_ups.fetch_add(1, Ordering::SeqCst);
    }

    fn empty_video_cache(&self) -> u64 {
        self.cache
            .lock()
            .unwrap()
            .drain()
            .map(|(_, cached)| cached.bytes)
            .sum()
    }

    fn forget_cached_video(&self, source: &VideoSourceId) {
        self.cache.lock().unwrap().remove(source);
    }

    fn choreography_store(&self) -> &dyn ChoreographyStore {
        self
    }

    fn colleagues(&self) -> &dyn Colleagues {
        &self.colleagues
    }

    fn make_thumbnail(
        &self,
        published: &Path,
        _cancellation: &Cancellation,
    ) -> Result<VideoThumbnail, ThumbnailError> {
        self.thumbnails_made_from
            .lock()
            .unwrap()
            .push(published.to_owned());
        self.thumbnail_made.lock().unwrap().clone()
    }

    fn published_thumbnail(
        &self,
        source: &VideoSourceId,
    ) -> Result<VideoThumbnail, PublishedThumbnailError> {
        self.published_asked.lock().unwrap().push(source.clone());
        if let Some(thumbnail) = self.published.lock().unwrap().get(source) {
            return Ok(thumbnail.clone());
        }
        Err(self
            .published_error
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(PublishedThumbnailError::Missing(404)))
    }

    fn now(&self) -> SystemTime {
        *self.now.lock().unwrap()
    }

    fn frame_decoder(&self) -> Box<dyn FrameDecoder<Video = Path> + '_> {
        Box::new(FakeDecoder {
            duration: Duration::from_secs(self.video_secs),
        })
    }

    fn snapshot_taker(&self) -> Box<dyn SnapshotTaker<Video = Path> + '_> {
        Box::new(FakeSnapshotTaker { ports: self })
    }

    fn reference_pose_estimator(&self) -> Result<FakeEstimator, PoseEstimatorError> {
        if let Some(error) = self.reference_models_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(FakeEstimator::Reference {
            dancer: *self.dancer.lock().unwrap(),
            frames: 0,
        })
    }

    fn live_pose_estimator(&self) -> Result<FakeEstimator, PoseEstimatorError> {
        if let Some(error) = self.live_models_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(FakeEstimator::Live(
            self.player_pose.lock().unwrap().clone(),
        ))
    }

    fn camera_names(&self) -> Result<Vec<String>, CameraError> {
        self.cameras.lock().unwrap().clone()
    }

    fn open_camera(&self, index: u32) -> Result<(FakeCamera, CaptureFormat), CameraError> {
        let script = self.camera.lock().unwrap().clone();
        if let Some(error) = script.open_error.clone() {
            return Err(error);
        }
        let count = self.camera_names()?.len();
        if usize::try_from(index).map_or(true, |index| index >= count) {
            return Err(CameraError::NotFound);
        }
        self.cameras_open.fetch_add(1, Ordering::SeqCst);
        let (width, height, frame_rate) = CAMERA_FORMAT;
        let camera = FakeCamera {
            script,
            frames: 0,
            open: Arc::clone(&self.cameras_open),
        };
        Ok((
            camera,
            CaptureFormat::new(width, height, frame_rate).unwrap(),
        ))
    }
}

impl ChoreographyStore for FakePorts {
    fn load(&self, source: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError> {
        Ok(self.store.lock().unwrap().get(source).cloned())
    }

    fn save(&self, source: &VideoSourceId, cast: &Cast) -> Result<(), ChoreographyStoreError> {
        if let Some(error) = self.store_save_error.lock().unwrap().clone() {
            return Err(error);
        }
        self.store
            .lock()
            .unwrap()
            .insert(source.clone(), cast.clone());
        Ok(())
    }

    fn list(&self) -> Result<StoredCasts, ChoreographyStoreError> {
        if let Some(error) = self.store_list_error.lock().unwrap().clone() {
            return Err(error);
        }
        let casts = self
            .store
            .lock()
            .unwrap()
            .iter()
            .map(|(source, cast)| (source.clone(), cast.clone()))
            .collect();
        Ok(StoredCasts::new(casts, Vec::new()))
    }

    fn delete(&self, source: &VideoSourceId) -> Result<(), ChoreographyStoreError> {
        if let Some(error) = self.store_delete_error.lock().unwrap().clone() {
            return Err(error);
        }
        self.store.lock().unwrap().remove(source);
        self.thumbnails.lock().unwrap().remove(source);
        Ok(())
    }

    fn save_thumbnail(
        &self,
        source: &VideoSourceId,
        thumbnail: &VideoThumbnail,
    ) -> Result<(), ChoreographyStoreError> {
        if let Some(error) = self.thumbnail_save_error.lock().unwrap().clone() {
            return Err(error);
        }
        self.thumbnails
            .lock()
            .unwrap()
            .insert(source.clone(), thumbnail.clone());
        Ok(())
    }

    fn load_thumbnail(
        &self,
        source: &VideoSourceId,
    ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError> {
        if let Some(error) = self.thumbnail_load_error.lock().unwrap().clone() {
            return Err(error);
        }
        Ok(self.thumbnails.lock().unwrap().get(source).cloned())
    }
}

/// Decodes a video of `duration` into blank 1×1 frames at the sampling rate.
struct FakeDecoder {
    duration: Duration,
}

impl FrameDecoder for FakeDecoder {
    type Video = Path;

    fn probe(&self, _video: &Path) -> Result<VideoInfo, FrameDecoderError> {
        Ok(VideoInfo::new(self.duration, FrameRate::new(30.0).unwrap()))
    }

    fn decode(
        &self,
        _video: &Path,
        sampling: FrameRate,
        on_frame: &mut dyn FnMut(DecodedFrame) -> ControlFlow<()>,
        cancellation: &Cancellation,
    ) -> Result<(), FrameDecoderError> {
        let mut index = 0_u32;
        loop {
            let seconds = f64::from(index) / sampling.frames_per_second();
            if seconds >= self.duration.as_secs_f64() {
                return Ok(());
            }
            if cancellation.is_cancelled() {
                return Err(FrameDecoderError::Cancelled);
            }
            let frame = Frame::new(1, 1, vec![0; 3]).unwrap();
            let decoded = DecodedFrame::new(Timestamp::from_secs_f64(seconds).unwrap(), frame);
            if on_frame(decoded).is_break() {
                return Ok(());
            }
            index += 1;
        }
    }
}

/// Takes the candidate snapshots the fake ports script.
struct FakeSnapshotTaker<'p> {
    ports: &'p FakePorts,
}

impl SnapshotTaker for FakeSnapshotTaker<'_> {
    type Video = Path;

    fn frame_size(
        &self,
        _video: &Path,
        _cancellation: &Cancellation,
    ) -> Result<FrameSize, SnapshotError> {
        self.ports.snapshot_frame.lock().unwrap().clone()
    }

    fn take(
        &self,
        video: &Path,
        at: Timestamp,
        crop: SnapshotCrop,
        cancellation: &Cancellation,
    ) -> Result<SnapshotPicture, SnapshotError> {
        if self.ports.snapshot_until_cancelled.load(Ordering::SeqCst) {
            self.ports.snapshot_waiting.store(true, Ordering::SeqCst);
            while !cancellation.is_cancelled() {
                std::thread::sleep(Duration::from_millis(2));
            }
            self.ports.snapshot_waiting.store(false, Ordering::SeqCst);
            return Err(SnapshotError::Cancelled);
        }
        self.ports
            .snapshots_taken
            .lock()
            .unwrap()
            .push((video.to_owned(), at, crop));
        self.ports.snapshot_picture.lock().unwrap().clone()
    }
}

/// A large poster of a person on the left: the same pose in every frame.
pub fn poster() -> Pose {
    Pose::from_fn(|landmark| {
        #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
        let y = landmark.index() as f32 * 0.058;
        let side = if landmark.index() % 2 == 0 {
            0.15
        } else {
            -0.15
        };
        Keypoint::from_raw(0.25 + side, y, 0.9).unwrap()
    })
}

/// A person standing at the centre, with their wrists `raised` or not.
pub fn person(raised: bool) -> Pose {
    Pose::from_fn(|landmark| {
        #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
        let y = 0.1 + landmark.index() as f32 * 0.05;
        let side = if landmark.index() % 2 == 0 { 0.1 } else { -0.1 };
        let y = match landmark {
            Landmark::LeftWrist | Landmark::RightWrist if raised => 0.0,
            _ => y,
        };
        Keypoint::from_raw(0.6 + side, y, 0.9).unwrap()
    })
}

/// The last frame before the camera cut of [`Dancer::CutAway`]: half of the fake video.
pub const CUT_AWAY_FRAME: u64 = 50;

/// The last frame before the second dancer of [`Dancer::WithLateEntry`] enters: half of the
/// fake video.
pub const LATE_ENTRY_FRAME: u64 = 50;

/// `pose` moved `dx` to the right.
pub fn shifted(pose: &Pose, dx: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let keypoint = pose.keypoint(landmark);
        Keypoint::from_raw(
            keypoint.position().x() + dx,
            keypoint.position().y(),
            keypoint.confidence().value(),
        )
        .unwrap()
    })
}

/// A person standing `shift` right of the centre with their left arm raised high and out to
/// their side, and the right arm down.
pub fn left_arm_up(shift: f32) -> Pose {
    let standing = person(false);
    Pose::from_fn(|landmark| {
        let keypoint = standing.keypoint(landmark);
        let (x, y) = match landmark {
            Landmark::LeftElbow => (0.4, 0.25),
            Landmark::LeftWrist => (0.35, 0.05),
            _ => (keypoint.position().x(), keypoint.position().y()),
        };
        Keypoint::from_raw(x + shift, y, 0.9).unwrap()
    })
}

/// The fake pose estimator.
pub enum FakeEstimator {
    /// Finds the reference dancer in each frame of the reference video.
    Reference {
        /// What the dancer does.
        dancer: Dancer,
        /// The frames estimated so far.
        frames: u64,
    },
    /// Finds one person in front of the camera, always in this pose.
    Live(Pose),
}

impl PoseEstimator for FakeEstimator {
    fn estimate(&mut self, _frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
        match self {
            Self::Reference { dancer, frames } => {
                *frames += 1;
                Ok(match dancer {
                    Dancer::Dancing => vec![person(*frames % 2 == 0)],
                    Dancer::Still => vec![person(false)],
                    Dancer::Absent => Vec::new(),
                    Dancer::WithPoster => vec![poster(), person(*frames % 2 == 0)],
                    Dancer::LeftArmUp => {
                        vec![left_arm_up(if *frames % 2 == 0 { 0.05 } else { -0.05 })]
                    }
                    Dancer::CutAway => {
                        let pose = person(*frames % 2 == 0);
                        if *frames <= CUT_AWAY_FRAME {
                            vec![pose]
                        } else {
                            vec![shifted(&pose, 1.0)]
                        }
                    }
                    Dancer::WithLateEntry => {
                        let pose = person(*frames % 2 == 0);
                        if *frames <= LATE_ENTRY_FRAME {
                            vec![pose]
                        } else {
                            let late = shifted(&pose, -0.4);
                            vec![pose, late]
                        }
                    }
                })
            }
            Self::Live(pose) => Ok(vec![pose.clone()]),
        }
    }
}

/// A camera that delivers blank frames as scripted, and counts itself open until dropped.
pub struct FakeCamera {
    script: CameraScript,
    frames: u64,
    open: Arc<AtomicUsize>,
}

impl Camera for FakeCamera {
    fn next_frame(&mut self) -> Result<Frame, CameraError> {
        if self
            .script
            .disconnect_after
            .is_some_and(|frames| self.frames >= frames)
        {
            return Err(CameraError::Disconnected);
        }
        if let Some((frames, pause)) = self.script.stall
            && self.frames == frames
        {
            std::thread::sleep(pause);
        }
        std::thread::sleep(self.script.frame_interval);
        self.frames += 1;
        Ok(Frame::new(2, 2, vec![0; 12]).unwrap())
    }
}

impl Drop for FakeCamera {
    fn drop(&mut self) {
        self.open.fetch_sub(1, Ordering::SeqCst);
    }
}
