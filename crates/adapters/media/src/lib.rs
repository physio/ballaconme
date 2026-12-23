//! Infrastructure adapters.
//!
//! Implements the ports of the core crates: video download (yt-dlp), frame
//! decoding (ffmpeg), camera capture and pose estimation (ONNX Runtime).
//!
//! Webcam frames handled here must never be written to disk or sent over the
//! network.

mod cache;
mod ffmpeg;
mod ppm;
mod process;
mod yt_dlp;

pub use cache::{CachedVideo, DownloadFolder, VideoCache};
pub use ffmpeg::FfmpegFrameDecoder;
pub use process::{
    CommandSpec, ProcessExit, ProcessOutput, ProcessRunner, RunError, SystemProcessRunner,
};
pub use yt_dlp::{MAX_HEIGHT, YtDlpVideoSource};
