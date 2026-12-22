//! Choreography bounded context.
//!
//! Turns a reference video into a choreography: reference videos, reference
//! dancers, choreographies, dance segments and moves. See `docs/domain.md`.
//!
//! This crate is pure. Downloading and decoding videos and estimating poses are
//! reached through ports implemented in `crates/adapters`.

mod cancellation;
mod video_source;
mod video_url;

pub use cancellation::Cancellation;
pub use video_source::{DownloadProgress, VideoSource, VideoSourceError};
pub use video_url::{VideoUrl, VideoUrlError};
