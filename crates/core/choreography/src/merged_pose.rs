//! Merged poses: one pose the pose estimator spread over two people standing close together.

use core::cmp::Ordering;
use core::fmt;
use core::time::Duration;

use body::{Confidence, Pose};

use crate::DuplicatePoses;
use crate::pose_distance::Located;

/// When a pose counts as a merged pose of two people seen just before it:
///
/// - the **merge window**: the two people were seen at most this long before it (0.5 s by
///   default);
/// - the **merge width ratio**: its body box is at least this many times as wide as the wider of
///   theirs (2 by default).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MergedPoseLimits {
    window: Duration,
    width_ratio: f32,
}

/// Why merged pose limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MergedPoseLimitsError {
    /// The merge width ratio is below 1 or not finite. Holds the value.
    WidthRatio(f32),
}

impl fmt::Display for MergedPoseLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WidthRatio(value) => write!(
                f,
                "a merge width ratio must be a finite number of at least 1, not {value}"
            ),
        }
    }
}

impl std::error::Error for MergedPoseLimitsError {}

impl MergedPoseLimits {
    /// The merge window used by default.
    pub const DEFAULT_WINDOW: Duration = Duration::from_millis(500);
    /// The merge width ratio used by default.
    pub const DEFAULT_WIDTH_RATIO: f32 = 2.0;
    /// The limits used by default.
    const DEFAULT: Self = Self {
        window: Self::DEFAULT_WINDOW,
        width_ratio: Self::DEFAULT_WIDTH_RATIO,
    };

    /// Limits of a merge window of `window` and a merge width ratio of `width_ratio`.
    ///
    /// # Errors
    ///
    /// Returns [`MergedPoseLimitsError::WidthRatio`] when `width_ratio` is below 1 or not
    /// finite.
    pub fn new(window: Duration, width_ratio: f32) -> Result<Self, MergedPoseLimitsError> {
        if !width_ratio.is_finite() || width_ratio < 1.0 {
            return Err(MergedPoseLimitsError::WidthRatio(width_ratio));
        }
        Ok(Self {
            window,
            width_ratio,
        })
    }

    /// The merge window.
    #[must_use]
    pub const fn window(self) -> Duration {
        self.window
    }

    /// The merge width ratio.
    #[must_use]
    pub const fn width_ratio(self) -> f32 {
        self.width_ratio
    }
}

impl Default for MergedPoseLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Tells a **merged pose** apart: a single pose that the pose estimator spread over two people
/// standing close together, most of its keypoints on one of them and a few on the other.
///
/// A pose is a merged pose of two people seen within the merge window before it when:
/// - its body box holds the centres of both their body boxes, and is at least the merge width
///   ratio times as wide as the wider of theirs;
/// - they are two people apart: neither body box holds the other's centre;
/// - it is a worse pose than either of them (fewer reliable keypoints, then a lower total
///   confidence): the pose estimator is unsure of what it found.
///
/// A merged pose is no person: it must not move a track onto the place between the two.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MergedPoses {
    threshold: Confidence,
    limits: MergedPoseLimits,
}

impl MergedPoses {
    /// The rule with the default limits, trusting only keypoints reliable under the pose
    /// model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self {
            threshold,
            limits: MergedPoseLimits::DEFAULT,
        }
    }

    /// The same rule with `limits`.
    #[must_use]
    pub const fn with_limits(mut self, limits: MergedPoseLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The merged pose limits.
    #[must_use]
    pub const fn limits(self) -> MergedPoseLimits {
        self.limits
    }

    /// Whether `pose` is a merged pose of two of `people`, the latest poses of the people seen
    /// within the merge window before it. A pose without a body size never is.
    #[must_use]
    pub fn is_merged(self, pose: &Pose, people: &[&Pose]) -> bool {
        let Some(merged) = Located::of(pose, self.threshold) else {
            return false;
        };
        let quality = DuplicatePoses::new(self.threshold);
        let spanned: Vec<Located<'_>> = people
            .iter()
            .filter_map(|person| Located::of(person, self.threshold))
            .filter(|person| {
                merged.body_box().contains(person.body_box().centre())
                    && quality.quality_order(pose, person.pose()) == Ordering::Less
            })
            .collect();
        spanned.iter().enumerate().any(|(index, first)| {
            spanned[index + 1..].iter().any(|second| {
                let (a, b) = (first.body_box(), second.body_box());
                let apart = !a.contains(b.centre()) && !b.contains(a.centre());
                let wider = a.width().max(b.width());
                apart && merged.body_box().width() >= self.limits.width_ratio * wider
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{merged_pose as merged, pose_at, pose_with_confidence, threshold};
    use body::{Keypoint, Landmark, Position};

    fn rule() -> MergedPoses {
        MergedPoses::new(threshold())
    }

    #[test]
    fn finds_a_pose_spread_over_two_dancers_close_together() {
        let (left, right) = (pose_at(0.5, 0.8), pose_at(1.1, 0.8));
        assert!(rule().is_merged(&merged(0.5, 1.1, 0.6), &[&left, &right]));
        assert!(rule().is_merged(&merged(0.5, 1.1, 0.6), &[&right, &left]));
    }

    #[test]
    fn a_dancer_seen_with_their_arms_wide_is_no_merged_pose() {
        // As wide, holding both centres, but as sure as the others: a person, not a merger.
        let (left, right) = (pose_at(0.5, 0.8), pose_at(1.1, 0.8));
        let wide = merged(0.5, 1.1, 0.9);
        let wide = Pose::from_fn(|landmark| {
            Keypoint::new(wide.keypoint(landmark).position(), Confidence::FULL)
        });
        assert!(!rule().is_merged(&wide, &[&left, &right]));
    }

    #[test]
    fn needs_two_people_apart_to_merge() {
        let left = pose_at(0.5, 0.8);
        let pose = merged(0.5, 1.1, 0.6);
        assert!(!rule().is_merged(&pose, &[&left]), "one person only");
        assert!(!rule().is_merged(&pose, &[]), "nobody");
        let behind = pose_at(0.55, 0.8);
        assert!(
            !rule().is_merged(&pose, &[&left, &behind]),
            "two people one behind the other"
        );
    }

    #[test]
    fn a_pose_not_wide_enough_is_no_merged_pose() {
        // The two dancers almost touch: the pose is not twice as wide as either.
        let (left, right) = (pose_at(0.5, 0.8), pose_at(0.7, 0.8));
        let pose = merged(0.5, 0.7, 0.6);
        assert!(!rule().is_merged(&pose, &[&left, &right]));
        let loose = MergedPoseLimits::new(Duration::from_millis(500), 1.0).unwrap();
        assert!(rule().with_limits(loose).is_merged(&pose, &[&left, &right]));
    }

    #[test]
    fn a_pose_holding_only_one_centre_is_no_merged_pose() {
        let (left, far) = (pose_at(0.5, 0.8), pose_at(1.6, 0.8));
        assert!(!rule().is_merged(&merged(0.5, 1.1, 0.6), &[&left, &far]));
    }

    #[test]
    fn a_pose_without_a_body_size_is_never_merged() {
        let (left, right) = (pose_at(0.5, 0.8), pose_at(1.1, 0.8));
        let faint = pose_with_confidence(0.8, 0.8, 0.1);
        assert!(!rule().is_merged(&faint, &[&left, &right]));
        let lone = Pose::from_fn(|landmark| {
            let position = Position::new(0.8, 0.5).unwrap();
            let confidence = if landmark == Landmark::Nose {
                Confidence::FULL
            } else {
                Confidence::ZERO
            };
            Keypoint::new(position, confidence)
        });
        assert!(!rule().is_merged(&lone, &[&left, &right]));
    }

    #[test]
    fn validates_the_merged_pose_limits() {
        let limits = MergedPoseLimits::default();
        assert_eq!(limits.window(), Duration::from_millis(500));
        assert_eq!(limits.width_ratio(), 2.0);
        assert_eq!(rule().limits(), limits);
        assert!(MergedPoseLimits::new(Duration::ZERO, 1.0).is_ok());
        for ratio in [0.9, f32::NAN, f32::INFINITY] {
            assert!(matches!(
                MergedPoseLimits::new(Duration::from_millis(500), ratio),
                Err(MergedPoseLimitsError::WidthRatio(_))
            ));
        }
        assert!(
            MergedPoseLimitsError::WidthRatio(0.5)
                .to_string()
                .contains("0.5")
        );
    }
}
