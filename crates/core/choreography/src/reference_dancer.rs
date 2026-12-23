//! Picking the reference dancer out of the people found in a frame.

use body::{Confidence, Landmark, Pose};

use crate::Timestamp;

/// How the reference dancer is picked out of the people found in each sampled frame.
///
/// Choreography extraction calls it once per sampled frame, in timestamp order, so an
/// implementation may remember earlier frames to follow the same person.
pub trait ReferenceDancerSelector {
    /// Picks the reference dancer among `people`, the poses found in the frame at `timestamp`,
    /// or returns `None` when the reference dancer is not among them.
    fn select(&mut self, timestamp: Timestamp, people: Vec<Pose>) -> Option<Pose>;
}

/// Picks the most prominent person: the one whose reliable keypoints span the largest box,
/// by area.
///
/// It is the policy used until the teacher can choose the reference dancer. It suits videos
/// with one dancer in front of the camera, and prefers that dancer over small background
/// figures such as posters or the audience. It does not follow anyone from frame to frame.
///
/// A person whose reliable keypoints span no area (fewer than two, or all on one line) is
/// never picked. Ties go to the first person in the list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MostProminentPerson {
    threshold: Confidence,
}

impl MostProminentPerson {
    /// The policy that trusts only keypoints reliable under the pose model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self { threshold }
    }

    /// The confidence threshold that makes a keypoint reliable.
    #[must_use]
    pub const fn threshold(self) -> Confidence {
        self.threshold
    }

    /// The area of the box spanned by the reliable keypoints of `pose`, in squared normalized
    /// image units. Zero when fewer than two keypoints are reliable.
    fn prominence(self, pose: &Pose) -> f32 {
        let mut reliable = Landmark::ALL
            .iter()
            .filter_map(|&landmark| pose.reliable_position(landmark, self.threshold));
        let Some(first) = reliable.next() else {
            return 0.0;
        };
        let (mut left, mut right, mut top, mut bottom) =
            (first.x(), first.x(), first.y(), first.y());
        for position in reliable {
            left = left.min(position.x());
            right = right.max(position.x());
            top = top.min(position.y());
            bottom = bottom.max(position.y());
        }
        (right - left) * (bottom - top)
    }

    /// The index of the most prominent person among `people`, or `None` when nobody's
    /// reliable keypoints span an area. Ties go to the first person.
    #[must_use]
    pub fn most_prominent(self, people: &[Pose]) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for (index, person) in people.iter().enumerate() {
            let prominence = self.prominence(person);
            // NaN, from an absurd keypoint far outside the frame, is never above zero.
            let is_candidate = prominence > 0.0;
            let beats_best = best.is_none_or(|(best_prominence, _)| prominence > best_prominence);
            if is_candidate && beats_best {
                best = Some((prominence, index));
            }
        }
        best.map(|(_, index)| index)
    }
}

impl ReferenceDancerSelector for MostProminentPerson {
    fn select(&mut self, _timestamp: Timestamp, mut people: Vec<Pose>) -> Option<Pose> {
        let index = self.most_prominent(&people)?;
        Some(people.swap_remove(index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, pose_with_confidence, threshold};
    use body::{Keypoint, Position};

    fn select(people: Vec<Pose>) -> Option<Pose> {
        MostProminentPerson::new(threshold()).select(Timestamp::ZERO, people)
    }

    /// A pose whose only reliable keypoints are at `positions`.
    fn pose_reliable_at(positions: &[(f32, f32)]) -> Pose {
        Pose::from_fn(|landmark| {
            let (x, y, confidence) = positions
                .get(landmark.index())
                .map_or((0.5, 0.5, 0.0), |&(x, y)| (x, y, 0.9));
            Keypoint::from_raw(x, y, confidence).unwrap()
        })
    }

    #[test]
    fn picks_the_only_person() {
        assert_eq!(select(vec![pose_at(0.5, 0.8)]), Some(pose_at(0.5, 0.8)));
    }

    #[test]
    fn picks_the_largest_person_over_small_background_figures() {
        let dancer = pose_at(0.9, 0.9);
        let people = vec![pose_at(0.2, 0.2), dancer.clone(), pose_at(1.5, 0.3)];
        assert_eq!(select(people), Some(dancer));
    }

    #[test]
    fn finds_nobody_in_an_empty_frame() {
        assert_eq!(select(Vec::new()), None);
    }

    #[test]
    fn ignores_keypoints_below_the_threshold() {
        let faint_giant = pose_with_confidence(0.5, 1.0, 0.3);
        let small = pose_at(1.2, 0.4);
        assert_eq!(select(vec![faint_giant, small.clone()]), Some(small));
    }

    #[test]
    fn trusts_keypoints_exactly_at_the_threshold() {
        let at_threshold = pose_with_confidence(0.5, 0.8, 0.5);
        assert_eq!(select(vec![at_threshold.clone()]), Some(at_threshold));
    }

    #[test]
    fn never_picks_a_person_without_reliable_keypoints() {
        assert_eq!(select(vec![pose_with_confidence(0.5, 1.0, 0.0)]), None);
        assert_eq!(select(vec![pose_with_confidence(0.5, 1.0, 0.49)]), None);
    }

    #[test]
    fn never_picks_a_person_whose_reliable_keypoints_span_no_area() {
        let single = pose_reliable_at(&[(0.5, 0.5)]);
        let vertical_line = pose_reliable_at(&[(0.5, 0.1), (0.5, 0.9)]);
        let horizontal_line = pose_reliable_at(&[(0.1, 0.5), (0.9, 0.5), (0.5, 0.5)]);
        assert_eq!(select(vec![single, vertical_line, horizontal_line]), None);
    }

    #[test]
    fn picks_a_person_with_two_reliable_keypoints_spanning_an_area() {
        let two = pose_reliable_at(&[(0.1, 0.1), (0.2, 0.3)]);
        assert_eq!(select(vec![two.clone()]), Some(two));
    }

    #[test]
    fn gives_ties_to_the_first_person() {
        // Same place and size, told apart only by confidence.
        let first = pose_with_confidence(0.5, 0.5, 0.8);
        let second = pose_with_confidence(0.5, 0.5, 0.9);
        assert_eq!(select(vec![first.clone(), second]), Some(first));
    }

    #[test]
    fn handles_keypoints_far_outside_the_frame() {
        let huge = Pose::from_fn(|landmark| {
            let x = if landmark.index() % 2 == 0 {
                -f32::MAX
            } else {
                f32::MAX
            };
            Keypoint::new(Position::new(x, 0.5).unwrap(), threshold())
        });
        let normal = pose_at(0.5, 0.8);
        // The huge pose spans an infinite width but no height: its area is NaN.
        assert_eq!(select(vec![huge, normal.clone()]), Some(normal));
    }

    #[test]
    fn measures_the_box_of_reliable_keypoints() {
        let policy = MostProminentPerson::new(threshold());
        let pose = pose_reliable_at(&[(0.1, 0.2), (0.5, 0.2), (0.3, 1.2)]);
        assert!((policy.prominence(&pose) - 0.4).abs() < 1e-6);
        assert_eq!(policy.threshold(), threshold());
    }

    #[test]
    fn tells_the_index_of_the_most_prominent_person() {
        let policy = MostProminentPerson::new(threshold());
        let people = [pose_at(0.2, 0.2), pose_at(0.9, 0.9), pose_at(1.5, 0.3)];
        assert_eq!(policy.most_prominent(&people), Some(1));
        assert_eq!(policy.most_prominent(&[pose_at(0.5, 0.8)]), Some(0));
    }

    #[test]
    fn tells_no_index_when_nobody_is_prominent() {
        let policy = MostProminentPerson::new(threshold());
        assert_eq!(policy.most_prominent(&[]), None);
        assert_eq!(
            policy.most_prominent(&[pose_with_confidence(0.5, 1.0, 0.1)]),
            None
        );
    }

    #[test]
    fn tells_the_first_index_on_a_tie() {
        let policy = MostProminentPerson::new(threshold());
        let people = [pose_at(0.5, 0.5), pose_at(0.5, 0.5)];
        assert_eq!(policy.most_prominent(&people), Some(0));
    }
}
