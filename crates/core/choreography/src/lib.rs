//! Choreography bounded context.
//!
//! Turns a reference video into a choreography: reference videos, reference
//! dancers, choreographies, dance segments and moves. See `docs/domain.md`.
//!
//! This crate is pure. Downloading and decoding videos and estimating poses are
//! reached through ports implemented in `crates/adapters`.

mod cancellation;
mod frame_decoder;
mod timeline;
mod video_source;
mod video_url;

pub use cancellation::Cancellation;
pub use frame_decoder::{DecodedFrame, FrameDecoder, FrameDecoderError, VideoInfo};
pub use timeline::{FrameRate, TimelineError, Timestamp};
pub use video_source::{DownloadProgress, VideoSource, VideoSourceError};
pub use video_url::{VideoUrl, VideoUrlError};
