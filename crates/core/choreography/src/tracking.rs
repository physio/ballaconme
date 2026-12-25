//! Person tracking: following each person found in the sampled frames of a reference video
//! from one frame to the next.

use core::fmt;
use core::time::Duration;

use core::cmp::Ordering;

use body::{BodyBox, Confidence, Pose, Position};

use crate::assignment::optimal_assignment;
use crate::pose_distance::{Located, has_body_size, pose_distance};
use crate::{
    ChoreographyError, DuplicatePoses, MergedPoses, PersonTrack, Timestamp, TrackId, VideoInfo,
};

/// The body size ratio, larger over smaller, beyond which two poses are never the same person:
/// nobody doubles or triples in size from one frame to the next, a background figure is not the
/// dancer in front.
const MAX_SIZE_RATIO: f32 = 3.0;

/// How far ahead a track's motion is extrapolated at most. Beyond it, the person is expected
/// where they were last seen moving to, not further.
const MAX_PREDICTION: Duration = Duration::from_millis(500);

/// How much the newest movement counts in a track's velocity; the rest is the earlier velocity.
const VELOCITY_SMOOTHING: f32 = 0.5;

/// How much nearer to another track a person must be for a track not to take them: the **claim
/// ratio** (2 by default).
///
/// A person found within the match distance of a track is **claimed** by it when they lie at
/// least the claim ratio times nearer to it than to another track. Only the claiming track may
/// take them, even when it takes someone else in that frame: a pose that close to one person and
/// that far from another is the first person found twice or in part, not the second one moving
/// that far in a single step. Two people who cross are about as near to both tracks, and keep
/// their own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClaimRatio(f32);

/// Why a claim ratio is not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClaimRatioError(pub f32);

impl fmt::Display for ClaimRatioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a claim ratio must be a finite number of at least 1, not {}",
            self.0
        )
    }
}

impl std::error::Error for ClaimRatioError {}

impl ClaimRatio {
    /// The claim ratio used by default.
    pub const DEFAULT: Self = Self(2.0);

    /// The claim ratio `ratio`.
    ///
    /// # Errors
    ///
    /// Returns [`ClaimRatioError`] when `ratio` is below 1 or not finite.
    pub fn new(ratio: f32) -> Result<Self, ClaimRatioError> {
        if ratio.is_finite() && ratio >= 1.0 {
            Ok(Self(ratio))
        } else {
            Err(ClaimRatioError(ratio))
        }
    }

    /// The ratio.
    #[must_use]
    pub const fn value(self) -> f32 {
        self.0
    }

    /// Whether a person `distance` body sizes from a track may go to it, when the nearest track
    /// to them lies `nearest` body sizes away.
    #[must_use]
    pub fn allows(self, distance: f32, nearest: f32) -> bool {
        distance <= nearest * self.0
    }
}

impl Default for ClaimRatio {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// How long person tracking holds two tracks through ambiguous poses at most: the **hold limit**
/// (1.5 s by default).
///
/// An **ambiguous pose** lies between two tracks seen within the hold limit before it: its body
/// box holds the centres of both tracks' expected body boxes (their last ones, moved on at their
/// velocity), those two are apart (neither holds the other's centre), and it is a worse pose
/// than the last pose of each. It may be either person, or both merged into one: neither track
/// takes it. Both are **held**: they coast on their motion and take their own people again after
/// the stretch, when every match of the frame is made at once by optimal assignment. A track not
/// seen for longer than the hold limit is held no more: an ambiguous pose may go to it again.
/// Zero holds nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldLimit(Duration);

/// Why a hold limit is not valid: it is longer than [`HoldLimit::MAX`]. Holds the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldLimitError(pub Duration);

impl fmt::Display for HoldLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a hold limit must be at most {} s, not {} s",
            HoldLimit::MAX.as_secs_f32(),
            self.0.as_secs_f32()
        )
    }
}

impl std::error::Error for HoldLimitError {}

impl HoldLimit {
    /// The hold limit used by default.
    pub const DEFAULT: Self = Self(Duration::from_millis(1500));
    /// The longest hold limit: beyond the default track memory, a track held would already be
    /// closed.
    pub const MAX: Duration = PersonTracker::DEFAULT_MEMORY;

    /// The hold limit `limit`.
    ///
    /// # Errors
    ///
    /// Returns [`HoldLimitError`] when `limit` is longer than [`HoldLimit::MAX`].
    pub fn new(limit: Duration) -> Result<Self, HoldLimitError> {
        if limit <= Self::MAX {
            Ok(Self(limit))
        } else {
            Err(HoldLimitError(limit))
        }
    }

    /// The limit.
    #[must_use]
    pub const fn duration(self) -> Duration {
        self.0
    }
}

impl Default for HoldLimit {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Follows each person found in the sampled frames of a reference video from one frame to the
/// next, giving each a person track with a stable track id.
///
/// Duplicate poses of a frame, the same person found twice, are suppressed first: only the
/// better pose is tracked. Merged poses, one pose spread over two people seen just before, are
/// dropped: they are nobody. Ambiguous poses, between two tracks held within the hold limit, go
/// to neither (see [`HoldLimit`]). A person found in a frame is then matched to an open track by
/// pose distance from the track's last pose, moved on at the track's velocity: the mean distance
/// of the keypoints reliable in both poses, as they are or with left and right swapped (a
/// dancer who spins), in body sizes. A match must lie within the **match distance** (0.5 body
/// sizes by default, plus 1.5 body sizes per second since the track was last seen) and the body
/// sizes must not differ more than threefold, and no other track may claim the person (see
/// [`ClaimRatio`]). The matches of a frame are made at once by optimal assignment: as many as
/// possible, and of those the smallest total pose distance, each track and person at most once,
/// so that two tracks held together take their people back by position and size. The velocity
/// lets two people who cross keep their tracks. A person not matched starts a new track. A track
/// not seen for longer than the **track memory** (2 s by default) is closed: the person was
/// lost, and is a new track when found again; track stitching may join the two tracks later.
///
/// People without at least two reliable keypoints spanning a body size are not tracked.
#[derive(Debug, Clone)]
pub struct PersonTracker {
    threshold: Confidence,
    memory: Duration,
    match_distance: f32,
    match_distance_growth: f32,
    claim_ratio: ClaimRatio,
    merged_poses: MergedPoses,
    hold_limit: HoldLimit,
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

    /// How far the track is expected to have moved by `now`: its velocity over the time since
    /// it was last seen, at most [`MAX_PREDICTION`].
    fn shift(&self, now: Timestamp) -> (f32, f32) {
        let elapsed = now.offset().saturating_sub(self.last_seen().offset());
        let ahead = elapsed.min(MAX_PREDICTION).as_secs_f32();
        (self.velocity.0 * ahead, self.velocity.1 * ahead)
    }

    /// The centre of the body box where the track is expected at `now`.
    fn expected_centre(&self, now: Timestamp) -> Option<Position> {
        let centre = self.body_box.centre();
        let (dx, dy) = self.shift(now);
        Position::new(centre.x() + dx, centre.y() + dy).ok()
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
            claim_ratio: ClaimRatio::DEFAULT,
            merged_poses: MergedPoses::new(threshold),
            hold_limit: HoldLimit::DEFAULT,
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

    /// The same tracker, with a claim ratio of `claim_ratio`.
    #[must_use]
    pub const fn with_claim_ratio(mut self, claim_ratio: ClaimRatio) -> Self {
        self.claim_ratio = claim_ratio;
        self
    }

    /// The claim ratio.
    #[must_use]
    pub const fn claim_ratio(&self) -> ClaimRatio {
        self.claim_ratio
    }

    /// The same tracker, telling merged poses apart by `merged_poses`.
    #[must_use]
    pub const fn with_merged_poses(mut self, merged_poses: MergedPoses) -> Self {
        self.merged_poses = merged_poses;
        self
    }

    /// The same tracker, holding tracks through ambiguous poses for at most `hold_limit`.
    #[must_use]
    pub const fn with_hold_limit(mut self, hold_limit: HoldLimit) -> Self {
        self.hold_limit = hold_limit;
        self
    }

    /// The hold limit.
    #[must_use]
    pub const fn hold_limit(&self) -> HoldLimit {
        self.hold_limit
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

        let people = DuplicatePoses::new(self.threshold).suppress(people);
        let detections: Vec<Detection> = self
            .without_merged_poses(people, timestamp)
            .into_iter()
            .filter_map(|pose| {
                let body_box = BodyBox::of(&pose, self.threshold)?;
                has_body_size(body_box).then_some(Detection { pose, body_box })
            })
            .collect();
        let detections = self.without_ambiguous_poses(detections, timestamp);

        let mut distances: Vec<Vec<Option<f32>>> = self
            .open
            .iter()
            .map(|track| {
                detections
                    .iter()
                    .map(|detection| self.match_distance(track, detection, timestamp))
                    .collect()
            })
            .collect();
        for detection_index in 0..detections.len() {
            let nearest = distances
                .iter()
                .filter_map(|row| row[detection_index])
                .fold(f32::INFINITY, f32::min);
            for row in &mut distances {
                if row[detection_index]
                    .is_some_and(|distance| !self.claim_ratio.allows(distance, nearest))
                {
                    row[detection_index] = None;
                }
            }
        }
        let mut matches: Vec<Option<usize>> = vec![None; detections.len()];
        for (track_index, detection_index) in optimal_assignment(&distances).into_iter().enumerate()
        {
            if let Some(detection_index) = detection_index {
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

    /// A camera cut before the next frame: every person track ends, so that nobody is followed
    /// from one shot into the next, even when someone else stands where they stood.
    pub fn cut(&mut self) {
        self.closed
            .extend(self.open.drain(..).map(OpenTrack::close));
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

    /// `people`, found at `now`, without the merged poses of the other people found with them
    /// and the people last seen within the merge window.
    fn without_merged_poses(&self, people: Vec<Pose>, now: Timestamp) -> Vec<Pose> {
        let window = self.merged_poses.limits().window();
        let recent: Vec<&Pose> = self
            .open
            .iter()
            .filter(|track| now.offset().saturating_sub(track.last_seen().offset()) <= window)
            .map(OpenTrack::last_pose)
            .collect();
        let merged: Vec<bool> = (0..people.len())
            .map(|index| {
                let others: Vec<&Pose> = people
                    .iter()
                    .enumerate()
                    .filter(|&(other, _)| other != index)
                    .map(|(_, pose)| pose)
                    .chain(recent.iter().copied())
                    .collect();
                self.merged_poses.is_merged(&people[index], &others)
            })
            .collect();
        people
            .into_iter()
            .zip(merged)
            .filter_map(|(pose, merged)| (!merged).then_some(pose))
            .collect()
    }

    /// `detections`, found at `now`, without the ambiguous poses: those lying between two open
    /// tracks seen within the hold limit, which are then held.
    fn without_ambiguous_poses(
        &self,
        detections: Vec<Detection>,
        now: Timestamp,
    ) -> Vec<Detection> {
        let limit = self.hold_limit.duration();
        let quality = DuplicatePoses::new(self.threshold);
        let held: Vec<(&OpenTrack, Position)> = self
            .open
            .iter()
            .filter(|track| now.offset().saturating_sub(track.last_seen().offset()) <= limit)
            .filter_map(|track| Some((track, track.expected_centre(now)?)))
            .collect();
        detections
            .into_iter()
            .filter(|detection| {
                let between: Vec<&(&OpenTrack, Position)> = held
                    .iter()
                    .filter(|(track, centre)| {
                        detection.body_box.contains(*centre)
                            && quality.quality_order(&detection.pose, track.last_pose())
                                == Ordering::Less
                    })
                    .collect();
                let ambiguous = between
                    .iter()
                    .enumerate()
                    .any(|(index, (first, first_centre))| {
                        between[index + 1..].iter().any(|(second, second_centre)| {
                            !holds_when_centred(first.body_box, *first_centre, *second_centre)
                                && !holds_when_centred(
                                    second.body_box,
                                    *second_centre,
                                    *first_centre,
                                )
                        })
                    });
                !ambiguous
            })
            .collect()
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
        let normalized = pose_distance(
            Located::new(track.last_pose(), track.body_box),
            track.shift(now),
            Located::new(&detection.pose, detection.body_box),
            self.threshold,
        );
        let limit = self.match_distance + self.match_distance_growth * elapsed.as_secs_f32();
        (normalized <= limit).then_some(normalized)
    }
}

/// Whether `body_box`, moved so that its centre is `centre`, holds `point`.
fn holds_when_centred(body_box: BodyBox, centre: Position, point: Position) -> bool {
    let (dx, dy) = (
        centre.x() - body_box.centre().x(),
        centre.y() - body_box.centre().y(),
    );
    Position::new(point.x() - dx, point.y() - dy).is_ok_and(|point| body_box.contains(point))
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
    use crate::MergedPoseLimits;
    use crate::test_support::{
        merged_pose, pose_at, pose_with_confidence, threshold, video_of_secs, weak_copy,
    };
    use body::Keypoint;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn tracker() -> PersonTracker {
        PersonTracker::new(video_of_secs(60), threshold())
    }

    /// Tracks `frames`, one every 100 ms, and returns the tracks.
    fn track_frames(frames: Vec<Vec<Pose>>) -> Vec<PersonTrack> {
        track_frames_with(tracker(), frames)
    }

    /// Tracks `frames` with `tracker`, one every 100 ms, and returns the tracks.
    fn track_frames_with(mut tracker: PersonTracker, frames: Vec<Vec<Pose>>) -> Vec<PersonTrack> {
        for (index, people) in (0_u64..).zip(frames) {
            tracker.track(at(index * 100), people).unwrap();
        }
        tracker.finish().1
    }

    /// The track that has a pose at `millis` whose body box is centred at `x` (in hundredths).
    #[expect(clippy::cast_possible_truncation, reason = "small test values")]
    fn track_at(tracks: &[PersonTrack], millis: u64, x: i32) -> TrackId {
        tracks
            .iter()
            .find(|track| {
                track.pose_at(at(millis)).is_some_and(|pose| {
                    let centre = BodyBox::of(pose, threshold()).unwrap().centre().x();
                    (centre * 100.0).round() as i32 == x
                })
            })
            .map(PersonTrack::id)
            .unwrap()
    }

    /// Two dancers, 0.8 tall, standing at 0.55 and 1.15 for 2 s, close together: in frame 10
    /// the one on the right is not found, and a copy of the one on the left is found beside
    /// her, 0.13 to her right and less sure, as the pose estimator sometimes reports.
    fn dancers_close_together() -> Vec<Vec<Pose>> {
        (0..20)
            .map(|step| {
                let (left, right) = (pose_at(0.55, 0.8), pose_at(1.15, 0.8));
                if step == 10 {
                    vec![left, pose_with_confidence(0.68, 0.8, 0.6)]
                } else {
                    vec![left, right]
                }
            })
            .collect()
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
    fn ends_every_track_at_a_camera_cut() {
        let mut tracker = tracker();
        for index in 0..10 {
            if index == 5 {
                tracker.cut();
            }
            // Two people who stand still: a cut, then two other people in their places.
            tracker
                .track(at(index * 100), vec![pose_at(0.5, 0.8), pose_at(1.2, 0.8)])
                .unwrap();
        }
        let tracks = tracker.finish().1;
        assert_eq!(tracks.len(), 4);
        assert!(tracks.iter().all(|track| track.pose_count() == 5));
        assert_eq!(tracks[2].first_seen(), at(500));
        assert_eq!(tracks[3].first_seen(), at(500));
        assert_eq!(tracks[0].last_seen(), at(400));
    }

    #[test]
    fn a_camera_cut_before_anyone_is_seen_changes_nothing() {
        let mut tracker = tracker();
        tracker.cut();
        assert!(tracker.is_empty());
        tracker.track(at(0), vec![pose_at(0.5, 0.8)]).unwrap();
        tracker.cut();
        tracker.cut();
        tracker.track(at(100), Vec::new()).unwrap();
        let (timeline, tracks) = tracker.finish();
        assert_eq!(timeline, vec![at(0), at(100)]);
        assert_eq!(tracks.len(), 1);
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
    fn a_track_never_jumps_to_a_copy_of_the_dancer_beside_it() {
        let tracks = track_frames(dancers_close_together());
        let left = track_at(&tracks, 0, 55);
        let right = track_at(&tracks, 0, 115);
        assert_eq!(
            track_at(&tracks, 1100, 115),
            right,
            "the right dancer keeps her track"
        );
        let ghost = track_at(&tracks, 1000, 68);
        assert_ne!(
            ghost, right,
            "the copy is claimed by the left dancer's track"
        );
        assert_ne!(ghost, left);
        let right_track = tracks.iter().find(|track| track.id() == right).unwrap();
        assert_eq!(right_track.pose_count(), 19);
        assert_eq!(right_track.pose_at(at(1000)), None);
        assert_eq!(
            tracks.len(),
            3,
            "the copy is a track of its own: {tracks:?}"
        );
    }

    #[test]
    fn without_a_claim_a_track_would_jump_to_the_copy() {
        // What happened before the claim ratio: the copy, the only person left, went to the
        // track of the dancer on the right, half a frame away.
        let unclaimed = tracker().with_claim_ratio(ClaimRatio::new(f32::MAX).unwrap());
        let tracks = track_frames_with(unclaimed, dancers_close_together());
        let right = track_at(&tracks, 0, 115);
        assert_eq!(track_at(&tracks, 1000, 68), right);
    }

    #[test]
    fn a_track_takes_a_person_nearer_to_it_than_the_claim_ratio_allows_another() {
        // Lost for a moment and found again at the same place, beside someone: the dancer is
        // still nearer to her own track than half as near to the other.
        let frames = (0..10)
            .map(|step| {
                let (left, right) = (pose_at(0.5, 0.8), pose_at(0.9, 0.8));
                if step == 5 {
                    vec![right]
                } else {
                    vec![left, right]
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2);
        assert_eq!(path(&tracks[0]), vec![50; 9]);
        assert_eq!(path(&tracks[1]), vec![90; 10]);
    }

    #[test]
    fn validates_the_claim_ratio() {
        assert_eq!(ClaimRatio::default(), ClaimRatio::DEFAULT);
        assert_eq!(ClaimRatio::DEFAULT.value(), 2.0);
        assert_eq!(tracker().claim_ratio(), ClaimRatio::DEFAULT);
        assert_eq!(ClaimRatio::new(1.0).unwrap().value(), 1.0);
        for ratio in [0.99, -2.0, f32::NAN, f32::INFINITY] {
            assert!(matches!(ClaimRatio::new(ratio), Err(ClaimRatioError(_))));
        }
        assert!(ClaimRatioError(0.5).to_string().contains("0.5"));
        let ratio = ClaimRatio::DEFAULT;
        assert!(ratio.allows(0.4, 0.2), "exactly twice as far");
        assert!(!ratio.allows(0.41, 0.2));
        assert!(ratio.allows(0.0, 0.0));
        assert!(!ratio.allows(0.1, 0.0), "a person exactly on another track");
    }

    #[test]
    fn drops_a_merged_pose_spanning_two_dancers() {
        // In frames 5 and 6 the estimator finds only one pose spread over both dancers, then
        // in frame 7 the one on the right alone.
        let frames = (0..12)
            .map(|step| match step {
                5 | 6 => vec![merged_pose(0.5, 1.1, 0.6)],
                7 => vec![pose_at(1.1, 0.8)],
                _ => vec![pose_at(0.5, 0.8), pose_at(1.1, 0.8)],
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2, "{tracks:?}");
        assert_eq!(
            path(&tracks[0]),
            vec![50; 9],
            "no merged pose, nowhere between"
        );
        assert_eq!(path(&tracks[1]), vec![110; 10]);
    }

    #[test]
    fn drops_a_merged_pose_found_with_one_of_the_dancers() {
        let frames = (0..10)
            .map(|step| {
                if step == 5 {
                    vec![merged_pose(0.5, 1.1, 0.6), pose_at(1.1, 0.8)]
                } else {
                    vec![pose_at(0.5, 0.8), pose_at(1.1, 0.8)]
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2, "{tracks:?}");
        assert_eq!(path(&tracks[0]), vec![50; 9]);
        assert_eq!(path(&tracks[1]), vec![110; 10]);
    }

    #[test]
    fn tracks_a_wide_pose_that_is_not_merged() {
        // Merged pose limits that never find one, and no hold: the pose goes to the left dancer.
        let never = MergedPoseLimits::new(Duration::ZERO, f32::MAX).unwrap();
        let tracker = tracker()
            .with_merged_poses(MergedPoses::new(threshold()).with_limits(never))
            .with_hold_limit(HoldLimit::new(Duration::ZERO).unwrap());
        let frames = (0..10)
            .map(|step| {
                if step == 5 {
                    vec![merged_pose(0.5, 1.1, 0.6), pose_at(1.1, 0.8)]
                } else {
                    vec![pose_at(0.5, 0.8), pose_at(1.1, 0.8)]
                }
            })
            .collect();
        let tracks = track_frames_with(tracker, frames);
        assert_eq!(tracks[0].pose_count(), 10);
    }

    #[test]
    fn keeps_two_dancers_side_by_side_apart_even_when_one_is_seen_worse() {
        // Shoulder to shoulder, the one on the right found with only her upper body and knees.
        let frames = (0..10)
            .map(|_| vec![pose_at(0.5, 0.8), weak_copy(0.69)])
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2);
        assert_eq!(tracks[0].pose_count(), 10);
        assert_eq!(tracks[1].pose_count(), 10);
    }

    #[test]
    fn suppresses_a_weak_copy_beside_the_dancer() {
        let frames = (0..10)
            .map(|_| vec![weak_copy(0.5), pose_at(0.5, 0.8)])
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].poses()[0].1, pose_at(0.5, 0.8));
    }

    /// Two dancers, 0.8 tall, standing close together at 0.5 and 0.7: in frames 10 to 17 the
    /// estimator finds only one pose spread over both, not wide enough to be a merged pose.
    fn merged_stretch(frames: usize, stretch: core::ops::Range<usize>) -> Vec<Vec<Pose>> {
        (0..frames)
            .map(|step| {
                if stretch.contains(&step) {
                    vec![merged_pose(0.5, 0.7, 0.6)]
                } else {
                    vec![pose_at(0.5, 0.8), pose_at(0.7, 0.8)]
                }
            })
            .collect()
    }

    #[test]
    fn holds_both_tracks_through_a_stretch_of_ambiguous_poses() {
        let tracks = track_frames(merged_stretch(25, 10..18));
        assert_eq!(tracks.len(), 2, "{tracks:?}");
        assert_eq!(path(&tracks[0]), vec![50; 17], "the left dancer throughout");
        assert_eq!(
            path(&tracks[1]),
            vec![70; 17],
            "the right dancer throughout"
        );
        assert!(
            tracks.iter().all(|track| track.pose_at(at(1000)).is_none()),
            "neither takes the pose spread over both"
        );
    }

    #[test]
    fn without_a_hold_a_track_follows_the_pose_spread_over_both() {
        let unheld = tracker().with_hold_limit(HoldLimit::new(Duration::ZERO).unwrap());
        let tracks = track_frames_with(unheld, merged_stretch(25, 10..18));
        assert!(
            tracks.iter().any(|track| track.pose_at(at(1000)).is_some()),
            "{tracks:?}"
        );
    }

    #[test]
    fn takes_the_dancers_back_by_position_after_an_ambiguous_stretch() {
        // While only the pose spread over both is found, both dancers move a step to the left:
        // the left one's track is nearer to where the right one is found again than to its own
        // dancer, but taking her would leave the right one's track without anyone.
        let frames = (0..25)
            .map(|step| match step {
                0..10 => vec![pose_at(0.5, 0.8), pose_at(0.75, 0.8)],
                10..18 => vec![merged_pose(0.45, 0.7, 0.6)],
                _ => vec![pose_at(0.6, 0.8), pose_at(0.35, 0.8)],
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2, "{tracks:?}");
        let left: Vec<i32> = [vec![50; 10], vec![35; 7]].concat();
        let right: Vec<i32> = [vec![75; 10], vec![60; 7]].concat();
        assert_eq!(path(&tracks[0]), left);
        assert_eq!(path(&tracks[1]), right);
    }

    #[test]
    fn dancers_who_really_change_sides_keep_their_tracks_through_ambiguous_poses() {
        // Walking towards each other at one height: before and after they cross, while still
        // apart, only a pose spread over both is found; where they cross, only the one in front.
        let frames: Vec<Vec<Pose>> = (0..13_u8)
            .map(|index| {
                let step = f32::from(index);
                let (rightwards, leftwards) = (0.3 + step * 0.05, 0.9 - step * 0.05);
                match index {
                    4 | 8 => vec![merged_pose(
                        rightwards.min(leftwards),
                        rightwards.max(leftwards),
                        0.6,
                    )],
                    6 => vec![pose_at(rightwards, 0.8)],
                    _ => vec![pose_at(leftwards, 0.8), pose_at(rightwards, 0.8)],
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2, "{tracks:?}");
        let rightwards = track_at(&tracks, 0, 30);
        let leftwards = track_at(&tracks, 0, 90);
        assert_eq!(track_at(&tracks, 1200, 90), rightwards);
        assert_eq!(track_at(&tracks, 1200, 30), leftwards);
        assert!(tracks.iter().all(|track| track.pose_at(at(400)).is_none()));
        assert!(tracks.iter().all(|track| track.pose_at(at(800)).is_none()));
    }

    #[test]
    fn a_worse_pose_of_one_dancer_beside_another_is_not_ambiguous() {
        // The one on the right is found less surely now and then: her body box holds only her
        // own centre.
        let frames = (0..10)
            .map(|step| {
                let right = if step % 2 == 0 {
                    pose_with_confidence(0.7, 0.8, 0.6)
                } else {
                    pose_at(0.7, 0.8)
                };
                vec![pose_at(0.5, 0.8), right]
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2);
        assert_eq!(path(&tracks[0]), vec![50; 10]);
        assert_eq!(path(&tracks[1]), vec![70; 10]);
    }

    #[test]
    fn holds_tracks_no_longer_than_the_hold_limit() {
        // Only the pose spread over both for 2 s: from 1.5 s after the dancers were last seen,
        // a track takes it again.
        let tracks = track_frames(merged_stretch(30, 10..30));
        let taken = |millis: u64| {
            tracks
                .iter()
                .any(|track| track.pose_at(at(millis)).is_some())
        };
        assert!(!taken(1000));
        assert!(!taken(2400), "1.5 s after the dancers were last seen");
        assert!(taken(2500), "1.6 s after: {tracks:?}");
    }

    #[test]
    fn validates_the_hold_limit() {
        assert_eq!(HoldLimit::default(), HoldLimit::DEFAULT);
        assert_eq!(HoldLimit::DEFAULT.duration(), Duration::from_millis(1500));
        assert_eq!(tracker().hold_limit(), HoldLimit::DEFAULT);
        assert_eq!(
            HoldLimit::new(Duration::ZERO).unwrap().duration(),
            Duration::ZERO
        );
        assert_eq!(
            HoldLimit::new(HoldLimit::MAX).unwrap().duration(),
            HoldLimit::MAX
        );
        let too_long = HoldLimit::MAX + Duration::from_millis(1);
        assert_eq!(HoldLimit::new(too_long), Err(HoldLimitError(too_long)));
        assert!(HoldLimitError(too_long).to_string().contains("2.001"));
        let short = HoldLimit::new(Duration::from_millis(300)).unwrap();
        assert_eq!(tracker().with_hold_limit(short).hold_limit(), short);
    }

    #[test]
    fn keeps_the_tracks_of_two_dancers_of_one_size_who_cross() {
        // Walking towards each other at one height; where they cross, they cover each other
        // and only the one in front is found.
        let frames: Vec<Vec<Pose>> = (0..13_u8)
            .map(|step| {
                let step = f32::from(step);
                let rightwards = pose_at(0.3 + step * 0.05, 0.8);
                let leftwards = pose_at(0.9 - step * 0.05, 0.8);
                if (step - 6.0).abs() < f32::EPSILON {
                    vec![rightwards]
                } else {
                    vec![leftwards, rightwards]
                }
            })
            .collect();
        let tracks = track_frames(frames);
        assert_eq!(tracks.len(), 2, "{tracks:?}");
        let rightwards = track_at(&tracks, 0, 30);
        let leftwards = track_at(&tracks, 0, 90);
        assert_eq!(track_at(&tracks, 1200, 90), rightwards);
        assert_eq!(track_at(&tracks, 1200, 30), leftwards);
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
