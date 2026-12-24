//! Person tracking: following each person found in the sampled frames of a reference video
//! from one frame to the next.

use core::time::Duration;

use body::{BodyBox, Confidence, Pose};

use crate::pose_distance::{Located, has_body_size, pose_distance};
use crate::{ChoreographyError, DuplicatePoses, PersonTrack, Timestamp, TrackId, VideoInfo};

/// The body size ratio, larger over smaller, beyond which two poses are never the same person:
/// nobody doubles or triples in size from one frame to the next, a background figure is not the
/// dancer in front.
const MAX_SIZE_RATIO: f32 = 3.0;

/// How far ahead a track's motion is extrapolated at most. Beyond it, the person is expected
/// where they were last seen moving to, not further.
const MAX_PREDICTION: Duration = Duration::from_millis(500);

/// How much the newest movement counts in a track's velocity; the rest is the earlier velocity.
const VELOCITY_SMOOTHING: f32 = 0.5;

/// Follows each person found in the sampled frames of a reference video from one frame to the
/// next, giving each a person track with a stable track id.
///
/// Duplicate poses of a frame, the same person found twice, are suppressed first: only the
/// better pose is tracked. A person found in a frame is then matched to the open track whose
/// last pose, moved on at the track's velocity, is nearest by pose distance: the mean distance
/// of the keypoints reliable in both poses, as they are or with left and right swapped (a
/// dancer who spins), in body sizes. A match must lie within the **match distance** (0.5 body
/// sizes by default, plus 1.5 body sizes per second since the track was last seen) and the body
/// sizes must not differ more than threefold. Matches are made nearest first, each track and
/// person at most once. The velocity lets two people who cross keep their tracks. A person not
/// matched starts a new track. A track not seen for longer than the **track memory** (2 s by
/// default) is closed: the person was lost, and is a new track when found again; track
/// stitching may join the two tracks later.
///
/// People without at least two reliable keypoints spanning a body size are not tracked.
#[derive(Debug, Clone)]
pub struct PersonTracker {
    threshold: Confidence,
    memory: Duration,
    match_distance: f32,
    match_distance_growth: f32,
    video: VideoInfo,
    timestamps: Vec<Timestamp>,
    open: Vec<OpenTrack>,
    closed: Vec<PersonTrack>,
    next_id: u32,
}

/// A track that may still be continued.
#[derive(Debug, Clone)]
struct OpenTrack {
    id: TrackId,
    poses: Vec<(Timestamp, Pose)>,
    body_box: BodyBox,
    /// The velocity of the body box centre, in normalized image units per second.
    velocity: (f32, f32),
}

impl OpenTrack {
    fn last_seen(&self) -> Timestamp {
        self.poses[self.poses.len() - 1].0
    }

    fn last_pose(&self) -> &Pose {
        &self.poses[self.poses.len() - 1].1
    }

    fn close(self) -> PersonTrack {
        let id = self.id;
        PersonTrack::new(id, self.poses)
            .unwrap_or_else(|_| unreachable!("an open track has increasing poses"))
    }
}

/// A person found in the current frame, ready to be matched.
struct Detection {
    pose: Pose,
    body_box: BodyBox,
}

impl PersonTracker {
    /// The track memory used by default.
    pub const DEFAULT_MEMORY: Duration = Duration::from_secs(2);
    /// The match distance used by default between consecutive frames, in body sizes.
    pub const DEFAULT_MATCH_DISTANCE: f32 = 0.5;
    /// How much the match distance grows by default for each second a track was not seen, in
    /// body sizes.
    pub const DEFAULT_MATCH_DISTANCE_GROWTH: f32 = 1.5;

    /// A tracker of the sampled frames of `video`, trusting only keypoints reliable under the
    /// pose model's `threshold`, with the default settings.
    #[must_use]
    pub const fn new(video: VideoInfo, threshold: Confidence) -> Self {
        Self {
            threshold,
            memory: Self::DEFAULT_MEMORY,
            match_distance: Self::DEFAULT_MATCH_DISTANCE,
            match_distance_growth: Self::DEFAULT_MATCH_DISTANCE_GROWTH,
            video,
            timestamps: Vec::new(),
            open: Vec::new(),
            closed: Vec::new(),
            next_id: 0,
        }
    }

    /// The same tracker, with a track memory of `memory`.
    #[must_use]
    pub const fn with_memory(mut self, memory: Duration) -> Self {
        self.memory = memory;
        self
    }

    /// How long a track stays open without being seen.
    #[must_use]
    pub const fn memory(&self) -> Duration {
        self.memory
    }

    /// Whether no frame was tracked yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.timestamps.is_empty()
    }

    /// Tracks `people`, the poses found in the frame sampled at `timestamp`.
    ///
    /// # Errors
    ///
    /// Returns [`ChoreographyError::NotIncreasing`] when `timestamp` does not come after the
    /// previous frame's, and [`ChoreographyError::BeyondVideo`] when it lies beyond the end of
    /// the video. The frame is then ignored.
    pub fn track(
        &mut self,
        timestamp: Timestamp,
        people: Vec<Pose>,
    ) -> Result<(), ChoreographyError> {
        if let Some(&previous) = self.timestamps.last()
            && timestamp <= previous
        {
            return Err(ChoreographyError::NotIncreasing {
                previous,
                next: timestamp,
            });
        }
        if !self.video.contains(timestamp) {
            return Err(ChoreographyError::BeyondVideo {
                timestamp,
                duration: self.video.duration(),
            });
        }
        self.timestamps.push(timestamp);
        self.close_lost_tracks(timestamp);

        let detections: Vec<Detection> = DuplicatePoses::new(self.threshold)
            .suppress(people)
            .into_iter()
            .filter_map(|pose| {
                let body_box = BodyBox::of(&pose, self.threshold)?;
                has_body_size(body_box).then_some(Detection { pose, body_box })
            })
            .collect();

        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for (track_index, track) in self.open.iter().enumerate() {
            for (detection_index, detection) in detections.iter().enumerate() {
                if let Some(distance) = self.match_distance(track, detection, timestamp) {
                    pairs.push((distance, track_index, detection_index));
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut matched_tracks = vec![false; self.open.len()];
        let mut matches: Vec<Option<usize>> = vec![None; detections.len()];
        for (_, track_index, detection_index) in pairs {
            if !matched_tracks[track_index] && matches[detection_index].is_none() {
                matched_tracks[track_index] = true;
                matches[detection_index] = Some(track_index);
            }
        }

        for (detection, matched) in detections.into_iter().zip(matches) {
            if let Some(track_index) = matched {
                continue_track(&mut self.open[track_index], timestamp, detection);
            } else {
                let id = TrackId::new(self.next_id);
                self.next_id = self.next_id.saturating_add(1);
                self.open.push(OpenTrack {
                    id,
                    body_box: detection.body_box,
                    poses: vec![(timestamp, detection.pose)],
                    velocity: (0.0, 0.0),
                });
            }
        }
        Ok(())
    }

    /// Every sampled timestamp and every person track, in the order their people first
    /// appeared.
    #[must_use]
    pub fn finish(mut self) -> (Vec<Timestamp>, Vec<PersonTrack>) {
        self.closed
            .extend(self.open.into_iter().map(OpenTrack::close));
        self.closed.sort_by_key(PersonTrack::id);
        (self.timestamps, self.closed)
    }

    /// Closes the tracks not seen for longer than the track memory before `now`.
    fn close_lost_tracks(&mut self, now: Timestamp) {
        let memory = self.memory;
        let (lost, open): (Vec<_>, Vec<_>) = self
            .open
            .drain(..)
            .partition(|track| now.offset().saturating_sub(track.last_seen().offset()) > memory);
        self.open = open;
        self.closed.extend(lost.into_iter().map(OpenTrack::close));
    }

    /// How far `detection` lies from where `track` is expected at `now`, in body sizes, or
    /// `None` when it cannot be the same person.
    fn match_distance(
        &self,
        track: &OpenTrack,
        detection: &Detection,
        now: Timestamp,
    ) -> Option<f32> {
        let track_size = track.body_box.diagonal();
        let detection_size = detection.body_box.diagonal();
        let ratio = track_size.max(detection_size) / track_size.min(detection_size);
        if !ratio.is_finite() || ratio > MAX_SIZE_RATIO {
            return None;
        }
        let elapsed = now.offset().saturating_sub(track.last_seen().offset());
        let ahead = elapsed.min(MAX_PREDICTION).as_secs_f32();
        let shift = (track.velocity.0 * ahead, track.velocity.1 * ahead);
        let normalized = pose_distance(
            Located::new(track.last_pose(), track.body_box),
            shift,
            Located::new(&detection.pose, detection.body_box),
            self.threshold,
        );
        let limit = self.match_distance + self.match_distance_growth * elapsed.as_secs_f32();
        (normalized <= limit).then_some(normalized)
    }
}

/// Appends `detection`, found at `now`, to `track`, and updates the track's velocity.
fn continue_track(track: &mut OpenTrack, now: Timestamp, detection: Detection) {
    let elapsed = now
        .offset()
        .saturating_sub(track.last_seen().offset())
        .as_secs_f32();
    let from = track.body_box.centre();
    let to = detection.body_box.centre();
    if elapsed > 0.0 {
        let latest = ((to.x() - from.x()) / elapsed, (to.y() - from.y()) / elapsed);
        if latest.0.is_finite() && latest.1.is_finite() {
            track.velocity = (
                VELOCITY_SMOOTHING * latest.0 + (1.0 - VELOCITY_SMOOTHING) * track.velocity.0,
                VELOCITY_SMOOTHING * latest.1 + (1.0 - VELOCITY_SMOOTHING) * track.velocity.1,
            );
        }
    }
    track.body_box = detection.body_box;
    track.poses.push((now, detection.pose));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, pose_with_confidence, threshold, video_of_secs};
    use body::Keypoint;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn tracker() -> PersonTracker {
        PersonTracker::new(video_of_secs(60), threshold())
    }

    /// Tracks `frames`, one every 100 ms, and returns the tracks.
    fn track_frames(frames: Vec<Vec<Pose>>) -> Vec<PersonTrack> {
        let mut tracker = tracker();
        for (index, people) in (0_u64..).zip(frames) {
            tracker.track(at(index * 100), people).unwrap();
        }
        tracker.finish().1
    }

    /// The horizontal centre of each pose of `track`, rounded to hundredths.
    #[expect(clippy::cast_possible_truncation, reason = "small test values")]
    fn path(track: &PersonTrack) -> Vec<i32> {
        track
            .poses()
            .iter()
            .map(|(_, pose)| {
                let centre = BodyBox::of(pose, threshold()).unwrap().centre().x();
                (centre * 100.0).round() as i32
            })
            .collect()
    }

    #[test]
    fn follows_a_single_person_with_one_track() {
        let frames = (0..20_u8)
            .map(|step| vec![pose_at(0.5 + f32::from(step) * 0.01, 0.8)])
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].id(), TrackId::new(0));
        assert_eq!(tracks[0].pose_count(), 20);
    }

    #[test]
    fn keeps_two_people_standing_apart_on_their_own_tracks() {
        let frames = (0..10)
            .map(|step| {
                // The order the estimator reports them in changes from frame to frame.
                let (left, right) = (pose_at(0.3, 0.8), pose_at(1.2, 0.8));
                if step % 2 == 0 {
                    vec![left, right]
                } else {
                    vec![right, left]
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2);
        assert_eq!(path(&tracks[0]), vec![30; 10]);
        assert_eq!(path(&tracks[1]), vec![120; 10]);
    }

    #[test]
    fn keeps_the_tracks_of_two_people_who_cross() {
        // One walks right, the other left, at the same height; a taller one and a shorter one.
        // When they cross, only the one in front is found.
        let frames: Vec<Vec<Pose>> = (0..11_u8)
            .map(|step| {
                let step = f32::from(step);
                let walker_right = pose_at(0.3 + step * 0.06, 0.8);
                let walker_left = pose_at(0.9 - step * 0.06, 0.7);
                if (step - 5.0).abs() < f32::EPSILON {
                    vec![walker_right]
                } else {
                    vec![walker_left, walker_right]
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2, "{tracks:?}");
        let (right, left) = if path(&tracks[0])[0] == 30 {
            (&tracks[0], &tracks[1])
        } else {
            (&tracks[1], &tracks[0])
        };
        assert_eq!(
            path(right),
            [30, 36, 42, 48, 54, 60, 66, 72, 78, 84, 90].to_vec()
        );
        assert_eq!(
            path(left),
            [90, 84, 78, 72, 66, 54, 48, 42, 36, 30].to_vec()
        );
        assert_eq!(left.pose_at(at(500)), None, "hidden while crossing");
    }

    /// `pose` turned around: the pose model swaps left and right, every keypoint staying where
    /// it is.
    fn turned(pose: &Pose) -> Pose {
        Pose::from_fn(|landmark| pose.keypoint(landmark.mirrored()))
    }

    #[test]
    fn keeps_one_track_for_a_dancer_who_spins_while_moving() {
        // Every other frame shows the dancer's back while they cross the frame.
        let frames = (0..20_u8)
            .map(|step| {
                let pose = pose_at(0.3 + f32::from(step) * 0.05, 0.8);
                vec![if step % 2 == 1 { turned(&pose) } else { pose }]
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].pose_count(), 20);
    }

    #[test]
    fn a_spin_does_not_hand_the_dancer_to_a_neighbour_hidden_for_a_moment() {
        // The neighbour, a step to the dancer's left, is hidden when the dancer turns.
        let frames = (0..10_u8)
            .map(|step| {
                let dancer = pose_at(0.5, 0.8);
                let neighbour = pose_at(0.3, 0.8);
                if step == 5 {
                    vec![turned(&dancer)]
                } else {
                    vec![neighbour, dancer]
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2);
        assert_eq!(path(&tracks[0]), vec![30; 9]);
        assert_eq!(path(&tracks[1]), vec![50; 10]);
    }

    #[test]
    fn follows_the_better_of_two_duplicate_poses_with_a_single_track() {
        // The pose estimator finds the dancer twice in some frames, once with fewer keypoints.
        let ghost = |x: f32| {
            let pose = pose_at(x + 0.005, 0.8);
            Pose::from_fn(|landmark| {
                let keypoint = pose.keypoint(landmark);
                if landmark.index() < 9 {
                    keypoint
                } else {
                    Keypoint::new(keypoint.position(), Confidence::ZERO)
                }
            })
        };
        let frames = (0..20_u8)
            .map(|step| {
                let x = 0.5 + f32::from(step) * 0.01;
                if step % 3 == 0 {
                    vec![ghost(x), pose_at(x, 0.8)]
                } else {
                    vec![pose_at(x, 0.8)]
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 1, "{tracks:?}");
        assert_eq!(tracks[0].pose_count(), 20);
        assert!(
            tracks[0].poses().iter().all(|(_, pose)| pose
                .keypoint(body::Landmark::LeftAnkle)
                .confidence()
                > Confidence::ZERO),
            "the full pose is kept"
        );
    }

    #[test]
    fn keeps_the_track_of_a_person_who_disappears_briefly() {
        let mut frames: Vec<Vec<Pose>> = vec![vec![pose_at(0.5, 0.8)]; 30];
        for frame in &mut frames[10..25] {
            frame.clear();
        }
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 1, "1.5 s away is within the track memory");
        assert_eq!(tracks[0].pose_count(), 15);
        assert_eq!(tracks[0].pose_at(at(1500)), None);
    }

    #[test]
    fn starts_a_new_track_for_a_person_away_longer_than_the_track_memory() {
        let mut frames: Vec<Vec<Pose>> = vec![vec![pose_at(0.5, 0.8)]; 40];
        for frame in &mut frames[10..35] {
            frame.clear();
        }
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].last_seen(), at(900));
        assert_eq!(tracks[1].first_seen(), at(3500));
        assert_eq!(tracks[1].id(), TrackId::new(1));
    }

    #[test]
    fn a_shorter_track_memory_loses_people_sooner() {
        let mut tracker = tracker().with_memory(Duration::from_millis(300));
        assert_eq!(tracker.memory(), Duration::from_millis(300));
        tracker.track(at(0), vec![pose_at(0.5, 0.8)]).unwrap();
        tracker.track(at(300), vec![pose_at(0.5, 0.8)]).unwrap();
        tracker.track(at(700), vec![pose_at(0.5, 0.8)]).unwrap();
        let (_, tracks) = tracker.finish();
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].pose_count(), 2);
    }

    #[test]
    fn never_matches_a_far_away_person() {
        let frames = vec![vec![pose_at(0.2, 0.8)], vec![pose_at(1.5, 0.8)]];
        assert_eq!(track_frames(frames).len(), 2);
    }

    #[test]
    fn never_matches_a_person_of_a_very_different_size() {
        // A small figure appears right where the dancer was.
        let frames = vec![vec![pose_at(0.5, 0.9)], vec![pose_at(0.5, 0.2)]];
        assert_eq!(track_frames(frames).len(), 2);
    }

    #[test]
    fn matches_on_the_body_box_when_few_keypoints_are_shared() {
        // Only the left side, then only the right side, is reliable.
        let side = |left: bool| {
            Pose::from_fn(|landmark| {
                let reliable = landmark.index() == 0 || (landmark.index() % 2 == 1) == left;
                let pose = pose_at(0.5, 0.8);
                let keypoint = pose.keypoint(landmark);
                Keypoint::new(
                    keypoint.position(),
                    if reliable {
                        keypoint.confidence()
                    } else {
                        Confidence::ZERO
                    },
                )
            })
        };
        let tracks = track_frames(vec![vec![side(true)], vec![side(false)]]);
        assert_eq!(tracks.len(), 1);
    }

    #[test]
    fn ignores_people_without_a_body_size() {
        let faint = pose_with_confidence(0.5, 0.8, 0.1);
        let tracks = track_frames(vec![vec![faint.clone()], vec![faint]]);
        assert_eq!(tracks, Vec::new());
    }

    #[test]
    fn tracks_nobody_in_empty_frames_but_keeps_the_timeline() {
        let mut tracker = tracker();
        assert!(tracker.is_empty());
        tracker.track(at(0), Vec::new()).unwrap();
        tracker.track(at(100), Vec::new()).unwrap();
        assert!(!tracker.is_empty());
        let (timeline, tracks) = tracker.finish();
        assert_eq!(timeline, vec![at(0), at(100)]);
        assert_eq!(tracks, Vec::new());
    }

    #[test]
    fn rejects_frames_out_of_order_or_beyond_the_video() {
        let mut tracker = PersonTracker::new(video_of_secs(1), threshold());
        tracker.track(at(500), vec![pose_at(0.5, 0.8)]).unwrap();
        assert!(matches!(
            tracker.track(at(500), Vec::new()),
            Err(ChoreographyError::NotIncreasing { .. })
        ));
        assert!(matches!(
            tracker.track(at(1500), Vec::new()),
            Err(ChoreographyError::BeyondVideo { .. })
        ));
        let (timeline, tracks) = tracker.finish();
        assert_eq!(timeline, vec![at(500)]);
        assert_eq!(tracks.len(), 1);
    }

    #[test]
    fn numbers_tracks_in_the_order_people_appear() {
        let frames = vec![
            vec![pose_at(0.3, 0.8)],
            vec![pose_at(0.3, 0.8), pose_at(1.3, 0.8)],
        ];
        let tracks = track_frames(frames);
        assert_eq!(tracks[0].id(), TrackId::new(0));
        assert_eq!(tracks[0].first_seen(), at(0));
        assert_eq!(tracks[1].id(), TrackId::new(1));
        assert_eq!(tracks[1].first_seen(), at(100));
    }
}
