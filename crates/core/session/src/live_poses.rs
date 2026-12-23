//! The poses found in one camera frame.

use body::Pose;
use choreography::Timestamp;
use scoring::PlayerPose;

use crate::{MonotonicInstant, TorsoColour};

/// The poses the pose estimator found in one camera frame, with its capture instant and, when
/// it falls inside the playback span, the timestamp of the reference video at that instant.
/// With player identification by bib colour, they also carry each person's torso colour,
/// sampled from the frame before it was dropped.
///
/// They are not yet assigned to players: [`PlayerIdentification`](crate::PlayerIdentification)
/// does that. Without
/// a timestamp they can still be drawn, for example while the players take their places, but
/// never scored.
#[derive(Debug, Clone, PartialEq)]
pub struct LivePoses {
    captured_at: MonotonicInstant,
    timestamp: Option<Timestamp>,
    poses: Vec<Pose>,
    /// The torso colour of each person, in the order of `poses`, or empty when not sampled.
    torso_colours: Vec<Option<TorsoColour>>,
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
            torso_colours: Vec::new(),
        }
    }

    /// The same live poses with the torso colour of each person, as `colour_of` tells it from
    /// their pose, person after person.
    #[must_use]
    pub fn with_torso_colours(
        mut self,
        colour_of: impl FnMut(&Pose) -> Option<TorsoColour>,
    ) -> Self {
        self.torso_colours = self.poses.iter().map(colour_of).collect();
        self
    }

    /// The torso colour of the person at `person`, or `None` when they have none, it was not
    /// sampled, or there is no such person.
    #[must_use]
    pub fn torso_colour(&self, person: usize) -> Option<TorsoColour> {
        self.torso_colours.get(person).copied().flatten()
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
    use crate::Hue;

    fn pose() -> Pose {
        let keypoint = Keypoint::new(Position::new(0.5, 0.5).unwrap(), Confidence::FULL);
        Pose::from_fn(|_| keypoint)
    }

    /// A pose whose keypoints all differ.
    fn spread_pose() -> Pose {
        Pose::from_fn(|landmark| {
            #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
            let x = landmark.index() as f32 / 20.0;
            Keypoint::from_raw(x, 0.5, 0.9).unwrap()
        })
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
    fn carries_the_torso_colour_of_each_person_in_order() {
        let red = TorsoColour::new(Hue::new(355.0).unwrap(), 0.8).unwrap();
        let mut colours = [Some(red), None].into_iter();
        let live = LivePoses::new(MonotonicInstant::START, None, vec![pose(), spread_pose()])
            .with_torso_colours(|_| colours.next().flatten());
        assert_eq!(live.torso_colour(0), Some(red));
        assert_eq!(live.torso_colour(1), None);
        assert_eq!(live.torso_colour(2), None);
    }

    #[test]
    fn has_no_torso_colour_unless_sampled() {
        let live = LivePoses::new(MonotonicInstant::START, None, vec![pose()]);
        assert_eq!(live.torso_colour(0), None);
        let sampled = live.with_torso_colours(|_| None);
        assert_eq!(sampled.torso_colour(0), None);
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
    fn gives_the_player_pose_with_the_frame_timestamp() {
        let live = LivePoses::new(
            MonotonicInstant::from_millis(900),
            Some(Timestamp::from_millis(2_500)),
            vec![pose(), spread_pose()],
        );
        let player = live.player_pose(1).unwrap();
        assert_eq!(player.timestamp(), Timestamp::from_millis(2_500));
        assert_eq!(*player.pose(), spread_pose());
    }

    #[test]
    fn gives_no_player_pose_outside_the_playback_span_or_for_a_missing_person() {
        let unscored = LivePoses::new(MonotonicInstant::START, None, vec![pose()]);
        assert_eq!(unscored.player_pose(0), None);
        let scored = LivePoses::new(MonotonicInstant::START, Some(Timestamp::ZERO), vec![pose()]);
        assert_eq!(scored.player_pose(1), None);
    }
}
