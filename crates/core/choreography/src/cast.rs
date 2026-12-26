//! The cast of a reference video: the person tracks of its candidates, the reference dancer
//! chosen among them, how the players copy them, and what the choreography library shows of it.

use core::fmt;
use core::time::Duration;

use body::Pose;

use crate::choreography::ChoreographyBuilder;
use crate::{
    CameraCuts, CandidateJoin, Choreography, ChoreographyError, ClothingSignature, DancerLineup,
    ExtractionTime, FrameRate, LastDanced, PoseSample, ReferenceMirroring, Timestamp, VideoInfo,
    VideoTitle,
};

/// Identifies a person track within the cast of one reference video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrackId(u32);

impl TrackId {
    /// The track id with the number `value`.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// The number of the track id.
    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl fmt::Display for TrackId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

/// Why person tracks do not make a valid cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastError {
    /// The sampled timestamps do not strictly increase, or lie beyond the end of the video.
    Timeline(ChoreographyError),
    /// A person track has no pose.
    EmptyTrack(TrackId),
    /// The poses of a person track do not come in strictly increasing timestamp order.
    TrackNotIncreasing(TrackId),
    /// A pose of a person track lies at a timestamp that was not sampled.
    OffTimeline {
        /// The track.
        track: TrackId,
        /// The timestamp of the pose.
        timestamp: Timestamp,
    },
    /// Two person tracks have the same track id.
    DuplicateTrack(TrackId),
    /// The cast has no candidate: nobody could be the reference dancer.
    NoCandidate,
    /// No candidate has this track id.
    UnknownCandidate(TrackId),
    /// The candidate with this track id is not its parts taken together, as a candidate join
    /// says it is.
    JoinMismatch(TrackId),
}

impl fmt::Display for CastError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeline(error) => write!(f, "{error}"),
            Self::EmptyTrack(track) => write!(f, "the person track {track} has no pose"),
            Self::TrackNotIncreasing(track) => write!(
                f,
                "the poses of the person track {track} must strictly increase in time"
            ),
            Self::OffTimeline { track, timestamp } => write!(
                f,
                "the person track {track} has a pose at {:?}, which was not sampled",
                timestamp.offset()
            ),
            Self::DuplicateTrack(track) => write!(f, "two person tracks are called {track}"),
            Self::NoCandidate => write!(f, "nobody could be the reference dancer"),
            Self::UnknownCandidate(track) => write!(f, "no candidate is called {track}"),
            Self::JoinMismatch(track) => write!(
                f,
                "the candidate {track} is not the parts the teacher joined into it"
            ),
        }
    }
}

impl std::error::Error for CastError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Timeline(error) => Some(error),
            _ => None,
        }
    }
}

/// The poses of one person, followed across the sampled frames of a reference video, under a
/// stable track id.
///
/// It holds the poses of the frames the person was found in, in timestamp order; a sampled
/// frame between them without a pose is a gap. Invariants, checked on construction: at least
/// one pose, and strictly increasing timestamps.
#[derive(Debug, Clone, PartialEq)]
pub struct PersonTrack {
    id: TrackId,
    poses: Vec<(Timestamp, Pose)>,
}

impl PersonTrack {
    /// The track `id`, with `poses` in timestamp order.
    ///
    /// # Errors
    ///
    /// Returns [`CastError::EmptyTrack`] without poses, and
    /// [`CastError::TrackNotIncreasing`] when the timestamps do not strictly increase.
    pub fn new(id: TrackId, poses: Vec<(Timestamp, Pose)>) -> Result<Self, CastError> {
        if poses.is_empty() {
            return Err(CastError::EmptyTrack(id));
        }
        if poses.windows(2).any(|pair| pair[1].0 <= pair[0].0) {
            return Err(CastError::TrackNotIncreasing(id));
        }
        Ok(Self { id, poses })
    }

    /// The track id.
    #[must_use]
    pub const fn id(&self) -> TrackId {
        self.id
    }

    /// The poses with their timestamps, in timestamp order. Never empty.
    #[must_use]
    pub fn poses(&self) -> &[(Timestamp, Pose)] {
        &self.poses
    }

    /// How many sampled frames the person was found in. At least one.
    #[must_use]
    pub fn pose_count(&self) -> usize {
        self.poses.len()
    }

    /// The pose at `timestamp`, or `None` when the person was not found in that frame.
    #[must_use]
    pub fn pose_at(&self, timestamp: Timestamp) -> Option<&Pose> {
        self.poses
            .binary_search_by_key(&timestamp, |(at, _)| *at)
            .ok()
            .map(|index| &self.poses[index].1)
    }

    /// The timestamp of the first pose.
    #[must_use]
    pub fn first_seen(&self) -> Timestamp {
        self.poses[0].0
    }

    /// The timestamp of the last pose.
    #[must_use]
    pub fn last_seen(&self) -> Timestamp {
        self.poses[self.poses.len() - 1].0
    }

    /// How long the person is on screen, when frames are sampled at `sampling_rate`: one
    /// sampling interval per pose.
    #[must_use]
    pub fn screen_time(&self, sampling_rate: FrameRate) -> Duration {
        let count = u32::try_from(self.poses.len()).unwrap_or(u32::MAX);
        sampling_rate.frame_interval().saturating_mul(count)
    }

    /// Up to `count` poses spread evenly over the track, in timestamp order: the middle pose of
    /// each of `count` equal parts. All poses when there are no more than `count`.
    #[must_use]
    pub fn representative_poses(&self, count: usize) -> Vec<&Pose> {
        let total = self.poses.len();
        if count >= total {
            return self.poses.iter().map(|(_, pose)| pose).collect();
        }
        (0..count)
            .map(|part| &self.poses[(2 * part + 1) * total / (2 * count)].1)
            .collect()
    }
}

/// The cast of a reference video: the person tracks of the candidates, ranked best first, the
/// timeline of sampled timestamps they lie on, the reference dancer chosen among them, and the
/// reference mirroring. It also holds, when known, the video title and the extraction time,
/// which the choreography library shows, and the candidate joins, the teacher's and the
/// automatic ones: which candidates are parts of one person, with the parts as they were. Casts
/// extracted since camera cuts are detected also hold the camera cuts, the clothing signature of
/// each person track (each candidate that joins nothing, and each part), and the tracks the
/// teacher keeps apart.
///
/// It is what choreography extraction produces and what the choreography store keeps, so that
/// choosing another reference dancer never needs the video again, and the teacher's choices
/// hold for every round of the video. The choreography is derived from the reference dancer's
/// track.
///
/// Invariants, checked on construction:
/// - timestamps strictly increase and lie within the video duration;
/// - every pose of every track lies on the timeline;
/// - there is at least one candidate, and track ids are distinct;
/// - the reference dancer is one of the candidates, and so is every player's dancer of the
///   dancer line-up, if there is one;
/// - each candidate join names a candidate, which is its parts taken together; no other
///   candidate, nor any part of another join, has the track id of one of its parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Cast {
    video: VideoInfo,
    sampling_rate: FrameRate,
    timeline: Vec<Timestamp>,
    candidates: Vec<PersonTrack>,
    reference_dancer: TrackId,
    reference_mirroring: ReferenceMirroring,
    video_title: Option<VideoTitle>,
    extraction_time: Option<ExtractionTime>,
    last_danced: Option<LastDanced>,
    joins: Vec<CandidateJoin>,
    dancer_lineup: Option<DancerLineup>,
    camera_cuts: CameraCuts,
    clothing_signatures: Vec<(TrackId, ClothingSignature)>,
    kept_apart: Vec<(TrackId, TrackId)>,
}

impl Cast {
    /// The cast of `video`, sampled at `sampling_rate` at the timestamps of `timeline`, with
    /// `candidates` ranked best first. The best candidate is the reference dancer, and the
    /// reference mirroring is the default one.
    ///
    /// # Errors
    ///
    /// Returns a [`CastError`] when an invariant does not hold.
    pub fn new(
        video: VideoInfo,
        sampling_rate: FrameRate,
        timeline: Vec<Timestamp>,
        candidates: Vec<PersonTrack>,
    ) -> Result<Self, CastError> {
        let proposed = candidates
            .first()
            .map(PersonTrack::id)
            .ok_or(CastError::NoCandidate)?;
        Self::with_reference_dancer(video, sampling_rate, timeline, candidates, proposed)
    }

    /// As [`new`](Self::new), with the candidate `reference_dancer` chosen as the reference
    /// dancer.
    ///
    /// # Errors
    ///
    /// Returns a [`CastError`] when an invariant does not hold, and
    /// [`CastError::UnknownCandidate`] when no candidate is `reference_dancer`.
    pub fn with_reference_dancer(
        video: VideoInfo,
        sampling_rate: FrameRate,
        timeline: Vec<Timestamp>,
        candidates: Vec<PersonTrack>,
        reference_dancer: TrackId,
    ) -> Result<Self, CastError> {
        let mut builder = ChoreographyBuilder::new(video, sampling_rate);
        for &timestamp in &timeline {
            builder
                .push(PoseSample::gap(timestamp))
                .map_err(CastError::Timeline)?;
        }
        if candidates.is_empty() {
            return Err(CastError::NoCandidate);
        }
        for (index, track) in candidates.iter().enumerate() {
            if candidates[..index]
                .iter()
                .any(|other| other.id() == track.id())
            {
                return Err(CastError::DuplicateTrack(track.id()));
            }
            if let Some(&(timestamp, _)) = track
                .poses()
                .iter()
                .find(|(timestamp, _)| timeline.binary_search(timestamp).is_err())
            {
                return Err(CastError::OffTimeline {
                    track: track.id(),
                    timestamp,
                });
            }
        }
        let mut cast = Self {
            video,
            sampling_rate,
            timeline,
            candidates,
            reference_dancer,
            reference_mirroring: ReferenceMirroring::default(),
            video_title: None,
            extraction_time: None,
            last_danced: None,
            joins: Vec::new(),
            dancer_lineup: None,
            camera_cuts: CameraCuts::none(),
            clothing_signatures: Vec::new(),
            kept_apart: Vec::new(),
        };
        cast.choose_reference_dancer(reference_dancer)?;
        Ok(cast)
    }

    /// What is known about the reference video: its duration and native frame rate.
    #[must_use]
    pub const fn video(&self) -> VideoInfo {
        self.video
    }

    /// How often frames were sampled from the reference video.
    #[must_use]
    pub const fn sampling_rate(&self) -> FrameRate {
        self.sampling_rate
    }

    /// Every sampled timestamp, in increasing order.
    #[must_use]
    pub fn timeline(&self) -> &[Timestamp] {
        &self.timeline
    }

    /// The candidates, ranked best first. Never empty.
    #[must_use]
    pub fn candidates(&self) -> &[PersonTrack] {
        &self.candidates
    }

    /// The candidate proposed as the reference dancer: the best ranked.
    #[must_use]
    pub fn proposed(&self) -> &PersonTrack {
        &self.candidates[0]
    }

    /// The candidate called `id`, if any.
    #[must_use]
    pub fn candidate(&self, id: TrackId) -> Option<&PersonTrack> {
        self.candidates.iter().find(|track| track.id() == id)
    }

    /// The track id of the reference dancer.
    #[must_use]
    pub const fn reference_dancer(&self) -> TrackId {
        self.reference_dancer
    }

    /// Chooses the candidate `id` as the reference dancer.
    ///
    /// # Errors
    ///
    /// Returns [`CastError::UnknownCandidate`], and leaves the choice as it was, when no
    /// candidate is called `id`.
    pub fn choose_reference_dancer(&mut self, id: TrackId) -> Result<(), CastError> {
        if self.candidate(id).is_none() {
            return Err(CastError::UnknownCandidate(id));
        }
        self.reference_dancer = id;
        Ok(())
    }

    /// The same cast with `reference_mirroring`, as the teacher chose it.
    #[must_use]
    pub fn with_reference_mirroring(self, reference_mirroring: ReferenceMirroring) -> Self {
        Self {
            reference_mirroring,
            ..self
        }
    }

    /// Whether the players copy the reference dancer as they are or like a mirror.
    #[must_use]
    pub const fn reference_mirroring(&self) -> ReferenceMirroring {
        self.reference_mirroring
    }

    /// Chooses how the players copy the reference dancer. Any reference mirroring may be
    /// chosen; the reference dancer and the choreography stay as they are.
    pub const fn choose_reference_mirroring(&mut self, reference_mirroring: ReferenceMirroring) {
        self.reference_mirroring = reference_mirroring;
    }

    /// The same cast with the dancer line-up `dancer_lineup`, or without one, every player
    /// following the reference dancer, when it is `None`.
    ///
    /// # Errors
    ///
    /// Returns [`CastError::UnknownCandidate`], and changes nothing, when a player's dancer is
    /// no candidate.
    pub fn with_dancer_lineup(
        mut self,
        dancer_lineup: Option<DancerLineup>,
    ) -> Result<Self, CastError> {
        self.choose_dancer_lineup(dancer_lineup)?;
        Ok(self)
    }

    /// The teacher's dancer line-up: the candidate each player follows, from player 1 (one and
    /// the same for everyone when the teacher chose that everyone follows the same dancer), or
    /// `None` when every player follows the reference dancer, nothing having been chosen.
    #[must_use]
    pub const fn dancer_lineup(&self) -> Option<&DancerLineup> {
        self.dancer_lineup.as_ref()
    }

    /// Chooses the dancer line-up, or none (`None`): every player then follows the reference
    /// dancer. The reference dancer and the choreography stay as they are.
    ///
    /// # Errors
    ///
    /// Returns [`CastError::UnknownCandidate`], and leaves the line-up as it was, when a
    /// player's dancer is no candidate.
    pub fn choose_dancer_lineup(
        &mut self,
        dancer_lineup: Option<DancerLineup>,
    ) -> Result<(), CastError> {
        if let Some(&unknown) = dancer_lineup
            .iter()
            .flat_map(DancerLineup::dancers)
            .find(|&&id| self.candidate(id).is_none())
        {
            return Err(CastError::UnknownCandidate(unknown));
        }
        self.dancer_lineup = dancer_lineup;
        Ok(())
    }

    /// The player's dancer of the player at `index`, from 0 for player 1: their dancer in the
    /// dancer line-up, or the reference dancer without a line-up or past it.
    #[must_use]
    pub fn player_dancer(&self, index: usize) -> TrackId {
        self.dancer_lineup
            .as_ref()
            .and_then(|lineup| lineup.dancer_of(index))
            .unwrap_or(self.reference_dancer)
    }

    /// The same cast with `lineup`, a dancer line-up of an earlier version of it, followed to
    /// its candidates: each player's dancer goes to the candidate the track `follow` gives for
    /// it is now (itself, or the joined candidate it is a part of), and to the reference dancer
    /// when there is none. Without `lineup`, the cast has no line-up.
    #[must_use]
    pub(crate) fn with_lineup_followed(
        mut self,
        lineup: Option<&DancerLineup>,
        follow: impl Fn(TrackId) -> Option<TrackId>,
    ) -> Self {
        self.dancer_lineup = lineup.map(|lineup| {
            lineup.followed(|id| {
                follow(id)
                    .and_then(|id| self.candidate_with(id))
                    .unwrap_or(self.reference_dancer)
            })
        });
        self
    }

    /// The same cast with `video_title`, or without a title when it is `None`.
    #[must_use]
    pub fn with_video_title(self, video_title: Option<VideoTitle>) -> Self {
        Self {
            video_title,
            ..self
        }
    }

    /// The title of the reference video, as its video source reported it, when known.
    #[must_use]
    pub const fn video_title(&self) -> Option<&VideoTitle> {
        self.video_title.as_ref()
    }

    /// The same cast with `extraction_time`, or without one when it is `None`.
    #[must_use]
    pub fn with_extraction_time(self, extraction_time: Option<ExtractionTime>) -> Self {
        Self {
            extraction_time,
            ..self
        }
    }

    /// When the choreography extraction of the cast finished, when known.
    #[must_use]
    pub const fn extraction_time(&self) -> Option<ExtractionTime> {
        self.extraction_time
    }

    /// The same cast with `last_danced`, or never danced when it is `None`.
    #[must_use]
    pub fn with_last_danced(self, last_danced: Option<LastDanced>) -> Self {
        Self {
            last_danced,
            ..self
        }
    }

    /// Records that a round of the video started `at`: it is now when the video was last
    /// danced, even if the clock went back since the last round.
    pub const fn mark_danced(&mut self, at: LastDanced) {
        self.last_danced = Some(at);
    }

    /// When the video was last danced, or `None` when it never was since the cast was kept
    /// with this date.
    #[must_use]
    pub const fn last_danced(&self) -> Option<LastDanced> {
        self.last_danced
    }

    /// The same cast with the candidate joins `joins`, replacing any it had: each names the
    /// joined candidate that its parts are taken together into.
    ///
    /// # Errors
    ///
    /// Returns, and changes nothing:
    /// - [`CastError::UnknownCandidate`] when no candidate has the track id of a join;
    /// - [`CastError::DuplicateTrack`] when a part of a join has the track id of another
    ///   candidate, or of a part of another join;
    /// - [`CastError::JoinMismatch`] when a joined candidate is not its parts taken together:
    ///   a pose where no part has one, a part's pose missing, or a pose none of the parts has.
    pub fn with_joins(self, mut joins: Vec<CandidateJoin>) -> Result<Self, CastError> {
        joins.sort_by_key(CandidateJoin::id);
        let mut part_ids: Vec<TrackId> = Vec::new();
        for join in &joins {
            let joined = self
                .candidate(join.id())
                .ok_or(CastError::UnknownCandidate(join.id()))?;
            for id in join.part_ids() {
                if part_ids.contains(&id) || (id != join.id() && self.candidate(id).is_some()) {
                    return Err(CastError::DuplicateTrack(id));
                }
                part_ids.push(id);
            }
            if !join.is_taken_together_as(joined) {
                return Err(CastError::JoinMismatch(join.id()));
            }
        }
        let kept_apart = self.kept_apart.clone();
        Ok(Self { joins, ..self }.with_kept_apart(kept_apart))
    }

    /// The candidate joins, the teacher's and the automatic ones, in track id order: which
    /// candidates are several parts of one person, taken together.
    #[must_use]
    pub fn joins(&self) -> &[CandidateJoin] {
        &self.joins
    }

    /// The candidate join that made the candidate `id`, or `None` when that candidate joins
    /// nothing, or there is no such candidate.
    #[must_use]
    pub fn join_of(&self, id: TrackId) -> Option<&CandidateJoin> {
        self.joins.iter().find(|join| join.id() == id)
    }

    /// The candidate that the track `id` is now: `id` itself for a candidate, the joined
    /// candidate for a part of a candidate join, or `None` when it is neither.
    #[must_use]
    pub fn candidate_with(&self, id: TrackId) -> Option<TrackId> {
        if let Some(join) = self.joins.iter().find(|join| join.contains(id)) {
            return Some(join.id());
        }
        self.candidate(id).map(PersonTrack::id)
    }

    /// The person tracks as they were before the teacher joined any: every candidate that
    /// joins nothing, and the parts of every joined candidate in its place, in ranking order.
    #[must_use]
    pub fn separated_tracks(&self) -> Vec<PersonTrack> {
        self.candidates
            .iter()
            .flat_map(|track| match self.join_of(track.id()) {
                Some(join) => join.parts().to_vec(),
                None => vec![track.clone()],
            })
            .collect()
    }

    /// Whether the track `id` is a person track of the cast as it was before any join: a
    /// candidate that joins nothing, or a part of a joined candidate.
    fn is_separated_track(&self, id: TrackId) -> bool {
        self.joins.iter().any(|join| join.contains(id))
            || (self.candidate(id).is_some() && self.join_of(id).is_none())
    }

    /// The same cast with `camera_cuts`, the camera cuts of its video.
    #[must_use]
    pub fn with_camera_cuts(self, camera_cuts: CameraCuts) -> Self {
        Self {
            camera_cuts,
            ..self
        }
    }

    /// The camera cuts of the video, none for a cast stored before they were detected.
    #[must_use]
    pub const fn camera_cuts(&self) -> &CameraCuts {
        &self.camera_cuts
    }

    /// The same cast with `signatures`, the clothing signatures of its person tracks, replacing
    /// any it had. Only those of its person tracks as they were before any join (each candidate
    /// that joins nothing, and each part) are kept, the first one given for each.
    #[must_use]
    pub fn with_clothing_signatures(
        mut self,
        mut signatures: Vec<(TrackId, ClothingSignature)>,
    ) -> Self {
        signatures.retain(|(id, _)| self.is_separated_track(*id));
        // A stable sort keeps the first signature given for a track first.
        signatures.sort_by_key(|(id, _)| *id);
        signatures.dedup_by_key(|(id, _)| *id);
        self.clothing_signatures = signatures;
        self
    }

    /// The clothing signatures of the person tracks as they were before any join, in track id
    /// order; none for a cast stored before they were recorded.
    #[must_use]
    pub fn clothing_signatures(&self) -> &[(TrackId, ClothingSignature)] {
        &self.clothing_signatures
    }

    /// The clothing signature of the person track `id` (a candidate that joins nothing, or a
    /// part), or, for a joined candidate, its parts' merged; `None` when none is known.
    #[must_use]
    pub fn clothing_signature(&self, id: TrackId) -> Option<ClothingSignature> {
        let own = |id: TrackId| {
            self.clothing_signatures
                .binary_search_by_key(&id, |(own, _)| *own)
                .ok()
                .map(|index| self.clothing_signatures[index].1)
        };
        match self.join_of(id) {
            Some(join) => join
                .part_ids()
                .filter_map(own)
                .reduce(ClothingSignature::merged),
            None => own(id),
        }
    }

    /// The same cast with the tracks `pairs` kept apart, replacing those it kept apart: two
    /// person tracks the teacher said are different people. Only pairs of two person tracks as
    /// they were before any join (each candidate that joins nothing, and each part) that are
    /// now in different candidates are kept, each once, the smaller track id first.
    #[must_use]
    pub fn with_kept_apart(mut self, pairs: Vec<(TrackId, TrackId)>) -> Self {
        let mut kept: Vec<(TrackId, TrackId)> = pairs
            .into_iter()
            .map(|(a, b)| (a.min(b), a.max(b)))
            .filter(|&(a, b)| {
                self.is_separated_track(a)
                    && self.is_separated_track(b)
                    && self.candidate_with(a) != self.candidate_with(b)
            })
            .collect();
        kept.sort_unstable();
        kept.dedup();
        self.kept_apart = kept;
        self
    }

    /// The pairs of person tracks the teacher keeps apart, each with the smaller track id
    /// first, in order.
    #[must_use]
    pub fn kept_apart(&self) -> &[(TrackId, TrackId)] {
        &self.kept_apart
    }

    /// The choreography of the reference dancer: a pose sample at every sampled timestamp,
    /// with the reference dancer's pose, or a gap where they were not found.
    #[must_use]
    pub fn choreography(&self) -> Choreography {
        let track = self
            .candidate(self.reference_dancer)
            .unwrap_or_else(|| self.proposed());
        self.choreography_of_track(track)
    }

    /// The choreography the proposed candidate would give as the reference dancer, whoever
    /// the reference dancer is.
    #[must_use]
    pub fn proposed_choreography(&self) -> Choreography {
        self.choreography_of_track(self.proposed())
    }

    /// The choreography the candidate `id` would have as the reference dancer: a pose sample
    /// at every sampled timestamp, with their pose, or a gap where they were not found. `None`
    /// when no candidate is `id`.
    #[must_use]
    pub fn choreography_of(&self, id: TrackId) -> Option<Choreography> {
        self.candidate(id)
            .map(|track| self.choreography_of_track(track))
    }

    /// The choreography of `track`, one of the candidates.
    fn choreography_of_track(&self, track: &PersonTrack) -> Choreography {
        let samples = self
            .timeline
            .iter()
            .map(|&timestamp| PoseSample::new(timestamp, track.pose_at(timestamp).cloned()))
            .collect();
        let choreography = Choreography::new(self.video, self.sampling_rate, samples);
        // The timeline is valid and the track has a pose on it: checked on construction.
        debug_assert!(choreography.is_ok(), "{choreography:?}");
        choreography.unwrap_or_else(|_| unreachable!("a cast always gives a valid choreography"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, video_of_secs};

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn timeline(count: u64) -> Vec<Timestamp> {
        (0..count).map(|index| at(index * 100)).collect()
    }

    /// A track `id` found at the samples `indices` of a 100 ms timeline, standing at `x`.
    fn track(id: u32, indices: &[u64], x: f32) -> PersonTrack {
        let poses = indices
            .iter()
            .map(|&index| (at(index * 100), pose_at(x, 0.8)))
            .collect();
        PersonTrack::new(TrackId::new(id), poses).unwrap()
    }

    fn cast(candidates: Vec<PersonTrack>) -> Result<Cast, CastError> {
        Cast::new(video_of_secs(1), rate(10.0), timeline(10), candidates)
    }

    #[test]
    fn proposes_the_best_ranked_candidate_as_the_reference_dancer() {
        let cast = cast(vec![track(3, &[0, 1, 2], 0.5), track(1, &[4], 1.0)]).unwrap();
        assert_eq!(cast.proposed().id(), TrackId::new(3));
        assert_eq!(cast.reference_dancer(), TrackId::new(3));
        assert_eq!(cast.candidates().len(), 2);
        assert_eq!(cast.timeline().len(), 10);
        assert_eq!(cast.video(), video_of_secs(1));
        assert_eq!(cast.sampling_rate(), rate(10.0));
    }

    #[test]
    fn derives_the_choreography_of_the_reference_dancer_with_gaps() {
        let cast = cast(vec![track(0, &[1, 2, 5], 0.5)]).unwrap();
        let choreography = cast.choreography();
        assert_eq!(choreography.samples().len(), 10);
        assert_eq!(choreography.pose_count(), 3);
        assert!(choreography.samples()[0].is_gap());
        assert_eq!(choreography.samples()[1].pose(), Some(&pose_at(0.5, 0.8)));
        assert!(choreography.samples()[3].is_gap());
        assert!(choreography.samples()[9].is_gap());
        assert_eq!(choreography.video(), video_of_secs(1));
        assert_eq!(choreography.sampling_rate(), rate(10.0));
    }

    #[test]
    fn changes_the_choreography_when_another_reference_dancer_is_chosen() {
        let mut cast = cast(vec![track(0, &[0, 1], 0.5), track(7, &[5, 6, 7], 1.2)]).unwrap();
        cast.choose_reference_dancer(TrackId::new(7)).unwrap();
        assert_eq!(cast.reference_dancer(), TrackId::new(7));
        assert_eq!(cast.proposed().id(), TrackId::new(0), "the proposal stays");
        let choreography = cast.choreography();
        assert_eq!(choreography.pose_count(), 3);
        assert_eq!(choreography.samples()[5].pose(), Some(&pose_at(1.2, 0.8)));
        assert!(choreography.samples()[0].is_gap());
    }

    #[test]
    fn derives_the_proposed_choreography_whoever_the_reference_dancer_is() {
        let mut cast = cast(vec![track(0, &[0, 1], 0.5), track(7, &[5, 6, 7], 1.2)]).unwrap();
        assert_eq!(cast.proposed_choreography(), cast.choreography());
        cast.choose_reference_dancer(TrackId::new(7)).unwrap();
        let proposed = cast.proposed_choreography();
        assert_eq!(proposed.samples().len(), 10);
        assert_eq!(proposed.pose_count(), 2);
        assert_eq!(proposed.samples()[0].pose(), Some(&pose_at(0.5, 0.8)));
        assert!(proposed.samples()[5].is_gap());
    }

    #[test]
    fn derives_the_choreography_any_candidate_would_have_without_choosing_them() {
        let cast = cast(vec![track(0, &[0, 1], 0.5), track(7, &[5, 6, 7], 1.2)]).unwrap();
        let other = cast.choreography_of(TrackId::new(7)).unwrap();
        assert_eq!(other.samples().len(), 10);
        assert_eq!(other.pose_count(), 3);
        assert_eq!(other.samples()[6].pose(), Some(&pose_at(1.2, 0.8)));
        assert_eq!(
            cast.reference_dancer(),
            TrackId::new(0),
            "nothing is chosen"
        );
        assert_eq!(
            cast.choreography_of(TrackId::new(0)),
            Some(cast.choreography())
        );
        assert_eq!(cast.choreography_of(TrackId::new(9)), None);
    }

    #[test]
    fn refuses_to_choose_somebody_who_is_not_a_candidate() {
        let mut cast = cast(vec![track(0, &[0], 0.5)]).unwrap();
        assert_eq!(
            cast.choose_reference_dancer(TrackId::new(9)),
            Err(CastError::UnknownCandidate(TrackId::new(9)))
        );
        assert_eq!(cast.reference_dancer(), TrackId::new(0));
    }

    #[test]
    fn restores_a_chosen_reference_dancer() {
        let cast = Cast::with_reference_dancer(
            video_of_secs(1),
            rate(10.0),
            timeline(10),
            vec![track(0, &[0], 0.5), track(1, &[1], 1.0)],
            TrackId::new(1),
        )
        .unwrap();
        assert_eq!(cast.reference_dancer(), TrackId::new(1));
        assert_eq!(
            Cast::with_reference_dancer(
                video_of_secs(1),
                rate(10.0),
                timeline(10),
                vec![track(0, &[0], 0.5)],
                TrackId::new(4),
            ),
            Err(CastError::UnknownCandidate(TrackId::new(4)))
        );
    }

    #[test]
    fn mirrors_a_new_cast_by_default() {
        let cast = cast(vec![track(0, &[0], 0.5)]).unwrap();
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::Mirrored);
        let restored = Cast::with_reference_dancer(
            video_of_secs(1),
            rate(10.0),
            timeline(10),
            vec![track(0, &[0], 0.5)],
            TrackId::new(0),
        )
        .unwrap();
        assert_eq!(restored.reference_mirroring(), ReferenceMirroring::Mirrored);
    }

    #[test]
    fn lets_the_teacher_switch_the_reference_mirroring_back_and_forth() {
        let mut cast = cast(vec![track(0, &[0, 1], 0.5), track(1, &[2], 1.0)]).unwrap();
        let choreography = cast.choreography();
        cast.choose_reference_mirroring(ReferenceMirroring::AsIs);
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(
            cast.choreography(),
            choreography,
            "the poses are kept as they are"
        );
        assert_eq!(cast.reference_dancer(), TrackId::new(0));
        cast.choose_reference_mirroring(ReferenceMirroring::AsIs);
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::AsIs);
        cast.choose_reference_mirroring(ReferenceMirroring::Mirrored);
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::Mirrored);
    }

    #[test]
    fn keeps_the_reference_mirroring_when_another_reference_dancer_is_chosen() {
        let mut cast = cast(vec![track(0, &[0], 0.5), track(1, &[1], 1.0)])
            .unwrap()
            .with_reference_mirroring(ReferenceMirroring::AsIs);
        cast.choose_reference_dancer(TrackId::new(1)).unwrap();
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(
            cast.choose_reference_dancer(TrackId::new(9)),
            Err(CastError::UnknownCandidate(TrackId::new(9)))
        );
        assert_eq!(cast.reference_mirroring(), ReferenceMirroring::AsIs);
    }

    fn lineup(ids: &[u32]) -> DancerLineup {
        DancerLineup::new(ids.iter().copied().map(TrackId::new).collect()).unwrap()
    }

    #[test]
    fn every_player_follows_the_reference_dancer_without_a_line_up() {
        let mut cast = cast(vec![track(0, &[0], 0.5), track(1, &[1], 1.0)]).unwrap();
        assert_eq!(cast.dancer_lineup(), None);
        assert_eq!(cast.player_dancer(0), TrackId::new(0));
        assert_eq!(cast.player_dancer(3), TrackId::new(0));
        cast.choose_reference_dancer(TrackId::new(1)).unwrap();
        assert_eq!(
            cast.player_dancer(2),
            TrackId::new(1),
            "the new reference dancer"
        );
    }

    #[test]
    fn gives_each_player_their_own_dancer_from_the_line_up() {
        let cast = cast(vec![track(0, &[0], 0.5), track(1, &[1], 1.0)])
            .unwrap()
            .with_dancer_lineup(Some(lineup(&[1, 0, 1])))
            .unwrap();
        assert_eq!(cast.dancer_lineup(), Some(&lineup(&[1, 0, 1])));
        assert_eq!(cast.player_dancer(0), TrackId::new(1));
        assert_eq!(cast.player_dancer(1), TrackId::new(0));
        assert_eq!(cast.player_dancer(2), TrackId::new(1));
        assert_eq!(
            cast.player_dancer(3),
            TrackId::new(0),
            "past the line-up, the reference dancer"
        );
        assert_eq!(cast.reference_dancer(), TrackId::new(0), "unchanged");
        assert_eq!(
            cast.choreography(),
            cast.choreography_of(TrackId::new(0)).unwrap()
        );
    }

    #[test]
    fn refuses_a_line_up_with_somebody_who_is_not_a_candidate() {
        let mut cast = cast(vec![track(0, &[0], 0.5), track(1, &[1], 1.0)])
            .unwrap()
            .with_dancer_lineup(Some(lineup(&[0, 1])))
            .unwrap();
        assert_eq!(
            cast.choose_dancer_lineup(Some(lineup(&[1, 9]))),
            Err(CastError::UnknownCandidate(TrackId::new(9)))
        );
        assert_eq!(
            cast.dancer_lineup(),
            Some(&lineup(&[0, 1])),
            "left as it was"
        );
        assert_eq!(
            cast.clone().with_dancer_lineup(Some(lineup(&[5]))),
            Err(CastError::UnknownCandidate(TrackId::new(5)))
        );
    }

    #[test]
    fn clears_the_line_up_and_keeps_it_through_other_choices() {
        let mut cast = cast(vec![track(0, &[0], 0.5), track(1, &[1], 1.0)])
            .unwrap()
            .with_dancer_lineup(Some(lineup(&[1, 0])))
            .unwrap();
        cast.choose_reference_dancer(TrackId::new(1)).unwrap();
        cast.choose_reference_mirroring(ReferenceMirroring::AsIs);
        let described = cast.with_video_title(None).with_extraction_time(None);
        assert_eq!(described.dancer_lineup(), Some(&lineup(&[1, 0])));
        let cleared = described.with_dancer_lineup(None).unwrap();
        assert_eq!(cleared.dancer_lineup(), None);
    }

    #[test]
    fn follows_a_line_up_to_the_candidates_its_dancers_are_now() {
        let cast = joined_cast(joined_parts()).unwrap();
        let earlier = lineup(&[3, 0, 7]);
        let followed = cast.clone().with_lineup_followed(Some(&earlier), Some);
        assert_eq!(
            followed.dancer_lineup(),
            Some(&lineup(&[1, 0, 0])),
            "a part goes to its joined candidate, a stranger to the reference dancer"
        );
        let renamed = cast
            .clone()
            .with_lineup_followed(Some(&earlier), |id| (id != TrackId::new(7)).then_some(id));
        assert_eq!(renamed.dancer_lineup(), Some(&lineup(&[1, 0, 0])));
        assert_eq!(cast.with_lineup_followed(None, Some).dancer_lineup(), None);
    }

    #[test]
    fn has_no_title_or_extraction_time_until_told() {
        let cast = cast(vec![track(0, &[0], 0.5)]).unwrap();
        assert_eq!(cast.video_title(), None);
        assert_eq!(cast.extraction_time(), None);
    }

    #[test]
    fn keeps_the_video_title_and_extraction_time_apart_from_the_poses() {
        let plain = cast(vec![track(0, &[0, 1], 0.5), track(1, &[2], 1.0)]).unwrap();
        let title = VideoTitle::new("Group dance").unwrap();
        let time = ExtractionTime::from_unix_secs(1_798_000_000);
        let mut described = plain
            .clone()
            .with_video_title(Some(title.clone()))
            .with_extraction_time(Some(time));
        assert_eq!(described.video_title(), Some(&title));
        assert_eq!(described.extraction_time(), Some(time));
        assert_eq!(described.choreography(), plain.choreography());
        described.choose_reference_dancer(TrackId::new(1)).unwrap();
        described.choose_reference_mirroring(ReferenceMirroring::AsIs);
        assert_eq!(
            described.video_title(),
            Some(&title),
            "choices keep the title"
        );
        assert_eq!(described.extraction_time(), Some(time));
        let cleared = described.with_video_title(None).with_extraction_time(None);
        assert_eq!(cleared.video_title(), None);
        assert_eq!(cleared.extraction_time(), None);
    }

    fn danced(secs: u64) -> LastDanced {
        LastDanced::from_unix_secs(secs).unwrap()
    }

    #[test]
    fn is_never_danced_until_a_round_starts() {
        let cast = cast(vec![track(0, &[0], 0.5)]).unwrap();
        assert_eq!(cast.last_danced(), None);
    }

    #[test]
    fn marks_the_last_round_started_even_when_the_clock_went_back() {
        let mut cast = cast(vec![track(0, &[0], 0.5), track(1, &[1], 1.0)]).unwrap();
        cast.mark_danced(danced(1_798_000_000));
        assert_eq!(cast.last_danced(), Some(danced(1_798_000_000)));
        cast.mark_danced(danced(1_798_000_000));
        assert_eq!(
            cast.last_danced(),
            Some(danced(1_798_000_000)),
            "same second"
        );
        cast.mark_danced(danced(1_700_000_000));
        assert_eq!(
            cast.last_danced(),
            Some(danced(1_700_000_000)),
            "the last round started, not the latest date"
        );
    }

    #[test]
    fn keeps_the_last_danced_date_through_choices_and_apart_from_the_poses() {
        let plain = cast(vec![track(0, &[0, 1], 0.5), track(1, &[2], 1.0)]).unwrap();
        let mut danced_cast = plain.clone().with_last_danced(Some(danced(0)));
        assert_eq!(danced_cast.choreography(), plain.choreography());
        danced_cast
            .choose_reference_dancer(TrackId::new(1))
            .unwrap();
        danced_cast.choose_reference_mirroring(ReferenceMirroring::AsIs);
        let described = danced_cast
            .with_video_title(None)
            .with_extraction_time(None);
        assert_eq!(described.last_danced(), Some(danced(0)));
        assert_eq!(described.with_last_danced(None).last_danced(), None);
    }

    /// A cast of the candidates 0 (seen at samples 0–4) and 3, the parts 1 (samples 0–1) and
    /// 3 (samples 3–4) taken together, with `joined` as the joined candidate.
    fn joined_cast(joined: PersonTrack) -> Result<Cast, CastError> {
        let join =
            CandidateJoin::new(vec![track(1, &[0, 1], 0.5), track(3, &[3, 4], 1.0)]).unwrap();
        cast(vec![track(0, &[0, 1, 2, 3, 4], 1.5), joined])?.with_joins(vec![join])
    }

    fn joined_parts() -> PersonTrack {
        CandidateJoin::new(vec![track(1, &[0, 1], 0.5), track(3, &[3, 4], 1.0)])
            .unwrap()
            .joined_track(crate::test_support::threshold())
    }

    #[test]
    fn keeps_the_teachers_joins_with_their_parts() {
        let cast = joined_cast(joined_parts()).unwrap();
        assert_eq!(cast.joins().len(), 1);
        let join = cast.join_of(TrackId::new(1)).unwrap();
        assert_eq!(join.parts()[1], track(3, &[3, 4], 1.0));
        assert_eq!(cast.join_of(TrackId::new(0)), None);
        assert_eq!(
            cast.join_of(TrackId::new(3)),
            None,
            "a part is no candidate"
        );
        assert_eq!(cast.candidate_with(TrackId::new(3)), Some(TrackId::new(1)));
        assert_eq!(cast.candidate_with(TrackId::new(1)), Some(TrackId::new(1)));
        assert_eq!(cast.candidate_with(TrackId::new(0)), Some(TrackId::new(0)));
        assert_eq!(cast.candidate_with(TrackId::new(9)), None);
        let separated: Vec<u32> = cast
            .separated_tracks()
            .iter()
            .map(|track| track.id().value())
            .collect();
        assert_eq!(separated, [0, 1, 3]);
        let mut chosen = cast.clone();
        chosen.choose_reference_dancer(TrackId::new(1)).unwrap();
        chosen.choose_reference_mirroring(ReferenceMirroring::AsIs);
        assert_eq!(chosen.joins(), cast.joins(), "choices keep the joins");
        assert_eq!(cast.clone().with_joins(Vec::new()).unwrap().joins(), &[]);
    }

    fn signature(luma: f32) -> ClothingSignature {
        let colour = crate::ClothingColour::new(luma, 0.0, 0.0).unwrap();
        ClothingSignature::new(crate::SignaturePart::new(colour, 10), None).unwrap()
    }

    #[test]
    fn has_no_camera_cuts_signatures_or_tracks_kept_apart_until_told() {
        let cast = joined_cast(joined_parts()).unwrap();
        assert!(cast.camera_cuts().is_empty());
        assert_eq!(cast.clothing_signatures(), &[]);
        assert_eq!(cast.clothing_signature(TrackId::new(0)), None);
        assert_eq!(cast.kept_apart(), &[]);
        let cuts = CameraCuts::new(vec![at(200)]).unwrap();
        let cut = cast.clone().with_camera_cuts(cuts.clone());
        assert_eq!(cut.camera_cuts(), &cuts);
        assert_ne!(cut, cast);
    }

    #[test]
    fn keeps_the_clothing_signature_of_each_track_as_it_was_before_any_join() {
        let cast = joined_cast(joined_parts())
            .unwrap()
            .with_clothing_signatures(vec![
                (TrackId::new(3), signature(0.8)),
                (TrackId::new(0), signature(0.2)),
                (TrackId::new(1), signature(0.4)),
                (TrackId::new(0), signature(0.9)),
                (TrackId::new(7), signature(0.5)),
            ]);
        let ids: Vec<u32> = cast
            .clothing_signatures()
            .iter()
            .map(|(id, _)| id.value())
            .collect();
        assert_eq!(
            ids,
            [0, 1, 3],
            "in order, once each, none of an unknown track"
        );
        assert_eq!(
            cast.clothing_signature(TrackId::new(0)),
            Some(signature(0.2)),
            "the first one given"
        );
        assert_eq!(
            cast.clothing_signature(TrackId::new(3)),
            Some(signature(0.8))
        );
        let joined = cast.clothing_signature(TrackId::new(1)).unwrap();
        let luma = joined.torso().unwrap().colour().luma();
        assert!((luma - 0.6).abs() < 1e-6, "the parts merged: {luma}");
        assert_eq!(joined.torso().unwrap().samples(), 20);
        assert_eq!(cast.clothing_signature(TrackId::new(7)), None);
    }

    #[test]
    fn keeps_apart_only_tracks_now_in_different_candidates_each_pair_once() {
        let cast = joined_cast(joined_parts()).unwrap().with_kept_apart(vec![
            (TrackId::new(3), TrackId::new(0)),
            (TrackId::new(0), TrackId::new(3)),
            (TrackId::new(1), TrackId::new(3)),
            (TrackId::new(0), TrackId::new(0)),
            (TrackId::new(0), TrackId::new(9)),
            (TrackId::new(1), TrackId::new(0)),
        ]);
        assert_eq!(
            cast.kept_apart(),
            &[
                (TrackId::new(0), TrackId::new(1)),
                (TrackId::new(0), TrackId::new(3))
            ]
        );
        let unjoined = cast.with_joins(Vec::new()).unwrap();
        assert_eq!(
            unjoined.kept_apart(),
            &[(TrackId::new(0), TrackId::new(1))],
            "track 3 is no person track of the cast any more"
        );
    }

    #[test]
    fn a_cast_joins_nothing_until_told() {
        let cast = cast(vec![track(0, &[0], 0.5)]).unwrap();
        assert_eq!(cast.joins(), &[]);
        assert_eq!(cast.separated_tracks(), cast.candidates());
    }

    #[test]
    fn refuses_a_join_of_no_candidate() {
        let join = CandidateJoin::new(vec![track(1, &[0], 0.5), track(3, &[3], 1.0)]).unwrap();
        let plain = cast(vec![track(0, &[0], 1.5)]).unwrap();
        assert_eq!(
            plain.with_joins(vec![join]),
            Err(CastError::UnknownCandidate(TrackId::new(1)))
        );
    }

    #[test]
    fn refuses_a_part_that_is_also_another_candidate_or_part() {
        let joined = joined_parts();
        let with_part_as_candidate = cast(vec![joined.clone(), track(3, &[7], 1.2)])
            .unwrap()
            .with_joins(vec![
                CandidateJoin::new(vec![track(1, &[0, 1], 0.5), track(3, &[3, 4], 1.0)]).unwrap(),
            ]);
        assert_eq!(
            with_part_as_candidate,
            Err(CastError::DuplicateTrack(TrackId::new(3)))
        );
        let other = CandidateJoin::new(vec![track(0, &[6], 1.5), track(3, &[7], 1.0)]).unwrap();
        let other_joined = other.joined_track(crate::test_support::threshold());
        let sharing = cast(vec![joined, other_joined]).unwrap().with_joins(vec![
            CandidateJoin::new(vec![track(1, &[0, 1], 0.5), track(3, &[3, 4], 1.0)]).unwrap(),
            other,
        ]);
        assert_eq!(sharing, Err(CastError::DuplicateTrack(TrackId::new(3))));
    }

    #[test]
    fn refuses_a_joined_candidate_that_is_not_its_parts_taken_together() {
        let missing = track(1, &[0, 1, 3], 0.5);
        assert_eq!(
            joined_cast(missing),
            Err(CastError::JoinMismatch(TrackId::new(1)))
        );
        let extra = track(1, &[0, 1, 3, 4, 6], 0.5);
        assert_eq!(
            joined_cast(extra),
            Err(CastError::JoinMismatch(TrackId::new(1)))
        );
        let moved = track(1, &[0, 1, 3, 4], 0.5);
        assert_eq!(
            joined_cast(moved),
            Err(CastError::JoinMismatch(TrackId::new(1))),
            "the later poses are not the second part's"
        );
        let shifted = track(1, &[0, 2, 3, 4], 0.5);
        assert_eq!(
            joined_cast(shifted),
            Err(CastError::JoinMismatch(TrackId::new(1)))
        );
        assert!(
            CastError::JoinMismatch(TrackId::new(1))
                .to_string()
                .contains("#1")
        );
    }

    #[test]
    fn needs_at_least_one_candidate() {
        assert_eq!(cast(Vec::new()), Err(CastError::NoCandidate));
        assert_eq!(
            Cast::with_reference_dancer(
                video_of_secs(1),
                rate(10.0),
                timeline(3),
                Vec::new(),
                TrackId::new(0)
            ),
            Err(CastError::NoCandidate)
        );
    }

    #[test]
    fn rejects_duplicate_track_ids() {
        assert_eq!(
            cast(vec![track(2, &[0], 0.5), track(2, &[1], 1.0)]),
            Err(CastError::DuplicateTrack(TrackId::new(2)))
        );
    }

    #[test]
    fn rejects_a_pose_off_the_timeline() {
        let off = PersonTrack::new(TrackId::new(0), vec![(at(150), pose_at(0.5, 0.8))]).unwrap();
        assert_eq!(
            cast(vec![off]),
            Err(CastError::OffTimeline {
                track: TrackId::new(0),
                timestamp: at(150)
            })
        );
    }

    #[test]
    fn rejects_a_timeline_out_of_order_or_beyond_the_video() {
        let backwards = vec![at(200), at(100)];
        assert!(matches!(
            Cast::new(
                video_of_secs(1),
                rate(10.0),
                backwards,
                vec![track(0, &[1], 0.5)]
            ),
            Err(CastError::Timeline(ChoreographyError::NotIncreasing { .. }))
        ));
        let beyond = vec![at(0), at(2000)];
        assert!(matches!(
            Cast::new(
                video_of_secs(1),
                rate(10.0),
                beyond,
                vec![track(0, &[0], 0.5)]
            ),
            Err(CastError::Timeline(ChoreographyError::BeyondVideo { .. }))
        ));
    }

    #[test]
    fn a_track_needs_poses_in_increasing_order() {
        assert_eq!(
            PersonTrack::new(TrackId::new(1), Vec::new()),
            Err(CastError::EmptyTrack(TrackId::new(1)))
        );
        let backwards = vec![(at(100), pose_at(0.5, 0.8)), (at(100), pose_at(0.5, 0.8))];
        assert_eq!(
            PersonTrack::new(TrackId::new(1), backwards),
            Err(CastError::TrackNotIncreasing(TrackId::new(1)))
        );
    }

    #[test]
    fn tells_where_and_how_long_a_person_is_on_screen() {
        let track = track(0, &[2, 3, 7], 0.5);
        assert_eq!(track.first_seen(), at(200));
        assert_eq!(track.last_seen(), at(700));
        assert_eq!(track.pose_count(), 3);
        assert_eq!(track.pose_at(at(300)), Some(&pose_at(0.5, 0.8)));
        assert_eq!(track.pose_at(at(400)), None);
        assert_eq!(track.screen_time(rate(10.0)), Duration::from_millis(300));
    }

    #[test]
    fn picks_representative_poses_spread_over_the_track() {
        let poses = (0..10_u8)
            .map(|index| {
                (
                    at(u64::from(index) * 100),
                    pose_at(f32::from(index) / 10.0, 0.8),
                )
            })
            .collect();
        let track = PersonTrack::new(TrackId::new(0), poses).unwrap();
        let picked = track.representative_poses(4);
        // The middle of each quarter: poses 1, 3, 6 and 8.
        let expected: Vec<&Pose> = [1, 3, 6, 8]
            .iter()
            .map(|&index| &track.poses()[index].1)
            .collect();
        assert_eq!(picked, expected);
        assert_eq!(track.representative_poses(20).len(), 10);
        assert_eq!(track.representative_poses(0).len(), 0);
        assert_eq!(track.representative_poses(1).len(), 1);
    }

    #[test]
    fn names_track_ids_and_explains_each_failure() {
        assert_eq!(TrackId::new(4).to_string(), "#4");
        assert_eq!(TrackId::new(4).value(), 4);
        assert_eq!(
            CastError::NoCandidate.to_string(),
            "nobody could be the reference dancer"
        );
        assert_eq!(
            CastError::UnknownCandidate(TrackId::new(2)).to_string(),
            "no candidate is called #2"
        );
        assert_eq!(
            CastError::EmptyTrack(TrackId::new(1)).to_string(),
            "the person track #1 has no pose"
        );
        assert!(
            CastError::OffTimeline {
                track: TrackId::new(1),
                timestamp: at(150)
            }
            .to_string()
            .contains("150ms")
        );
        assert!(
            CastError::DuplicateTrack(TrackId::new(3))
                .to_string()
                .contains("#3")
        );
        assert!(
            CastError::TrackNotIncreasing(TrackId::new(3))
                .to_string()
                .contains("#3")
        );
        assert!(
            std::error::Error::source(&CastError::Timeline(ChoreographyError::NoPose)).is_some()
        );
        assert!(std::error::Error::source(&CastError::NoCandidate).is_none());
    }
}
