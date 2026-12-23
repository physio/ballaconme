//! Scoring bounded context.
//!
//! Pose similarity, lag tolerance, move judgements, scores and streaks.
//! See `docs/domain.md`.
//!
//! This crate is pure: it knows nothing about cameras, videos or the clock.

mod mismatch_angle;
mod pose_comparison;
mod pose_similarity;
mod similarity_weights;
#[cfg(test)]
mod test_support;

pub use mismatch_angle::{InvalidMismatchAngle, MismatchAngle};
pub use pose_comparison::{PoseComparison, ReferenceMirroring};
pub use pose_similarity::{InvalidPoseSimilarity, PoseSimilarity};
pub use similarity_weights::{InvalidSimilarityWeights, SimilarityWeights};
