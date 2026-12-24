//! Duplicate poses: the same person found twice in one frame.

use core::cmp::Ordering;

use body::{Confidence, Landmark, Pose};

use crate::pose_distance::{Located, MIN_COMMON_KEYPOINTS};

/// Tells duplicate poses apart from different people, and keeps the better of two duplicates.
///
/// Two poses found in the same frame are **duplicate poses**, the same person found twice,
/// when at least half of the landmarks reliable in both lie within the **duplicate radius**
/// (0.1 body sizes, the mean of the two) of each other, comparing them as they are or with left
/// and right swapped, whichever matches more; it takes at least 3 such landmarks. With fewer
/// landmarks reliable in both, they are duplicates when their body boxes overlap with an
/// intersection over union of at least 0.7.
///
/// Of two duplicate poses, the **better pose** has more reliable keypoints, then the higher
/// total confidence of its reliable keypoints; on a tie, the first one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DuplicatePoses {
    threshold: Confidence,
}

impl DuplicatePoses {
    /// The duplicate radius, in body sizes.
    pub const RADIUS: f32 = 0.1;
    /// The share of the landmarks reliable in both poses that must lie within the radius.
    pub const MIN_SHARE: f32 = 0.5;
    /// The intersection over union of the body boxes from which two poses sharing few reliable
    /// landmarks are duplicates.
    pub const MIN_BOX_OVERLAP: f32 = 0.7;

    /// The rule that trusts only keypoints reliable under the pose model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self { threshold }
    }

    /// Whether `a` and `b`, found in the same frame, are the same person found twice. A pose
    /// without a body size is never a duplicate.
    #[must_use]
    pub fn are_duplicates(self, a: &Pose, b: &Pose) -> bool {
        let (Some(a), Some(b)) = (
            Located::of(a, self.threshold),
            Located::of(b, self.threshold),
        ) else {
            return false;
        };
        let radius = Self::RADIUS * (a.body_box().diagonal() / 2.0 + b.body_box().diagonal() / 2.0);
        let as_is = self.coinciding(a.pose(), b.pose(), radius, |landmark| landmark);
        let swapped = self.coinciding(a.pose(), b.pose(), radius, Landmark::mirrored);
        let best = [as_is, swapped]
            .into_iter()
            .filter(|&(_, common)| common >= MIN_COMMON_KEYPOINTS)
            .map(|(near, common)| f32::from(near) / f32::from(common))
            .reduce(f32::max);
        match best {
            Some(share) => share >= Self::MIN_SHARE,
            None => a.body_box().intersection_over_union(b.body_box()) >= Self::MIN_BOX_OVERLAP,
        }
    }

    /// The better of `a` and `b`: `a` unless `b` is strictly better.
    #[must_use]
    pub fn better<'p>(self, a: &'p Pose, b: &'p Pose) -> &'p Pose {
        if self.quality_order(b, a) == Ordering::Greater {
            b
        } else {
            a
        }
    }

    /// `people`, found in one frame, without duplicate poses: of each group of duplicates, only
    /// the better pose stays. The poses kept stay in the order they were found.
    #[must_use]
    pub fn suppress(self, people: Vec<Pose>) -> Vec<Pose> {
        let mut order: Vec<usize> = (0..people.len()).collect();
        // Best first; a stable sort keeps the first found first among equals.
        order.sort_by(|&a, &b| self.quality_order(&people[b], &people[a]));
        let mut kept: Vec<usize> = Vec::with_capacity(people.len());
        for index in order {
            if !kept
                .iter()
                .any(|&other| self.are_duplicates(&people[other], &people[index]))
            {
                kept.push(index);
            }
        }
        kept.sort_unstable();
        let mut keep = vec![false; people.len()];
        for index in kept {
            keep[index] = true;
        }
        people
            .into_iter()
            .zip(keep)
            .filter_map(|(pose, keep)| keep.then_some(pose))
            .collect()
    }

    /// How many landmarks reliable in both `a` and `b` (each landmark of `a` compared with
    /// `counterpart` of it in `b`) lie within `radius` of each other, and how many are reliable
    /// in both.
    fn coinciding(
        self,
        a: &Pose,
        b: &Pose,
        radius: f32,
        counterpart: impl Fn(Landmark) -> Landmark,
    ) -> (u8, u8) {
        let mut near = 0_u8;
        let mut common = 0_u8;
        for landmark in Landmark::ALL {
            let (Some(from), Some(to)) = (
                a.reliable_position(landmark, self.threshold),
                b.reliable_position(counterpart(landmark), self.threshold),
            ) else {
                continue;
            };
            common += 1;
            if (to.x() - from.x()).hypot(to.y() - from.y()) <= radius {
                near += 1;
            }
        }
        (near, common)
    }

    /// How `a` compares with `b` as a pose of the person: more reliable keypoints first, then
    /// a higher total confidence of them.
    fn quality_order(self, a: &Pose, b: &Pose) -> Ordering {
        let (count_a, total_a) = self.reliable_quality(a);
        let (count_b, total_b) = self.reliable_quality(b);
        count_a
            .cmp(&count_b)
            .then_with(|| total_a.total_cmp(&total_b))
    }

    /// How many keypoints of `pose` are reliable, and their total confidence.
    fn reliable_quality(self, pose: &Pose) -> (usize, f32) {
        pose.keypoints()
            .filter(|(_, keypoint)| keypoint.is_reliable(self.threshold))
            .fold((0, 0.0), |(count, total), (_, keypoint)| {
                (count + 1, total + keypoint.confidence().value())
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, pose_with_confidence, threshold};
    use body::Keypoint;

    fn rule() -> DuplicatePoses {
        DuplicatePoses::new(threshold())
    }

    /// `pose` with only the landmarks `keep` reliable.
    fn only(pose: &Pose, keep: &[Landmark]) -> Pose {
        Pose::from_fn(|landmark| {
            let keypoint = pose.keypoint(landmark);
            if keep.contains(&landmark) {
                keypoint
            } else {
                Keypoint::new(keypoint.position(), Confidence::ZERO)
            }
        })
    }

    #[test]
    fn finds_the_same_person_found_twice_slightly_apart() {
        assert!(rule().are_duplicates(&pose_at(0.5, 0.8), &pose_at(0.51, 0.8)));
    }

    #[test]
    fn finds_a_partial_duplicate_of_the_upper_body() {
        let full = pose_at(0.5, 0.8);
        let upper = only(
            &pose_at(0.505, 0.8),
            &[
                Landmark::Nose,
                Landmark::LeftShoulder,
                Landmark::RightShoulder,
                Landmark::LeftElbow,
                Landmark::RightElbow,
            ],
        );
        assert!(rule().are_duplicates(&full, &upper));
    }

    #[test]
    fn finds_a_duplicate_with_left_and_right_swapped() {
        let pose = pose_at(0.5, 0.8);
        let swapped = Pose::from_fn(|landmark| pose.keypoint(landmark.mirrored()));
        assert!(rule().are_duplicates(&pose, &swapped));
    }

    #[test]
    fn never_takes_two_people_side_by_side_for_duplicates() {
        assert!(!rule().are_duplicates(&pose_at(0.5, 0.8), &pose_at(0.8, 0.8)));
        // Shoulder to shoulder, a fifth of their height apart.
        assert!(!rule().are_duplicates(&pose_at(0.5, 0.8), &pose_at(0.66, 0.8)));
    }

    #[test]
    fn never_takes_a_small_person_in_front_of_a_tall_one_for_duplicates() {
        assert!(!rule().are_duplicates(&pose_at(0.5, 0.9), &pose_at(0.5, 0.5)));
    }

    #[test]
    fn compares_the_body_boxes_when_few_landmarks_are_shared() {
        let pose = pose_at(0.5, 0.8);
        let left = only(&pose, &[Landmark::LeftShoulder, Landmark::LeftAnkle]);
        let right = only(&pose, &[Landmark::RightShoulder, Landmark::RightAnkle]);
        // The two sides span boxes apart from each other.
        assert!(!rule().are_duplicates(&left, &right));
        let diagonal = [Landmark::LeftShoulder, Landmark::RightAnkle];
        let same_box = only(&pose, &diagonal);
        let nearly_the_same_box = only(&pose_at(0.502, 0.8), &diagonal);
        assert!(rule().are_duplicates(&same_box, &nearly_the_same_box));
    }

    #[test]
    fn a_pose_without_a_body_size_is_never_a_duplicate() {
        let faint = pose_with_confidence(0.5, 0.8, 0.1);
        assert!(!rule().are_duplicates(&faint, &faint));
        assert!(!rule().are_duplicates(&pose_at(0.5, 0.8), &faint));
    }

    #[test]
    fn prefers_the_pose_with_more_reliable_keypoints_then_more_confidence() {
        let full = pose_at(0.5, 0.8);
        let partial = only(
            &full,
            &[Landmark::Nose, Landmark::LeftHip, Landmark::RightAnkle],
        );
        assert_eq!(rule().better(&partial, &full), &full);
        assert_eq!(rule().better(&full, &partial), &full);
        let sure = pose_with_confidence(0.5, 0.8, 0.95);
        let unsure = pose_with_confidence(0.5, 0.8, 0.6);
        assert_eq!(rule().better(&unsure, &sure), &sure);
        let twin = pose_at(0.5, 0.8);
        assert!(
            core::ptr::eq(rule().better(&full, &twin), &raw const full),
            "ties keep the first"
        );
    }

    #[test]
    fn suppresses_duplicates_and_keeps_the_better_pose_in_place() {
        let dancer = pose_at(0.5, 0.8);
        let ghost = only(
            &pose_at(0.51, 0.8),
            &[
                Landmark::Nose,
                Landmark::LeftShoulder,
                Landmark::RightShoulder,
                Landmark::LeftHip,
            ],
        );
        let neighbour = pose_at(1.2, 0.8);
        let kept = rule().suppress(vec![ghost.clone(), neighbour.clone(), dancer.clone()]);
        assert_eq!(kept, vec![neighbour, dancer]);
    }

    #[test]
    fn suppresses_nothing_among_different_people_or_nobody() {
        let people = vec![pose_at(0.3, 0.8), pose_at(0.9, 0.8), pose_at(1.5, 0.8)];
        assert_eq!(rule().suppress(people.clone()), people);
        assert_eq!(rule().suppress(Vec::new()), Vec::<Pose>::new());
        let alone = vec![pose_at(0.3, 0.8)];
        assert_eq!(rule().suppress(alone.clone()), alone);
    }

    #[test]
    fn keeps_the_first_of_identical_duplicates() {
        let pose = pose_at(0.5, 0.8);
        assert_eq!(
            rule().suppress(vec![pose.clone(), pose.clone()]),
            vec![pose]
        );
    }
}
