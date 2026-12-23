//! Choreography bounded context.
//!
//! Turns a reference video into a choreography: reference videos, person tracking, the cast
//! with its reference dancer and reference mirroring, choreographies, dance segments and moves.
//! See `docs/domain.md`.
//!
//! This crate is pure. Downloading and decoding videos, estimating poses and
//! storing choreographies are reached through ports implemented in
//! `crates/adapters`.

mod cancellation;
mod candidates;
mod cast;
mod choreography;
mod choreography_store;
mod dance_detection;
mod dance_move;
mod dance_segment;
mod extraction;
mod frame_decoder;
mod reference_mirroring;
#[cfg(test)]
mod test_support;
mod timeline;
mod tracking;
mod video_source;
mod video_source_id;
mod video_url;

pub use cancellation::Cancellation;
pub use candidates::{CandidateAssessment, CandidateRanking};
pub use cast::{Cast, CastError, PersonTrack, TrackId};
pub use choreography::{Choreography, ChoreographyError, PoseSample};
pub use choreography_store::{
    ChoreographyStore, ChoreographyStoreError, ObtainedCast, obtain_cast,
};
pub use dance_detection::{DanceDetectionError, DanceSegmentDetector, MotionEnergy};
pub use dance_move::{Move, MoveLength, MoveLengthError};
pub use dance_segment::{
    DanceSegment, DanceSegmentError, DanceSegments, DanceTrim, DanceTrimError,
};
pub use extraction::{
    ChoreographyExtractor, DEFAULT_SAMPLING_FPS, ExtractionError, ExtractionProgress,
};
pub use frame_decoder::{DecodedFrame, FrameDecoder, FrameDecoderError, VideoInfo};
pub use reference_mirroring::ReferenceMirroring;
pub use timeline::{FrameRate, TimelineError, Timestamp};
pub use tracking::PersonTracker;
pub use video_source::{DownloadProgress, VideoSource, VideoSourceError};
pub use video_source_id::VideoSourceId;
pub use video_url::{VideoUrl, VideoUrlError};
