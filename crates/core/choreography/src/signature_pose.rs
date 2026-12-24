//! The signature pose: the pose of the reference dancer that stands for a choreography in the
//! choreography library when it has no video thumbnail.

use body::{Confidence, Landmark, Pose, Position};

use crate::{Choreography, DanceSegments};

/// How many keypoints of a pose must be reliable for it to be a signature pose, at least.
pub const SIGNATURE_MIN_RELIABLE_KEYPOINTS: usize = 12;

/// How far a wrist may lie from the torso centre, in torso lengths, at most: farther, the pose
/// model got the wrist wrong, since no arm reaches that far.
pub const SIGNATURE_MAX_REACH: f64 = 2.5;

/// The signature pose of `choreography`: the pose with the arms most open among its eligible
/// poses inside `segments` (its dance segments), or among all its eligible poses when none
/// lies inside one. Keypoints are reliable from `threshold` up.
///
/// A pose is eligible with at least [`SIGNATURE_MIN_RELIABLE_KEYPOINTS`] reliable keypoints,
/// among them both shoulders and both hips, a torso of non-zero length (from the midpoint of the
/// shoulders to that of the hips), and no reliable wrist farther than [`SIGNATURE_MAX_REACH`]
/// torso lengths from the torso centre (the midpoint of those two midpoints). How open its arms
/// are is the distance of both wrists from the torso centre, in torso lengths, an unreliable
/// wrist counting zero. Ties go to the earliest pose.
///
/// Returns `None` when no pose is eligible.
#[must_use]
pub fn signature_pose<'c>(
    choreography: &'c Choreography,
    segments: &DanceSegments,
    threshold: Confidence,
) -> Option<&'c Pose> {
    let mut best_inside: Option<(f64, &Pose)> = None;
    let mut best_anywhere: Option<(f64, &Pose)> = None;
    for (timestamp, pose) in choreography.poses() {
        let Some(openness) = arm_openness(pose, threshold) else {
            continue;
        };
        let keep = |best: &mut Option<(f64, &'c Pose)>| {
            if best.is_none_or(|(most, _)| openness > most) {
                *best = Some((openness, pose));
            }
        };
        keep(&mut best_anywhere);
        if segments.contains(timestamp) {
            keep(&mut best_inside);
        }
    }
    best_inside.or(best_anywhere).map(|(_, pose)| pose)
}

/// How open the arms of `pose` are, in torso lengths, or `None` when it is not eligible.
fn arm_openness(pose: &Pose, threshold: Confidence) -> Option<f64> {
    let reliable = pose
        .keypoints()
        .filter(|(_, keypoint)| keypoint.is_reliable(threshold))
        .count();
    if reliable < SIGNATURE_MIN_RELIABLE_KEYPOINTS {
        return None;
    }
    let at = |landmark| pose.reliable_position(landmark, threshold);
    let shoulders = at(Landmark::LeftShoulder)?.midpoint(at(Landmark::RightShoulder)?);
    let hips = at(Landmark::LeftHip)?.midpoint(at(Landmark::RightHip)?);
    let torso = distance(shoulders, hips);
    if !(torso > 0.0 && torso.is_finite()) {
        return None;
    }
    let centre = shoulders.midpoint(hips);
    let mut openness = 0.0;
    for wrist in [Landmark::LeftWrist, Landmark::RightWrist] {
        if let Some(position) = at(wrist) {
            let reach = distance(position, centre) / torso;
            if reach.is_nan() || reach > SIGNATURE_MAX_REACH {
                return None;
            }
            openness += reach;
        }
    }
    Some(openness)
}

/// The distance between two positions, computed without overflow.
fn distance(a: Position, b: Position) -> f64 {
    (f64::from(a.x()) - f64::from(b.x())).hypot(f64::from(a.y()) - f64::from(b.y()))
}

#[cfg(test)]
mod tests {
    use body::Keypoint;

    use super::*;
    use crate::test_support::{pose_at, rate, threshold, video_of_secs};
    use crate::{DanceSegment, PoseSample, Timestamp};

    fn secs(seconds: u64) -> Timestamp {
        Timestamp::from_millis(seconds * 1000)
    }

    /// `pose_at(0.5, 1.0)` with its wrists moved to `left` and `right`, or left unreliable
    /// when `None`.
    fn with_wrists(left: Option<(f32, f32)>, right: Option<(f32, f32)>) -> Pose {
        let standing = pose_at(0.5, 1.0);
        Pose::from_fn(|landmark| {
            let moved = match landmark {
                Landmark::LeftWrist => Some(left),
                Landmark::RightWrist => Some(right),
                _ => None,
            };
            match moved {
                Some(Some((x, y))) => Keypoint::from_raw(x, y, 0.9).unwrap(),
                Some(None) => Keypoint::from_raw(0.5, 0.5, 0.0).unwrap(),
                None => standing.keypoint(landmark),
            }
        })
    }

    /// Arms down along the body: the wrists of `pose_at`.
    fn arms_down() -> Pose {
        pose_at(0.5, 1.0)
    }

    /// Arms stretched out sideways, at shoulder height.
    fn arms_out() -> Pose {
        with_wrists(Some((0.95, 0.2)), Some((0.05, 0.2)))
    }

    /// Arms raised above the head.
    fn arms_up() -> Pose {
        with_wrists(Some((0.6, 0.0)), Some((0.4, 0.0)))
    }

    /// A choreography of one pose sample per second, `None` being a gap.
    fn choreography(poses: Vec<Option<Pose>>) -> Choreography {
        let seconds = u64::try_from(poses.len()).unwrap();
        Choreography::new(
            video_of_secs(seconds),
            rate(1.0),
            poses
                .into_iter()
                .zip(0..)
                .map(|(pose, second)| PoseSample::new(secs(second), pose))
                .collect(),
        )
        .unwrap()
    }

    fn segments(seconds: u64, spans: &[(u64, u64)]) -> DanceSegments {
        DanceSegments::new(
            video_of_secs(seconds),
            spans
                .iter()
                .map(|&(start, end)| DanceSegment::new(secs(start), secs(end)).unwrap())
                .collect(),
        )
        .unwrap()
    }

    fn none(seconds: u64) -> DanceSegments {
        DanceSegments::none(video_of_secs(seconds))
    }

    #[test]
    fn picks_the_pose_with_the_arms_most_open_inside_a_dance_segment() {
        let dance = choreography(vec![
            Some(arms_down()),
            Some(arms_out()),
            Some(arms_down()),
            Some(arms_up()),
        ]);
        let picked = signature_pose(&dance, &segments(4, &[(0, 4)]), threshold());
        assert_eq!(picked, Some(&arms_out()));
    }

    #[test]
    fn prefers_a_pose_inside_a_dance_segment_to_a_more_open_one_outside() {
        // The intro (0-2 s) has the most open pose, the dance (2-4 s) arms up.
        let dance = choreography(vec![
            Some(arms_out()),
            Some(arms_down()),
            Some(arms_up()),
            Some(arms_down()),
        ]);
        let picked = signature_pose(&dance, &segments(4, &[(2, 4)]), threshold());
        assert_eq!(picked, Some(&arms_up()));
    }

    #[test]
    fn looks_outside_the_dance_segments_when_no_pose_inside_is_eligible() {
        let unreliable = crate::test_support::pose_with_confidence(0.5, 1.0, 0.1);
        let dance = choreography(vec![Some(arms_up()), Some(unreliable), None]);
        let picked = signature_pose(&dance, &segments(3, &[(1, 3)]), threshold());
        assert_eq!(picked, Some(&arms_up()));
    }

    #[test]
    fn looks_at_every_pose_without_dance_segments() {
        let dance = choreography(vec![Some(arms_down()), Some(arms_up())]);
        assert_eq!(
            signature_pose(&dance, &none(2), threshold()),
            Some(&arms_up())
        );
    }

    #[test]
    fn keeps_the_earliest_of_equally_open_poses() {
        // The same wrists, swapped: as open, whatever the rounding.
        let first = with_wrists(Some((0.75, 0.2)), Some((0.25, 0.2)));
        let same_but_later = with_wrists(Some((0.25, 0.2)), Some((0.75, 0.2)));
        let dance = choreography(vec![Some(first.clone()), Some(same_but_later)]);
        assert_eq!(signature_pose(&dance, &none(2), threshold()), Some(&first));
    }

    #[test]
    fn counts_an_unreliable_wrist_as_closed() {
        let one_arm_out = with_wrists(Some((0.95, 0.2)), None);
        let dance = choreography(vec![Some(one_arm_out.clone()), Some(arms_out())]);
        assert_eq!(
            signature_pose(&dance, &none(2), threshold()),
            Some(&arms_out())
        );
        let alone = choreography(vec![Some(one_arm_out.clone())]);
        assert_eq!(
            signature_pose(&alone, &none(1), threshold()),
            Some(&one_arm_out)
        );
    }

    #[test]
    fn skips_a_wrist_farther_than_any_arm_reaches() {
        // The torso is 0.3 long, centred at y = 0.35: a wrist 1 away is over 3 torso lengths.
        let wrong_wrist = with_wrists(Some((1.5, 0.35)), Some((0.3, 0.5)));
        let dance = choreography(vec![Some(wrong_wrist), Some(arms_down())]);
        assert_eq!(
            signature_pose(&dance, &none(2), threshold()),
            Some(&arms_down())
        );
    }

    #[test]
    fn skips_a_pose_without_both_shoulders_and_hips() {
        for hidden in [
            Landmark::LeftShoulder,
            Landmark::RightShoulder,
            Landmark::LeftHip,
            Landmark::RightHip,
        ] {
            let pose = arms_out();
            let without = Pose::from_fn(|landmark| {
                let keypoint = pose.keypoint(landmark);
                if landmark == hidden {
                    Keypoint::new(keypoint.position(), Confidence::new(0.0).unwrap())
                } else {
                    keypoint
                }
            });
            let dance = choreography(vec![Some(without), Some(arms_down())]);
            assert_eq!(
                signature_pose(&dance, &none(2), threshold()),
                Some(&arms_down()),
                "{hidden:?}"
            );
        }
    }

    #[test]
    fn needs_twelve_reliable_keypoints() {
        let with_reliable = |count: usize| {
            let pose = arms_out();
            Pose::from_fn(|landmark| {
                let keypoint = pose.keypoint(landmark);
                // The face and the legs go first, so that the torso and wrists stay.
                let order = [0, 1, 2, 3, 4, 13, 14, 15, 16, 7, 8, 9, 10, 5, 6, 11, 12];
                let rank = order.iter().position(|&i| i == landmark.index()).unwrap();
                if rank < Landmark::COUNT - count {
                    Keypoint::new(keypoint.position(), Confidence::new(0.0).unwrap())
                } else {
                    keypoint
                }
            })
        };
        let enough = choreography(vec![Some(with_reliable(12))]);
        assert!(signature_pose(&enough, &none(1), threshold()).is_some());
        let too_few = choreography(vec![Some(with_reliable(11))]);
        assert_eq!(signature_pose(&too_few, &none(1), threshold()), None);
    }

    #[test]
    fn skips_a_pose_whose_torso_has_no_length() {
        let flat = Pose::from_fn(|landmark| match landmark {
            Landmark::LeftHip | Landmark::LeftShoulder => {
                Keypoint::from_raw(0.6, 0.3, 0.9).unwrap()
            }
            Landmark::RightHip | Landmark::RightShoulder => {
                Keypoint::from_raw(0.4, 0.3, 0.9).unwrap()
            }
            other => arms_out().keypoint(other),
        });
        let dance = choreography(vec![Some(flat)]);
        assert_eq!(signature_pose(&dance, &none(1), threshold()), None);
    }

    #[test]
    fn has_none_without_an_eligible_pose() {
        let unreliable = crate::test_support::pose_with_confidence(0.5, 1.0, 0.2);
        let dance = choreography(vec![None, Some(unreliable), None]);
        assert_eq!(
            signature_pose(&dance, &segments(3, &[(0, 3)]), threshold()),
            None
        );
    }

    #[test]
    fn reaches_the_limit_but_not_beyond_it() {
        // Torso from y = 0.2 to y = 0.5: 0.3 long, centred at (0.5, 0.35).
        let reach = |torso_lengths: f32| with_wrists(Some((0.5 + 0.3 * torso_lengths, 0.35)), None);
        #[expect(clippy::cast_possible_truncation, reason = "a small constant")]
        let limit = SIGNATURE_MAX_REACH as f32;
        let at_limit = choreography(vec![Some(reach(limit - 0.001))]);
        assert!(signature_pose(&at_limit, &none(1), threshold()).is_some());
        let beyond = choreography(vec![Some(reach(limit + 0.01))]);
        assert_eq!(signature_pose(&beyond, &none(1), threshold()), None);
    }
}
