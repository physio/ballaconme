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

/// A merged pose of the two dancers standing at `left` and `right`, both 0.8 tall: most
/// keypoints on the dancer at `left`, the right wrist and ankle on the far side of the one at
/// `right`, every keypoint at `confidence`, and the eyes and ears not found.
pub fn merged_pose(left: f32, right: f32, confidence: f32) -> Pose {
    let on_left = pose_with_confidence(left, 0.8, confidence);
    let on_right = pose_with_confidence(right, 0.8, confidence);
    Pose::from_fn(|landmark| match landmark {
        Landmark::RightWrist | Landmark::RightAnkle => on_right.keypoint(landmark.mirrored()),
        Landmark::LeftEye | Landmark::RightEye | Landmark::LeftEar | Landmark::RightEar => {
            Keypoint::new(on_left.keypoint(landmark).position(), Confidence::ZERO)
        }
        _ => on_left.keypoint(landmark),
    })
}

/// `pose` with only the landmarks `keep` reliable.
pub fn only(pose: &Pose, keep: &[Landmark]) -> Pose {
    Pose::from_fn(|landmark| {
        let keypoint = pose.keypoint(landmark);
        if keep.contains(&landmark) {
            keypoint
        } else {
            Keypoint::new(keypoint.position(), Confidence::ZERO)
        }
    })
}

/// The landmarks of a weak copy of a person: the upper body and the knees, without the wrists
/// and ankles.
pub const WEAK_COPY_LANDMARKS: [Landmark; 13] = [
    Landmark::Nose,
    Landmark::LeftEye,
    Landmark::RightEye,
    Landmark::LeftEar,
    Landmark::RightEar,
    Landmark::LeftShoulder,
    Landmark::RightShoulder,
    Landmark::LeftElbow,
    Landmark::RightElbow,
    Landmark::LeftHip,
    Landmark::RightHip,
    Landmark::LeftKnee,
    Landmark::RightKnee,
];

/// `pose` moved down by `dy`.
pub fn lowered(pose: &Pose, dy: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let keypoint = pose.keypoint(landmark);
        let position = keypoint.position();
        Keypoint::new(
            Position::new(position.x(), position.y() + dy).unwrap(),
            keypoint.confidence(),
        )
    })
}

/// A weak copy of the dancer standing at `x`, 0.8 tall, as the pose estimator reports beside
/// them: 13 landmarks, 0.1 lower, about 0.14 body sizes away and inside the dancer's body box.
pub fn weak_copy(x: f32) -> Pose {
    only(&lowered(&pose_at(x, 0.8), 0.1), &WEAK_COPY_LANDMARKS)
}
