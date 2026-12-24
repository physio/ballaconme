//! Pose distance: how far apart two poses of one person are, whichever way they face.

use body::{BodyBox, Confidence, Landmark, Pose, Position};

/// How many keypoints must be reliable in both poses for their keypoint distance to be
/// measured; with fewer, the distance between the centres of their body boxes is used.
pub const MIN_COMMON_KEYPOINTS: u8 = 3;

/// A pose with its body box, which must have a finite, positive body size.
#[derive(Debug, Clone, Copy)]
pub struct Located<'p> {
    pose: &'p Pose,
    body_box: BodyBox,
}

impl<'p> Located<'p> {
    /// `pose` with `body_box`, the body box of its reliable keypoints, which has a body size.
    pub const fn new(pose: &'p Pose, body_box: BodyBox) -> Self {
        Self { pose, body_box }
    }

    /// `pose` with the body box of its keypoints reliable under `threshold`, or `None` when
    /// they span no body size.
    pub fn of(pose: &'p Pose, threshold: Confidence) -> Option<Self> {
        let body_box = BodyBox::of(pose, threshold)?;
        has_body_size(body_box).then_some(Self { pose, body_box })
    }

    /// The pose.
    pub const fn pose(self) -> &'p Pose {
        self.pose
    }

    /// Its body box.
    pub const fn body_box(self) -> BodyBox {
        self.body_box
    }
}

/// Whether `body_box` has a finite, positive body size.
pub fn has_body_size(body_box: BodyBox) -> bool {
    body_box.diagonal() > 0.0 && body_box.diagonal().is_finite()
}

/// The pose distance from `from`, moved by `shift`, to `to`, in body sizes (the mean of the two).
///
/// It is the mean distance of the keypoints reliable in both poses, comparing them as they are
/// or with the left and right landmarks of `to` swapped, whichever is smaller: a dancer who
/// spins shows the image their other side, and the pose model then swaps left and right. When
/// fewer than [`MIN_COMMON_KEYPOINTS`] keypoints are reliable in both either way, it is the
/// distance between the centres of their body boxes.
pub fn pose_distance(
    from: Located<'_>,
    shift: (f32, f32),
    to: Located<'_>,
    threshold: Confidence,
) -> f32 {
    let as_is = mean_keypoint_distance(from.pose, shift, to.pose, threshold, |landmark| landmark);
    let swapped = mean_keypoint_distance(from.pose, shift, to.pose, threshold, Landmark::mirrored);
    let distance = match (as_is, swapped) {
        (Some(a), Some(b)) => a.min(b),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => distance_moved(from.body_box.centre(), shift, to.body_box.centre()),
    };
    let body_size = from.body_box.diagonal() / 2.0 + to.body_box.diagonal() / 2.0;
    distance / body_size
}

/// The mean distance of the keypoints reliable in both `from` (moved by `shift`) and `to`,
/// each landmark of `from` compared with `counterpart` of it in `to`, or `None` when fewer than
/// [`MIN_COMMON_KEYPOINTS`] are.
fn mean_keypoint_distance(
    from: &Pose,
    shift: (f32, f32),
    to: &Pose,
    threshold: Confidence,
    counterpart: impl Fn(Landmark) -> Landmark,
) -> Option<f32> {
    let mut total = 0.0_f32;
    let mut common = 0_u8;
    for landmark in Landmark::ALL {
        let (Some(start), Some(end)) = (
            from.reliable_position(landmark, threshold),
            to.reliable_position(counterpart(landmark), threshold),
        ) else {
            continue;
        };
        total += distance_moved(start, shift, end);
        common += 1;
    }
    (common >= MIN_COMMON_KEYPOINTS).then(|| total / f32::from(common))
}

/// The distance from `from` moved by `shift` to `to`.
pub fn distance_moved(from: Position, shift: (f32, f32), to: Position) -> f32 {
    (to.x() - from.x() - shift.0).hypot(to.y() - from.y() - shift.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, pose_with_confidence, threshold};
    use body::Keypoint;

    fn located(pose: &Pose) -> Located<'_> {
        Located::of(pose, threshold()).unwrap()
    }

    /// `pose` with the left and right labels swapped, every keypoint staying where it is: what
    /// the pose model reports when a dancer turns their back.
    fn turned(pose: &Pose) -> Pose {
        Pose::from_fn(|landmark| pose.keypoint(landmark.mirrored()))
    }

    #[test]
    fn measures_no_distance_between_a_pose_and_itself() {
        let pose = pose_at(0.5, 0.8);
        assert_eq!(
            pose_distance(located(&pose), (0.0, 0.0), located(&pose), threshold()),
            0.0
        );
    }

    #[test]
    fn measures_a_step_aside_in_body_sizes() {
        let from = pose_at(0.5, 0.8);
        let to = pose_at(0.6, 0.8);
        let size = located(&from).body_box().diagonal();
        let distance = pose_distance(located(&from), (0.0, 0.0), located(&to), threshold());
        assert!((distance - 0.1 / size).abs() < 1e-5, "{distance}");
    }

    #[test]
    fn a_shift_moves_the_first_pose_before_measuring() {
        let from = pose_at(0.5, 0.8);
        let to = pose_at(0.6, 0.8);
        let distance = pose_distance(located(&from), (0.1, 0.0), located(&to), threshold());
        assert!(distance < 1e-5, "{distance}");
    }

    #[test]
    fn a_spin_that_swaps_left_and_right_keeps_the_pose_near() {
        let facing = pose_at(0.5, 0.8);
        let back = turned(&facing);
        let distance = pose_distance(located(&facing), (0.0, 0.0), located(&back), threshold());
        assert!(distance < 1e-5, "{distance}");
    }

    #[test]
    fn falls_back_to_the_body_box_centres_with_few_shared_keypoints() {
        // Only the nose and the left ankle of one pose, the nose and the right ear of the other.
        let sparse = |x: f32, keep: [Landmark; 2]| {
            let pose = pose_at(x, 0.8);
            Pose::from_fn(|landmark| {
                let keypoint = pose.keypoint(landmark);
                if keep.contains(&landmark) {
                    keypoint
                } else {
                    Keypoint::new(keypoint.position(), Confidence::ZERO)
                }
            })
        };
        let from = sparse(0.5, [Landmark::Nose, Landmark::LeftAnkle]);
        let to = sparse(0.7, [Landmark::Nose, Landmark::RightEar]);
        let (a, b) = (located(&from), located(&to));
        let expected = distance_moved(a.body_box().centre(), (0.0, 0.0), b.body_box().centre())
            / (a.body_box().diagonal() / 2.0 + b.body_box().diagonal() / 2.0);
        let distance = pose_distance(a, (0.0, 0.0), b, threshold());
        assert!((distance - expected).abs() < 1e-6, "{distance} {expected}");
    }

    #[test]
    fn locates_only_poses_with_a_body_size() {
        let faint = pose_with_confidence(0.5, 0.8, 0.1);
        assert!(Located::of(&faint, threshold()).is_none());
        let pose = pose_at(0.5, 0.8);
        let found = located(&pose);
        assert_eq!(found.pose(), &pose);
        assert!(has_body_size(found.body_box()));
    }

    #[test]
    fn measures_the_distance_moved_after_a_shift() {
        let from = Position::new(0.0, 0.0).unwrap();
        let to = Position::new(3.0, 4.0).unwrap();
        assert_eq!(distance_moved(from, (0.0, 0.0), to), 5.0);
        assert_eq!(distance_moved(from, (3.0, 4.0), to), 0.0);
    }
}
