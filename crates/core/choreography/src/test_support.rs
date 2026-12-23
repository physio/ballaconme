//! Shared fixtures for the unit tests of this crate.

use core::time::Duration;

use body::{Confidence, Keypoint, Landmark, Pose, Position};

use crate::{FrameRate, VideoInfo};

/// A frame rate, for values known to be valid.
pub fn rate(frames_per_second: f64) -> FrameRate {
    FrameRate::new(frames_per_second).unwrap()
}

/// A video of whole seconds at 25 fps.
pub fn video_of_secs(seconds: u64) -> VideoInfo {
    VideoInfo::new(Duration::from_secs(seconds), rate(25.0))
}

/// The confidence threshold used by the fixtures.
pub fn threshold() -> Confidence {
    Confidence::new(0.5).unwrap()
}

/// Where each landmark of a standing person sits, as a share of the person's height, from the
/// top of the head and from the body's vertical centre line.
fn standing_offset(landmark: Landmark) -> (f32, f32) {
    match landmark {
        Landmark::Nose => (0.0, 0.05),
        Landmark::LeftEye => (0.02, 0.03),
        Landmark::RightEye => (-0.02, 0.03),
        Landmark::LeftEar => (0.04, 0.04),
        Landmark::RightEar => (-0.04, 0.04),
        Landmark::LeftShoulder => (0.12, 0.2),
        Landmark::RightShoulder => (-0.12, 0.2),
        Landmark::LeftElbow => (0.15, 0.35),
        Landmark::RightElbow => (-0.15, 0.35),
        Landmark::LeftWrist => (0.16, 0.5),
        Landmark::RightWrist => (-0.16, 0.5),
        Landmark::LeftHip => (0.08, 0.5),
        Landmark::RightHip => (-0.08, 0.5),
        Landmark::LeftKnee => (0.08, 0.75),
        Landmark::RightKnee => (-0.08, 0.75),
        Landmark::LeftAnkle => (0.08, 1.0),
        Landmark::RightAnkle => (-0.08, 1.0),
    }
}

/// A standing person centred at `x`, `height` tall from y = 0, with every keypoint reliable.
pub fn pose_at(x: f32, height: f32) -> Pose {
    pose_with_confidence(x, height, 0.9)
}

/// A standing person centred at `x`, `height` tall, with every keypoint at `confidence`.
pub fn pose_with_confidence(x: f32, height: f32, confidence: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let (dx, dy) = standing_offset(landmark);
        Keypoint::new(
            Position::new(x + dx * height, dy * height).unwrap(),
            Confidence::new(confidence).unwrap(),
        )
    })
}
