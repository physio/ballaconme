//! Infrastructure adapters for storage.
//!
//! Implements the choreography store port of the `choreography` crate with one versioned
//! JSON file per video source id. Files hold pose data only, never frames or sound.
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
