//! The keypoints of one person at one instant.

use crate::{Confidence, Keypoint, Landmark, Position};

/// The keypoints of all 17 landmarks of one person at one instant.
///
/// A pose always has exactly one keypoint per landmark. A landmark the pose model could not
/// see is a keypoint with zero confidence, never a missing entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    keypoints: [Keypoint; Landmark::COUNT],
}

impl Pose {
    /// Creates a pose from its keypoints in COCO order (see [`Landmark::ALL`]).
    #[must_use]
    pub const fn new(keypoints: [Keypoint; Landmark::COUNT]) -> Self {
        Self { keypoints }
    }

    /// Creates a pose by asking for the keypoint of each landmark, in COCO order.
    #[must_use]
    pub fn from_fn(keypoint_of: impl FnMut(Landmark) -> Keypoint) -> Self {
        Self::new(Landmark::ALL.map(keypoint_of))
    }

    /// The keypoint of a landmark.
    #[must_use]
    pub const fn keypoint(&self, landmark: Landmark) -> Keypoint {
        self.keypoints[landmark.index()]
    }

    /// Every landmark with its keypoint, in COCO order.
    pub fn keypoints(&self) -> impl ExactSizeIterator<Item = (Landmark, Keypoint)> + '_ {
        Landmark::ALL
            .into_iter()
            .zip(self.keypoints.iter().copied())
    }

    /// The position of a landmark, or `None` when its keypoint is not reliable under the threshold.
    #[must_use]
    pub fn reliable_position(&self, landmark: Landmark, threshold: Confidence) -> Option<Position> {
        let keypoint = self.keypoint(landmark);
        keypoint.is_reliable(threshold).then(|| keypoint.position())
    }

    /// The mirror image of the pose: left and right swap, and the pose flips horizontally about
    /// its own vertical centre line, so it stays where it was in the frame.
    ///
    /// The centre line lies halfway between the leftmost and the rightmost detected keypoints
    /// (those with a positive confidence). Undetected keypoints have no meaningful position, so
    /// they do not move the line; when nothing was detected, every keypoint is used. Each
    /// confidence travels with its keypoint. Mirroring twice gives back the original pose, up to
    /// rounding.
    #[must_use]
    pub fn mirrored(&self) -> Self {
        let axis = self.mirror_axis();
        Self::from_fn(|landmark| {
            let source = self.keypoint(landmark.mirrored());
            Keypoint::new(source.position().mirrored_about(axis), source.confidence())
        })
    }

    /// The x coordinate of the vertical line the pose is mirrored about.
    fn mirror_axis(&self) -> f32 {
        let is_detected = |keypoint: &&Keypoint| keypoint.confidence() > Confidence::ZERO;
        let any_detected = self.keypoints.iter().any(|keypoint| is_detected(&keypoint));
        let (leftmost, rightmost) = self
            .keypoints
            .iter()
            .filter(|keypoint| !any_detected || is_detected(keypoint))
            .map(|keypoint| keypoint.position().x())
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), x| {
                (low.min(x), high.max(x))
            });
        leftmost / 2.0 + rightmost / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{t_pose, t_pose_position, t_pose_with, threshold};

    fn numbered(landmark: Landmark) -> Keypoint {
        #[allow(clippy::cast_precision_loss)] // Indices are below 17.
        let index = landmark.index() as f32;
        Keypoint::from_raw(index, -index, 0.5).unwrap()
    }

    #[test]
    fn stores_keypoints_in_coco_order() {
        let keypoints = Landmark::ALL.map(numbered);
        let pose = Pose::new(keypoints);
        assert_eq!(pose.keypoint(Landmark::Nose), numbered(Landmark::Nose));
        assert_eq!(
            pose.keypoint(Landmark::LeftWrist),
            numbered(Landmark::LeftWrist)
        );
        assert_eq!(
            pose.keypoint(Landmark::RightAnkle),
            numbered(Landmark::RightAnkle)
        );
    }

    #[test]
    fn from_fn_asks_once_for_each_landmark_in_order() {
        let mut asked = Vec::new();
        let pose = Pose::from_fn(|landmark| {
            asked.push(landmark);
            numbered(landmark)
        });
        assert_eq!(asked, Landmark::ALL.to_vec());
        assert_eq!(pose, Pose::new(Landmark::ALL.map(numbered)));
    }

    #[test]
    fn lists_every_landmark_with_its_keypoint() {
        let pose = Pose::from_fn(numbered);
        let listed: Vec<_> = pose.keypoints().collect();
        assert_eq!(listed.len(), Landmark::COUNT);
        for (landmark, keypoint) in listed {
            assert_eq!(keypoint, numbered(landmark));
        }
    }

    #[test]
    fn gives_the_position_of_a_reliable_keypoint() {
        let pose = t_pose();
        assert_eq!(
            pose.reliable_position(Landmark::LeftShoulder, threshold()),
            Some(Position::new(0.6, 0.3).unwrap())
        );
    }

    #[test]
    fn hides_the_position_of_an_unreliable_keypoint() {
        let pose = Pose::from_fn(|_| Keypoint::from_raw(0.5, 0.5, 0.1).unwrap());
        assert_eq!(pose.reliable_position(Landmark::Nose, threshold()), None);
    }

    #[test]
    fn hides_every_position_when_nothing_was_detected() {
        let pose = Pose::from_fn(|_| Keypoint::new(Position::ORIGIN, Confidence::ZERO));
        for landmark in Landmark::ALL {
            assert_eq!(pose.reliable_position(landmark, Confidence::ZERO), None);
        }
    }

    fn assert_near(actual: Keypoint, expected: Keypoint) {
        let (a, e) = (actual.position(), expected.position());
        assert!(
            (a.x() - e.x()).abs() < 1e-6 && (a.y() - e.y()).abs() < 1e-6,
            "expected {e:?}, got {a:?}"
        );
        assert_eq!(actual.confidence(), expected.confidence());
    }

    fn keypoint(x: f32, y: f32, confidence: f32) -> Keypoint {
        Keypoint::from_raw(x, y, confidence).unwrap()
    }

    /// A T-pose with the left wrist raised and less confidently detected.
    fn waving_left_hand() -> Pose {
        t_pose_with(|landmark| (landmark == Landmark::LeftWrist).then_some((0.90, 0.15, 0.7)))
    }

    #[test]
    fn mirrors_an_asymmetric_pose_onto_the_other_side() {
        let mirrored = waving_left_hand().mirrored();
        assert_near(
            mirrored.keypoint(Landmark::RightWrist),
            keypoint(0.10, 0.15, 0.7),
        );
        assert_near(
            mirrored.keypoint(Landmark::LeftWrist),
            keypoint(0.90, 0.30, 0.9),
        );
        assert_near(
            mirrored.keypoint(Landmark::RightElbow),
            keypoint(0.25, 0.30, 0.9),
        );
    }

    #[test]
    fn keeps_the_mirrored_pose_where_it_was_in_the_frame() {
        let pose = t_pose_with(|landmark| {
            let (x, y) = t_pose_position(landmark);
            Some((x + 0.3, y, 0.9))
        });
        let mirrored = pose.mirrored();
        assert_near(
            mirrored.keypoint(Landmark::LeftWrist),
            keypoint(1.20, 0.30, 0.9),
        );
        assert_near(
            mirrored.keypoint(Landmark::RightWrist),
            keypoint(0.40, 0.30, 0.9),
        );
    }

    #[test]
    fn mirroring_twice_gives_the_pose_back() {
        let pose = waving_left_hand();
        let twice = pose.mirrored().mirrored();
        for landmark in Landmark::ALL {
            assert_near(twice.keypoint(landmark), pose.keypoint(landmark));
        }
    }

    #[test]
    fn moves_undetected_keypoints_to_the_other_side_without_using_them_as_reference() {
        let pose =
            t_pose_with(|landmark| (landmark == Landmark::RightWrist).then_some((5.0, 5.0, 0.0)));
        let mirrored = pose.mirrored();
        assert_eq!(
            mirrored.keypoint(Landmark::LeftWrist).confidence(),
            Confidence::ZERO
        );
        // Without the undetected wrist the pose spans 0.25..0.90, so the centre line is 0.575.
        assert_near(
            mirrored.keypoint(Landmark::RightWrist),
            keypoint(0.25, 0.30, 0.9),
        );
        assert_near(mirrored.keypoint(Landmark::Nose), keypoint(0.65, 0.20, 0.9));
    }

    #[test]
    fn mirrors_a_pose_where_nothing_was_detected_about_all_its_keypoints() {
        let pose = Pose::from_fn(|landmark| {
            let (x, y) = t_pose_position(landmark);
            keypoint(x, y, 0.0)
        });
        let mirrored = pose.mirrored();
        assert_near(
            mirrored.keypoint(Landmark::RightWrist),
            keypoint(0.10, 0.30, 0.0),
        );
        assert_near(
            mirrored.keypoint(Landmark::LeftWrist),
            keypoint(0.90, 0.30, 0.0),
        );
    }

    #[test]
    fn keeps_keypoints_on_the_centre_line_in_place() {
        let pose = t_pose();
        let mirrored = pose.mirrored();
        assert_eq!(
            mirrored.keypoint(Landmark::Nose),
            pose.keypoint(Landmark::Nose)
        );
    }

    #[test]
    fn keeps_a_single_detected_keypoint_in_place() {
        let pose = Pose::from_fn(|landmark| {
            if landmark == Landmark::LeftWrist {
                keypoint(0.8, 0.4, 0.9)
            } else {
                keypoint(0.0, 0.0, 0.0)
            }
        });
        assert_eq!(
            pose.mirrored().keypoint(Landmark::RightWrist),
            keypoint(0.8, 0.4, 0.9)
        );
    }

    #[test]
    fn mirroring_extreme_coordinates_stays_finite() {
        let pose = Pose::from_fn(|landmark| {
            let x = if landmark.index() % 2 == 0 {
                f32::MAX
            } else {
                f32::MIN
            };
            keypoint(x, 0.0, 0.9)
        });
        for (_, keypoint) in pose.mirrored().keypoints() {
            assert!(keypoint.position().x().is_finite());
        }
    }
}
