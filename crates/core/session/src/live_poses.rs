//! The poses found in one camera frame.

use body::Pose;
use choreography::{MostProminentPerson, Timestamp};
use scoring::PlayerPose;

use crate::MonotonicInstant;

/// The poses the pose estimator found in one camera frame, with its capture instant and, when
/// it falls inside the playback span, the timestamp of the reference video at that instant.
///
/// They are not yet assigned to players. Without a timestamp they can still be drawn, for
/// example while the players take their places, but never scored.
#[derive(Debug, Clone, PartialEq)]
pub struct LivePoses {
    captured_at: MonotonicInstant,
    timestamp: Option<Timestamp>,
    poses: Vec<Pose>,
}

impl LivePoses {
    /// The `poses` found in a camera frame captured at `captured_at`, while the reference video
    /// was at `timestamp`, if it was playing.
    #[must_use]
    pub const fn new(
        captured_at: MonotonicInstant,
        timestamp: Option<Timestamp>,
        poses: Vec<Pose>,
    ) -> Self {
        Self {
            captured_at,
            timestamp,
            poses,
        }
    }

    /// When the camera frame reached the app.
    #[must_use]
    pub const fn captured_at(&self) -> MonotonicInstant {
        self.captured_at
    }

    /// The timestamp of the reference video when the frame was captured, or `None` when it was
    /// captured outside the playback span.
    #[must_use]
    pub const fn timestamp(&self) -> Option<Timestamp> {
        self.timestamp
    }

    /// The poses found in the frame, one per person, in no particular order. Empty when nobody
    /// was found.
    #[must_use]
    pub fn poses(&self) -> &[Pose] {
        &self.poses
    }

    /// Gives back the poses.
    #[must_use]
    pub fn into_poses(self) -> Vec<Pose> {
        self.poses
    }

    /// Player assignment for a round of one player: the index, in [`poses`](Self::poses), of
    /// the person who is the player, the most prominent person under `rule`. `None` when
    /// nobody in view can be the player. Everyone else in view is no player.
    #[must_use]
    pub fn assign_one_player(&self, rule: MostProminentPerson) -> Option<usize> {
        rule.most_prominent(&self.poses)
    }

    /// The player pose of the person at `person`, which can be scored, or `None` when the
    /// frame was captured outside the playback span or there is no such person.
    #[must_use]
    pub fn player_pose(&self, person: usize) -> Option<PlayerPose> {
        let timestamp = self.timestamp?;
        let pose = self.poses.get(person)?;
        Some(PlayerPose::new(timestamp, pose.clone()))
    }
}

#[cfg(test)]
mod tests {
    use body::{Confidence, Keypoint, Position};

    use super::*;

    fn pose() -> Pose {
        let keypoint = Keypoint::new(Position::new(0.5, 0.5).unwrap(), Confidence::FULL);
        Pose::from_fn(|_| keypoint)
    }

    /// A person standing at `x`, `height` tall, every keypoint at `confidence`.
    fn person(x: f32, height: f32, confidence: f32) -> Pose {
        Pose::from_fn(|landmark| {
            #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
            let share = landmark.index() as f32 / 16.0;
            let side = if landmark.index() % 2 == 0 { 0.2 } else { -0.2 };
            Keypoint::new(
                Position::new(x + side * height, share * height).unwrap(),
                Confidence::new(confidence).unwrap(),
            )
        })
    }

    fn rule() -> MostProminentPerson {
        MostProminentPerson::new(Confidence::new(0.3).unwrap())
    }

    #[test]
    fn holds_the_poses_of_a_frame_seen_while_playing() {
        let live = LivePoses::new(
            MonotonicInstant::from_millis(1_040),
            Some(Timestamp::from_millis(40)),
            vec![pose(), pose()],
        );
        assert_eq!(live.captured_at(), MonotonicInstant::from_millis(1_040));
        assert_eq!(live.timestamp(), Some(Timestamp::from_millis(40)));
        assert_eq!(live.poses().len(), 2);
        assert_eq!(live.into_poses(), vec![pose(), pose()]);
    }

    #[test]
    fn has_no_timestamp_outside_the_playback_span() {
        let live = LivePoses::new(MonotonicInstant::START, None, vec![pose()]);
        assert_eq!(live.timestamp(), None);
        assert_eq!(live.poses().len(), 1);
    }

    #[test]
    fn may_hold_no_pose_at_all() {
        let live = LivePoses::new(
            MonotonicInstant::from_millis(5),
            Some(Timestamp::ZERO),
            Vec::new(),
        );
        assert_eq!(live.poses(), []);
    }

    #[test]
    fn assigns_the_most_prominent_person_to_the_player() {
        let live = LivePoses::new(
            MonotonicInstant::START,
            None,
            vec![person(0.2, 0.3, 0.9), person(0.8, 0.9, 0.9)],
        );
        assert_eq!(live.assign_one_player(rule()), Some(1));
    }

    #[test]
    fn assigns_nobody_when_nobody_is_reliable_or_in_view() {
        let faint = LivePoses::new(MonotonicInstant::START, None, vec![person(0.5, 1.0, 0.1)]);
        assert_eq!(faint.assign_one_player(rule()), None);
        let empty = LivePoses::new(MonotonicInstant::START, None, Vec::new());
        assert_eq!(empty.assign_one_player(rule()), None);
    }

    #[test]
    fn gives_the_player_pose_with_the_frame_timestamp() {
        let live = LivePoses::new(
            MonotonicInstant::from_millis(900),
            Some(Timestamp::from_millis(2_500)),
            vec![pose(), person(0.5, 0.8, 0.9)],
        );
        let player = live.player_pose(1).unwrap();
        assert_eq!(player.timestamp(), Timestamp::from_millis(2_500));
        assert_eq!(*player.pose(), person(0.5, 0.8, 0.9));
    }

    #[test]
    fn gives_no_player_pose_outside_the_playback_span_or_for_a_missing_person() {
        let unscored = LivePoses::new(MonotonicInstant::START, None, vec![pose()]);
        assert_eq!(unscored.player_pose(0), None);
        let scored = LivePoses::new(MonotonicInstant::START, Some(Timestamp::ZERO), vec![pose()]);
        assert_eq!(scored.player_pose(1), None);
    }
}
