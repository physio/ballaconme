//! Shared kernel of Ballaconme.
//!
//! Holds the body vocabulary used by every bounded context: keypoints, poses,
//! joint angles and mirroring. See `docs/domain.md`.
//!
//! This crate is pure: no I/O, no clock, no external runtimes.

mod angle;
mod confidence;
mod error;
mod joint_angles;
mod keypoint;
mod landmark;
mod pose;
mod position;
#[cfg(test)]
mod test_support;

pub use angle::Angle;
pub use confidence::Confidence;
pub use error::BodyError;
pub use joint_angles::{Joint, JointAngles, Limb};
pub use keypoint::Keypoint;
pub use landmark::Landmark;
pub use pose::Pose;
pub use position::Position;
