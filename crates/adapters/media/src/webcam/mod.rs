//! The webcam adapter of the camera port.

mod format;
#[cfg(windows)]
mod media_foundation;

pub use format::{CaptureFormat, InvalidCaptureFormat, camera_name};
#[cfg(windows)]
pub use media_foundation::Webcam;
