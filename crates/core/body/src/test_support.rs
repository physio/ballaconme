//! Shared fixtures for the unit tests of this crate.

use crate::{Angle, Confidence, Keypoint, Landmark, Pose};

/// Tolerance for comparing angles, in degrees.
const TOLERANCE_DEGREES: f32 = 1e-3;

/// The confidence threshold used by the fixtures.
pub fn threshold() -> Confidence {
    Confidence::new(0.5).unwrap()
}

/// Asserts that an angle equals `expected` degrees, treating −180° and 180° as the same angle.
#[track_caller]
pub fn assert_degrees(actual: Angle, expected: f32) {
    let gap = (actual.degrees() - expected).rem_euclid(360.0);
    assert!(
        gap < TOLERANCE_DEGREES || 360.0 - gap < TOLERANCE_DEGREES,
        "expected {expected}°, got {}°",
        actual.degrees()
    );
}

/// Asserts that an optional angle is known and equals `expected` degrees.
#[track_caller]
pub fn assert_known_degrees(actual: Option<Angle>, expected: f32) {
    assert_degrees(actual.expect("the angle should be known"), expected);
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
    t_pose_with(|_| None)
}

/// A T-pose where `change` may replace the position and confidence of some landmarks.
pub fn t_pose_with(mut change: impl FnMut(Landmark) -> Option<(f32, f32, f32)>) -> Pose {
    Pose::from_fn(|landmark| {
        let (x, y, confidence) = change(landmark).unwrap_or_else(|| {
            let (x, y) = t_pose_position(landmark);
            (x, y, 0.9)
        });
        Keypoint::from_raw(x, y, confidence).unwrap()
    })
}
