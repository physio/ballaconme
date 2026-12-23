//! Shared kernel of Ballaconme.
//!
//! Holds the body vocabulary used by every bounded context: keypoints, poses,
//! joint angles and mirroring, plus frames and the pose estimator port shared by
//! reference videos and the live camera. See `docs/domain.md`.
//!
//! This crate is pure: no I/O, no clock, no external runtimes.

mod angle;
mod body_box;
mod confidence;
mod error;
mod frame;
mod joint_angles;
mod keypoint;
mod landmark;
mod pose;
mod pose_estimator;
mod position;
#[cfg(test)]
mod test_support;

pub use angle::Angle;
pub use body_box::{BodyBox, MostProminentPerson};
pub use confidence::Confidence;
pub use error::BodyError;
pub use frame::{Frame, FrameError};
pub use joint_angles::{Joint, JointAngles, Limb};
pub use keypoint::Keypoint;
pub use landmark::Landmark;
pub use pose::Pose;
pub use pose_estimator::{PoseEstimator, PoseEstimatorError};
pub use position::Position;
