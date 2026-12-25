//! Scoring bounded context.
//!
//! Pose similarity, lag tolerance, move judgements, scores and streaks.
//! See `docs/domain.md`.
//!
//! This crate is pure: it knows nothing about cameras, videos or the clock.

mod judgement;
mod lag_tolerance;
mod mismatch_angle;
mod move_judge;
mod pose_comparison;
mod pose_similarity;
mod scorecard;
mod similarity_weights;
#[cfg(test)]
mod test_support;

pub use choreography::ReferenceMirroring;
pub use judgement::{InvalidJudgementThresholds, Judgement, JudgementThresholds};
pub use lag_tolerance::{LagTolerance, LagToleranceError};
pub use mismatch_angle::{InvalidMismatchAngle, MismatchAngle};
pub use move_judge::{MoveAssessment, MoveJudge, MoveOutcome, PlayerPose};
pub use pose_comparison::PoseComparison;
pub use pose_similarity::{InvalidPoseSimilarity, PoseSimilarity};
pub use scorecard::{MoveAlreadyJudged, Score, Scorecard, Streak};
pub use similarity_weights::{InvalidSimilarityWeights, SimilarityWeights};
