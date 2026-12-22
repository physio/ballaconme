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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{t_pose, threshold};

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
}
