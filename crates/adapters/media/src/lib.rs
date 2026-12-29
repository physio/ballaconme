//! Infrastructure adapters.
//!
//! Implements the ports of the core crates: video download (yt-dlp, and its updates) and the
//! playback cache, frame decoding, video thumbnails and candidate snapshots (ffmpeg), the frame histograms and
//! clothing samples of reference video frames, camera capture and pose estimation (ONNX
//! Runtime).
//!
//! Webcam frames handled here must never be written to disk or sent over the
//! network.

mod appearance;
mod cache;
mod cache_entry;
mod ffmpeg;
mod live;
mod model_store;
mod pose;
mod ppm;
mod process;
mod published_thumbnail;
mod snapshot;
mod thumbnail;
mod webcam;
mod yt_dlp;
mod yt_dlp_update;

pub use appearance::FrameAppearance;
pub use cache::{
    CachedVideo, DownloadFolder, DownloadedVideo, Freed, PlaybackCache, RECORD_FILE, cache_time,
};
pub use ffmpeg::FfmpegFrameDecoder;
pub use live::{
    InvalidStallTimeout, LiveError, LiveEvent, LivePosePipeline, LiveSettings, LiveStats,
    SharedPlaybackClock, SystemMonotonicClock,
};
pub use model_store::{
    HttpClient, ModelArchive, ModelStore, ModelStoreError, UreqHttpClient, hex_sha256,
};
pub use pose::{
    DetectionThreshold, InvalidDetectionThreshold, OnnxPoseEstimator, POSE_MODEL, PersonDetector,
    PoseEstimatorConfig, confidence_threshold,
};
pub use process::{
    CommandSpec, ProcessExit, ProcessOutput, ProcessRunner, RunError, SystemProcessRunner,
};
pub use published_thumbnail::{
    PublishedThumbnailError, PublishedThumbnails, YOUTUBE_THUMBNAIL_BASE,
};
pub use snapshot::FfmpegSnapshotTaker;
pub use thumbnail::{FfmpegThumbnailMaker, THUMBNAIL_BOX, ThumbnailError};
#[cfg(windows)]
pub use webcam::Webcam;
pub use webcam::{CaptureFormat, InvalidCaptureFormat, camera_name};
pub use yt_dlp::{MAX_HEIGHT, YtDlpVideoSource};
pub use yt_dlp_update::{
    InvalidYtDlpVersion, UpdatedYtDlp, YtDlpUpdate, YtDlpUpdateError, YtDlpUpdater, YtDlpVersion,
    may_be_fixed_by_an_update,
};
