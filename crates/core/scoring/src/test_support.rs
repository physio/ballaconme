//! Shared fixtures for the unit tests of this crate.

use core::time::Duration;

use body::{Confidence, Keypoint, Landmark, Pose, Position};
use choreography::{
    Choreography, DanceSegment, FrameRate, Move, MoveLength, PoseSample, Timestamp, VideoInfo,
};

use crate::PoseSimilarity;

/// The confidence threshold used by the fixtures.
pub fn threshold() -> Confidence {
    Confidence::new(0.5).unwrap()
}

/// The position of each landmark in a T-pose, facing the camera, in normalized image coordinates.
///
/// Shoulders at y = 0.3 above the hips at y = 0.6, arms stretched out horizontally,
/// legs straight down. The person's left side is on the right of the image.
pub fn t_pose_position(landmark: Landmark) -> (f32, f32) {
    match landmark {
        Landmark::Nose => (0.50, 0.20),
        Landmark::LeftEye => (0.51, 0.19),
        Landmark::RightEye => (0.49, 0.19),
        Landmark::LeftEar => (0.52, 0.20),
        Landmark::RightEar => (0.48, 0.20),
        Landmark::LeftShoulder => (0.60, 0.30),
        Landmark::RightShoulder => (0.40, 0.30),
        Landmark::LeftElbow => (0.75, 0.30),
        Landmark::RightElbow => (0.25, 0.30),
        Landmark::LeftWrist => (0.90, 0.30),
        Landmark::RightWrist => (0.10, 0.30),
        Landmark::LeftHip => (0.60, 0.60),
        Landmark::RightHip => (0.40, 0.60),
        Landmark::LeftKnee => (0.60, 0.80),
        Landmark::RightKnee => (0.40, 0.80),
        Landmark::LeftAnkle => (0.60, 1.00),
        Landmark::RightAnkle => (0.40, 1.00),
    }
}

/// A T-pose with every keypoint at confidence 0.9.
pub fn t_pose() -> Pose {
    t_pose_moving(&[])
}

/// A T-pose where some landmarks move to new positions, every keypoint at confidence 0.9.
pub fn t_pose_moving(moves: &[(Landmark, f32, f32)]) -> Pose {
    Pose::from_fn(|landmark| {
        let (x, y) = moves
            .iter()
            .find(|(moved, _, _)| *moved == landmark)
            .map_or_else(|| t_pose_position(landmark), |&(_, x, y)| (x, y));
        Keypoint::from_raw(x, y, 0.9).unwrap()
    })
}

/// The same pose where some landmarks change confidence, in place.
pub fn with_confidence(pose: &Pose, changes: &[(Landmark, f32)]) -> Pose {
    Pose::from_fn(|landmark| {
        let keypoint = pose.keypoint(landmark);
        changes
            .iter()
            .find(|(changed, _)| *changed == landmark)
            .map_or(keypoint, |&(_, confidence)| {
                Keypoint::new(keypoint.position(), Confidence::new(confidence).unwrap())
            })
    })
}

/// The same pose with every keypoint at the same confidence.
pub fn with_uniform_confidence(pose: &Pose, confidence: f32) -> Pose {
    Pose::from_fn(|landmark| {
        Keypoint::new(
            pose.keypoint(landmark).position(),
            Confidence::new(confidence).unwrap(),
        )
    })
}

/// The same pose, scaled and moved in the frame.
pub fn scaled_and_moved(pose: &Pose, scale: f32, dx: f32, dy: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let keypoint = pose.keypoint(landmark);
        let position = keypoint.position();
        Keypoint::new(
            Position::new(scale * position.x() + dx, scale * position.y() + dy).unwrap(),
            keypoint.confidence(),
        )
    })
}

/// A pose in which no keypoint was detected.
pub fn undetected_pose() -> Pose {
    Pose::from_fn(|_| Keypoint::new(Position::ORIGIN, Confidence::ZERO))
}

/// A T-pose with both arms raised straight up.
pub fn arms_up() -> Pose {
    t_pose_moving(&[
        (Landmark::LeftElbow, 0.60, 0.15),
        (Landmark::LeftWrist, 0.60, 0.00),
        (Landmark::RightElbow, 0.40, 0.15),
        (Landmark::RightWrist, 0.40, 0.00),
    ])
}

/// A T-pose with only the left arm raised straight up.
pub fn left_arm_up() -> Pose {
    t_pose_moving(&[
        (Landmark::LeftElbow, 0.60, 0.15),
        (Landmark::LeftWrist, 0.60, 0.00),
    ])
}

/// A T-pose with only the right arm raised straight up.
pub fn right_arm_up() -> Pose {
    t_pose_moving(&[
        (Landmark::RightElbow, 0.40, 0.15),
        (Landmark::RightWrist, 0.40, 0.00),
    ])
}

/// A pose at least 90° away from [`arms_up`] at every angle: upper arms hanging down with the
/// forearms folded across the belly, thighs out to the sides with the shins folded back in.
pub fn opposite_of_arms_up() -> Pose {
    t_pose_moving(&[
        (Landmark::LeftElbow, 0.60, 0.45),
        (Landmark::LeftWrist, 0.45, 0.45),
        (Landmark::RightElbow, 0.40, 0.45),
        (Landmark::RightWrist, 0.55, 0.45),
        (Landmark::LeftKnee, 0.80, 0.60),
        (Landmark::LeftAnkle, 0.65, 0.60),
        (Landmark::RightKnee, 0.20, 0.60),
        (Landmark::RightAnkle, 0.35, 0.60),
    ])
}

/// The timestamp `millis` milliseconds into the video.
pub fn at(millis: u64) -> Timestamp {
    Timestamp::from_millis(millis)
}

/// A pose recognisable by its `tag`: every keypoint sits at x = `tag`.
pub fn tagged_pose(tag: f32) -> Pose {
    Pose::from_fn(|_| {
        Keypoint::new(
            Position::new(tag, 0.5).unwrap(),
            Confidence::new(0.9).unwrap(),
        )
    })
}

/// The tag of a pose made by [`tagged_pose`].
fn tag_of(pose: &Pose) -> f32 {
    pose.keypoint(Landmark::Nose).position().x()
}

/// A fake pose similarity: 1 for poses with the same tag, falling linearly with the distance
/// between the tags, and 0 from a distance of 1.
#[expect(
    clippy::unnecessary_wraps,
    reason = "it stands in for a similarity measure, which may find no comparable joints"
)]
pub fn similarity_by_tag(reference: &Pose, player: &Pose) -> Option<PoseSimilarity> {
    let distance = (tag_of(reference) - tag_of(player)).abs();
    Some(PoseSimilarity::new((1.0 - distance).max(0.0)).unwrap())
}

/// A ten-second video at 25 fps.
fn ten_second_video() -> VideoInfo {
    VideoInfo::new(Duration::from_secs(10), FrameRate::new(25.0).unwrap())
}

/// A choreography of a ten-second video sampled at 10 fps, one sample every 100 ms, whose
/// sample at `millis` is the pose tagged `tag_at(millis)`, or a gap when it gives `None`.
pub fn choreography(tag_at: impl Fn(u64) -> Option<f32>) -> Choreography {
    choreography_of_poses(|millis| tag_at(millis).map(tagged_pose))
}

/// A choreography of a ten-second video sampled at 10 fps, one sample every 100 ms, whose
/// sample at `millis` is `pose_at(millis)`, or a gap when it gives `None`.
pub fn choreography_of_poses(pose_at: impl Fn(u64) -> Option<Pose>) -> Choreography {
    let samples = (0..100)
        .map(|index| {
            let millis = index * 100;
            PoseSample::new(at(millis), pose_at(millis))
        })
        .collect();
    Choreography::new(ten_second_video(), FrameRate::new(10.0).unwrap(), samples).unwrap()
}

/// A tag that changes with every 100 ms sample and repeats every half second, so that two
/// samples less than half a second apart never have similar poses.
#[expect(
    clippy::cast_precision_loss,
    reason = "the result is one of five small integers divided by four"
)]
pub fn dancing_tag(millis: u64) -> f32 {
    ((millis / 100) % 5) as f32 / 4.0
}

/// The moves of the dance segment from `start_ms` to `end_ms`, split into `length_ms` moves.
pub fn moves(start_ms: u64, end_ms: u64, length_ms: u64) -> Vec<Move> {
    DanceSegment::new(at(start_ms), at(end_ms))
        .unwrap()
        .moves(MoveLength::new(Duration::from_millis(length_ms)).unwrap())
}

/// The single move of the one-second dance segment that starts at `start_ms`.
pub fn one_second_move(start_ms: u64) -> Move {
    moves(start_ms, start_ms + 1_000, 1_000)[0]
}
