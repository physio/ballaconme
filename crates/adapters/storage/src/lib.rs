//! Infrastructure adapters for storage.
//!
//! Implements the choreography store port of the `choreography` crate with one versioned
//! JSON file per video source id, and the video thumbnail of each next to it. Files hold pose
//! data and the picture the video site publishes for the video, never frames or sound.
//!
//! This crate is separate from `media`, which wraps external tools and devices (yt-dlp,
//! ffmpeg, the camera, ONNX Runtime): storage needs only the file system and serde, and
//! keeps serde out of the core crates.

mod format;
mod json_store;
#[cfg(test)]
mod test_support;

pub use format::FORMAT_VERSION;
pub use json_store::JsonChoreographyStore;
