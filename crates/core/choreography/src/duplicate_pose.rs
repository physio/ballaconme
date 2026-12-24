//! Duplicate poses: the same person found twice in one frame.

use core::cmp::Ordering;
use core::fmt;

use body::{Confidence, Landmark, Pose};

use crate::pose_distance::{Located, MIN_COMMON_KEYPOINTS};

/// How far a weaker copy of a person may lie from the better one and still be a **weak
/// duplicate**:
///
/// - the **weak duplicate radius**: at least half of the landmarks reliable in both lie within
///   this many body sizes of each other (0.2 by default, twice the duplicate radius);
/// - the **weak duplicate containment**: at least this share of the weaker pose's body box lies
///   inside the better pose's (0.9 by default).
///
/// The pose estimator sometimes reports, next to a person, a weaker copy of them with fewer
/// reliable keypoints, a little beside the person: just beyond the duplicate radius, but inside
/// their body box. Two people side by side are as near, but their body boxes stick out of each
/// other, and they are found as well as each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeakDuplicateLimits {
    radius: f32,
    containment: f32,
}

/// Why weak duplicate limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WeakDuplicateLimitsError {
    /// The weak duplicate radius is negative or not finite. Holds the value.
    Radius(f32),
    /// The weak duplicate containment is not a share between 0 and 1. Holds the value.
    Containment(f32),
}

impl fmt::Display for WeakDuplicateLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Radius(value) => write!(
                f,
                "a weak duplicate radius must be a finite, non-negative number of body sizes, not {value}"
            ),
            Self::Containment(value) => write!(
                f,
                "a weak duplicate containment must be a share between 0 and 1, not {value}"
            ),
        }
    }
}

impl std::error::Error for WeakDuplicateLimitsError {}

impl WeakDuplicateLimits {
    /// The weak duplicate radius used by default, in body sizes.
    pub const DEFAULT_RADIUS: f32 = 0.2;
    /// The weak duplicate containment used by default.
    pub const DEFAULT_CONTAINMENT: f32 = 0.9;
    /// The limits used by default.
    const DEFAULT: Self = Self {
        radius: Self::DEFAULT_RADIUS,
        containment: Self::DEFAULT_CONTAINMENT,
    };

    /// Limits of `radius` body sizes and a containment of `containment`.
    ///
    /// # Errors
    ///
    /// Returns [`WeakDuplicateLimitsError::Radius`] when `radius` is negative or not finite,
    /// and [`WeakDuplicateLimitsError::Containment`] when `containment` is not in [0, 1].
    pub fn new(radius: f32, containment: f32) -> Result<Self, WeakDuplicateLimitsError> {
        if !radius.is_finite() || radius < 0.0 {
            return Err(WeakDuplicateLimitsError::Radius(radius));
        }
        if !(0.0..=1.0).contains(&containment) {
            return Err(WeakDuplicateLimitsError::Containment(containment));
        }
        Ok(Self {
            radius,
            containment,
        })
    }

    /// The weak duplicate radius, in body sizes.
    #[must_use]
    pub const fn radius(self) -> f32 {
        self.radius
    }

    /// The weak duplicate containment.
    #[must_use]
    pub const fn containment(self) -> f32 {
        self.containment
    }
}

impl Default for WeakDuplicateLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Tells duplicate poses apart from different people, and keeps the better of two duplicates.
///
/// Two poses found in the same frame are **duplicate poses**, the same person found twice,
/// when at least half of the landmarks reliable in both lie within the **duplicate radius**
/// (0.1 body sizes, the mean of the two) of each other, comparing them as they are or with left
/// and right swapped, whichever matches more; it takes at least 3 such landmarks. With fewer
/// landmarks reliable in both, they are duplicates when their body boxes overlap with an
/// intersection over union of at least 0.7.
///
/// They are also duplicates when one is a **weak duplicate** of the other: it has fewer
/// reliable keypoints, its body box lies mostly inside the other's, and at least half of the
/// landmarks reliable in both (at least 3) lie within the wider radius of the
/// [`WeakDuplicateLimits`].
///
/// Of two duplicate poses, the **better pose** has more reliable keypoints, then the higher
/// total confidence of its reliable keypoints; on a tie, the first one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DuplicatePoses {
    threshold: Confidence,
    weak: WeakDuplicateLimits,
}

impl DuplicatePoses {
    /// The duplicate radius, in body sizes.
    pub const RADIUS: f32 = 0.1;
    /// The share of the landmarks reliable in both poses that must lie within the radius.
    pub const MIN_SHARE: f32 = 0.5;
    /// The intersection over union of the body boxes from which two poses sharing few reliable
    /// landmarks are duplicates.
    pub const MIN_BOX_OVERLAP: f32 = 0.7;

    /// The rule that trusts only keypoints reliable under the pose model's `threshold`, with
    /// the default weak duplicate limits.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self {
            threshold,
            weak: WeakDuplicateLimits::DEFAULT,
        }
    }

    /// The same rule with the weak duplicate limits `weak`.
    #[must_use]
    pub const fn with_weak_limits(mut self, weak: WeakDuplicateLimits) -> Self {
        self.weak = weak;
        self
    }

    /// The weak duplicate limits.
    #[must_use]
    pub const fn weak_limits(self) -> WeakDuplicateLimits {
        self.weak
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
        let body_size = a.body_box().diagonal() / 2.0 + b.body_box().diagonal() / 2.0;
        let duplicate = match self.share_coinciding(a, b, Self::RADIUS * body_size) {
            Some(share) => share >= Self::MIN_SHARE,
            None => a.body_box().intersection_over_union(b.body_box()) >= Self::MIN_BOX_OVERLAP,
        };
        duplicate
            || self.is_weak_duplicate(a, b, body_size)
            || self.is_weak_duplicate(b, a, body_size)
    }

    /// Whether `weak` is a weak duplicate of `strong`, given the mean of their body sizes.
    fn is_weak_duplicate(self, weak: Located<'_>, strong: Located<'_>, body_size: f32) -> bool {
        self.reliable_quality(weak.pose()).0 < self.reliable_quality(strong.pose()).0
            && weak.body_box().share_within(strong.body_box()) >= self.weak.containment
            && self
                .share_coinciding(weak, strong, self.weak.radius * body_size)
                .is_some_and(|share| share >= Self::MIN_SHARE)
    }

    /// The share of the landmarks reliable in both `a` and `b` that lie within `radius` of each
    /// other, as they are or with left and right swapped, whichever is larger, or `None` when
    /// fewer than [`MIN_COMMON_KEYPOINTS`] are reliable in both either way.
    fn share_coinciding(self, a: Located<'_>, b: Located<'_>, radius: f32) -> Option<f32> {
        let as_is = self.coinciding(a.pose(), b.pose(), radius, |landmark| landmark);
        let swapped = self.coinciding(a.pose(), b.pose(), radius, Landmark::mirrored);
        [as_is, swapped]
            .into_iter()
            .filter(|&(_, common)| common >= MIN_COMMON_KEYPOINTS)
            .map(|(near, common)| f32::from(near) / f32::from(common))
            .reduce(f32::max)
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
    pub(crate) fn quality_order(self, a: &Pose, b: &Pose) -> Ordering {
        let (count_a, total_a) = self.reliable_quality(a);
        let (count_b, total_b) = self.reliable_quality(b);
        count_a
            .cmp(&count_b)
            .then_with(|| total_a.total_cmp(&total_b))
    }

    /// How many keypoints of `pose` are reliable, and their total confidence.
    pub(crate) fn reliable_quality(self, pose: &Pose) -> (usize, f32) {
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
    use crate::test_support::{
        self, WEAK_COPY_LANDMARKS as COPIED, lowered, only, pose_at, pose_with_confidence,
        threshold,
    };

    fn rule() -> DuplicatePoses {
        DuplicatePoses::new(threshold())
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

    fn weak_copy() -> Pose {
        test_support::weak_copy(0.5)
    }

    #[test]
    fn finds_a_weak_copy_beside_the_person_inside_their_body_box() {
        let dancer = pose_at(0.5, 0.8);
        let copy = weak_copy();
        assert!(rule().are_duplicates(&dancer, &copy));
        assert!(rule().are_duplicates(&copy, &dancer));
        assert_eq!(
            rule().suppress(vec![copy, dancer.clone()]),
            vec![dancer],
            "the weak copy is suppressed"
        );
    }

    #[test]
    fn a_copy_as_complete_as_the_person_is_no_weak_duplicate() {
        // As near, as far inside, but with as many reliable keypoints: someone else.
        let dancer = only(&pose_at(0.5, 0.8), &COPIED);
        assert!(!rule().are_duplicates(&dancer, &weak_copy()));
    }

    #[test]
    fn a_weaker_person_shoulder_to_shoulder_is_no_weak_duplicate() {
        // A fifth of a body size aside, but their body box sticks out of the dancer's.
        let neighbour = only(&pose_at(0.66, 0.8), &COPIED);
        assert!(!rule().are_duplicates(&pose_at(0.5, 0.8), &neighbour));
    }

    #[test]
    fn a_weak_pose_inside_the_body_box_but_beyond_the_radius_is_no_weak_duplicate() {
        // A small figure in front of the dancer's legs: inside their box, its landmarks far
        // from the dancer's.
        let small = only(&pose_at(0.5, 0.2), &COPIED);
        let small = lowered(&small, 0.55);
        assert!(!rule().are_duplicates(&pose_at(0.5, 0.8), &small));
    }

    #[test]
    fn narrower_weak_limits_find_fewer_weak_duplicates() {
        let none = WeakDuplicateLimits::new(0.0, 1.0).unwrap();
        let strict = rule().with_weak_limits(none);
        assert_eq!(strict.weak_limits(), none);
        assert!(!strict.are_duplicates(&pose_at(0.5, 0.8), &weak_copy()));
        assert!(strict.are_duplicates(&pose_at(0.5, 0.8), &pose_at(0.51, 0.8)));
        assert_eq!(rule().weak_limits(), WeakDuplicateLimits::default());
    }

    #[test]
    fn validates_the_weak_duplicate_limits() {
        let limits = WeakDuplicateLimits::default();
        assert_eq!(limits.radius(), 0.2);
        assert_eq!(limits.containment(), 0.9);
        assert!(WeakDuplicateLimits::new(0.0, 0.0).is_ok());
        for radius in [-0.1, f32::NAN, f32::INFINITY] {
            assert!(matches!(
                WeakDuplicateLimits::new(radius, 0.9),
                Err(WeakDuplicateLimitsError::Radius(_))
            ));
        }
        for containment in [-0.1, 1.1, f32::NAN] {
            assert!(matches!(
                WeakDuplicateLimits::new(0.2, containment),
                Err(WeakDuplicateLimitsError::Containment(_))
            ));
        }
        assert!(
            WeakDuplicateLimitsError::Radius(-1.0)
                .to_string()
                .contains("-1")
        );
        assert!(
            WeakDuplicateLimitsError::Containment(1.5)
                .to_string()
                .contains("1.5")
        );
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
