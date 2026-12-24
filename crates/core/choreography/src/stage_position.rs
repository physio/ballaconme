//! The stage position of a candidate: where they stand across the reference video.

use body::{BodyBox, Confidence};

use crate::PersonTrack;

/// Where a candidate stands across the reference video, from left to right as the video shows
/// it: the median, over their poses, of the x of the centre of their body box, in normalized
/// image coordinates (from 0 at the left edge to the frame's width over its height).
///
/// Only poses whose body box has an area count, so that a stray keypoint does not place a
/// dancer. A dancer who moves around is placed where they stand most.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct StagePosition(f32);

impl StagePosition {
    /// The stage position of `track`, its keypoints reliable from `threshold` up, or `None`
    /// when none of its body boxes has an area.
    #[must_use]
    pub fn of(track: &PersonTrack, threshold: Confidence) -> Option<Self> {
        let mut xs: Vec<f32> = track
            .poses()
            .iter()
            .filter_map(|(_, pose)| BodyBox::of(pose, threshold))
            .filter(|body_box| body_box.area() > 0.0 && body_box.area().is_finite())
            .map(|body_box| body_box.centre().x())
            .collect();
        if xs.is_empty() {
            return None;
        }
        xs.sort_by(f32::total_cmp);
        // The lower median, as the candidate ranking takes it.
        Some(Self(xs[(xs.len() - 1) / 2]))
    }

    /// The x of the stage position, in normalized image coordinates.
    #[must_use]
    pub const fn x(self) -> f32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use body::{Keypoint, Pose, Position};

    use super::*;
    use crate::test_support::{pose_at, pose_with_confidence, threshold};
    use crate::{Timestamp, TrackId};

    fn track_at(xs: &[f32]) -> PersonTrack {
        let poses = xs
            .iter()
            .enumerate()
            .map(|(index, &x)| {
                (
                    Timestamp::from_millis(u64::try_from(index).unwrap() * 100),
                    pose_at(x, 0.8),
                )
            })
            .collect();
        PersonTrack::new(TrackId::new(1), poses).unwrap()
    }

    #[test]
    fn places_a_dancer_where_their_body_is_centred() {
        let position = StagePosition::of(&track_at(&[0.5, 0.5, 0.5]), threshold()).unwrap();
        assert!((position.x() - 0.5).abs() < 1e-5, "{position:?}");
    }

    #[test]
    fn places_a_dancer_who_moves_around_where_they_stand_most() {
        let wandering = track_at(&[0.4, 0.4, 1.6, 0.4, 0.42]);
        let position = StagePosition::of(&wandering, threshold()).unwrap();
        assert!((position.x() - 0.4).abs() < 1e-5, "{position:?}");
    }

    #[test]
    fn orders_dancers_from_left_to_right() {
        let left = StagePosition::of(&track_at(&[0.3]), threshold()).unwrap();
        let right = StagePosition::of(&track_at(&[1.2]), threshold()).unwrap();
        assert!(left < right);
    }

    #[test]
    fn takes_the_lower_middle_of_an_even_number_of_poses() {
        let position = StagePosition::of(&track_at(&[0.2, 0.6, 1.0, 1.4]), threshold()).unwrap();
        assert!((position.x() - 0.6).abs() < 1e-5, "{position:?}");
    }

    #[test]
    fn has_none_without_a_body_box_with_an_area() {
        let unreliable = pose_with_confidence(0.5, 0.8, 0.1);
        let point = Pose::from_fn(|_| {
            Keypoint::new(
                Position::new(0.5, 0.5).unwrap(),
                Confidence::new(0.9).unwrap(),
            )
        });
        let track = PersonTrack::new(
            TrackId::new(2),
            vec![
                (Timestamp::ZERO, unreliable),
                (Timestamp::from_millis(100), point),
            ],
        )
        .unwrap();
        assert_eq!(StagePosition::of(&track, threshold()), None);
    }

    #[test]
    fn ignores_the_poses_without_a_body_box_with_an_area() {
        let point = Pose::from_fn(|_| {
            Keypoint::new(
                Position::new(1.5, 0.5).unwrap(),
                Confidence::new(0.9).unwrap(),
            )
        });
        let track = PersonTrack::new(
            TrackId::new(2),
            vec![
                (Timestamp::ZERO, point.clone()),
                (Timestamp::from_millis(100), point),
                (Timestamp::from_millis(200), pose_at(0.7, 0.8)),
            ],
        )
        .unwrap();
        let position = StagePosition::of(&track, threshold()).unwrap();
        assert!((position.x() - 0.7).abs() < 1e-5, "{position:?}");
    }
}
