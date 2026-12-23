//! Shared fixtures for the unit tests of this crate.

use body::{Confidence, Keypoint, Landmark, Pose, Position};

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
