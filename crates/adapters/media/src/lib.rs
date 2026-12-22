//! Infrastructure adapters.
//!
//! Implements the ports of the core crates: video download (yt-dlp), frame
//! decoding (ffmpeg), camera capture and pose estimation (ONNX Runtime).
//!
//! Webcam frames handled here must never be written to disk or sent over the
//! network.
