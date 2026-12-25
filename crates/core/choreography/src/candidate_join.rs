//! Candidate joins: the teacher telling the app that several candidates are one person, which
//! track stitching could not tell, and undoing it.

use core::fmt;

use body::{Confidence, Pose};

use crate::{CandidateRanking, Cast, DuplicatePoses, PersonTrack, Timestamp, TrackId};

/// Why candidates cannot be joined or separated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateJoinError {
    /// A join needs at least two different candidates.
    TooFewParts,
    /// Two parts of a join have this track id.
    DuplicatePart(TrackId),
    /// No candidate has this track id.
    UnknownCandidate(TrackId),
    /// The candidate with this track id joins nothing, so it cannot be separated.
    NotJoined(TrackId),
}

impl fmt::Display for CandidateJoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewParts => write!(f, "joining needs at least two different candidates"),
            Self::DuplicatePart(track) => write!(f, "two parts of a join are called {track}"),
            Self::UnknownCandidate(track) => write!(f, "no candidate is called {track}"),
            Self::NotJoined(track) => {
                write!(
                    f,
                    "the candidate {track} joins nothing, so it cannot be separated"
                )
            }
        }
    }
}

impl std::error::Error for CandidateJoinError {}

/// A candidate join: the teacher's choice that several person tracks, its **parts**, are one
/// person, which track stitching could not tell (at a camera cut, the same dancer appears
/// elsewhere in the frame, at another size).
///
/// The parts are kept as they were, so that separating them again gives them back exactly. The
/// **joined candidate** is their poses taken together, under the smallest track id of the
/// parts. Parts may **overlap**, both having a pose at the same sampled timestamp (a track that
/// jumped to someone else at a cut goes on beside the new one): the joined candidate then keeps
/// the better pose, the one with more reliable keypoints, then the higher total confidence of
/// them; on a tie, the pose of the part with the smaller track id.
///
/// A join is the teacher's, or an **automatic join** that re-linking made at camera cuts; the
/// teacher may separate either.
///
/// Invariants, checked on construction: at least two parts, with distinct track ids, kept in
/// track id order.
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateJoin {
    parts: Vec<PersonTrack>,
    automatic: bool,
}

impl CandidateJoin {
    /// The join of `parts`, in any order.
    ///
    /// # Errors
    ///
    /// Returns [`CandidateJoinError::TooFewParts`] with fewer than two parts, and
    /// [`CandidateJoinError::DuplicatePart`] when two parts have the same track id.
    pub fn new(mut parts: Vec<PersonTrack>) -> Result<Self, CandidateJoinError> {
        if parts.len() < 2 {
            return Err(CandidateJoinError::TooFewParts);
        }
        parts.sort_by_key(PersonTrack::id);
        if let Some(pair) = parts.windows(2).find(|pair| pair[0].id() == pair[1].id()) {
            return Err(CandidateJoinError::DuplicatePart(pair[0].id()));
        }
        Ok(Self {
            parts,
            automatic: false,
        })
    }

    /// The automatic join of `parts`, in any order, made by re-linking rather than by the
    /// teacher.
    ///
    /// # Errors
    ///
    /// As [`new`](Self::new).
    pub fn automatic(parts: Vec<PersonTrack>) -> Result<Self, CandidateJoinError> {
        Self::new(parts).map(|join| Self {
            automatic: true,
            ..join
        })
    }

    /// Whether re-linking made the join, rather than the teacher.
    #[must_use]
    pub const fn is_automatic(&self) -> bool {
        self.automatic
    }

    /// The track id of the joined candidate: the smallest of the parts'.
    #[must_use]
    pub fn id(&self) -> TrackId {
        self.parts[0].id()
    }

    /// The parts, as they were before joining, in track id order. At least two.
    #[must_use]
    pub fn parts(&self) -> &[PersonTrack] {
        &self.parts
    }

    /// The track ids of the parts, in increasing order.
    pub fn part_ids(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.parts.iter().map(PersonTrack::id)
    }

    /// Whether the track `id` is one of the parts.
    #[must_use]
    pub fn contains(&self, id: TrackId) -> bool {
        self.parts.iter().any(|part| part.id() == id)
    }

    /// How many sampled timestamps two parts or more both have a pose at: zero when the parts
    /// never overlap.
    #[must_use]
    pub fn overlap_count(&self) -> usize {
        let timestamps = self.timestamped_poses();
        timestamps
            .windows(2)
            .enumerate()
            .filter(|&(index, pair)| {
                pair[0].0 == pair[1].0 && (index == 0 || timestamps[index - 1].0 != pair[0].0)
            })
            .count()
    }

    /// The joined candidate: the poses of every part, taken together in timestamp order, under
    /// the track id of the join; where parts overlap, the better pose, keypoints being reliable
    /// from `threshold` up.
    #[must_use]
    pub fn joined_track(&self, threshold: Confidence) -> PersonTrack {
        let duplicates = DuplicatePoses::new(threshold);
        let mut poses: Vec<(Timestamp, Pose)> = Vec::new();
        let mut best: Option<(Timestamp, &Pose)> = None;
        for (timestamp, pose) in self.timestamped_poses() {
            best = match best {
                Some((at, kept)) if at == timestamp => Some((at, duplicates.better(kept, pose))),
                Some((at, kept)) => {
                    poses.push((at, kept.clone()));
                    Some((timestamp, pose))
                }
                None => Some((timestamp, pose)),
            };
        }
        if let Some((at, kept)) = best {
            poses.push((at, kept.clone()));
        }
        PersonTrack::new(self.id(), poses)
            .unwrap_or_else(|_| unreachable!("parts taken together have increasing poses"))
    }

    /// Whether `track` is the parts taken together: a pose at every timestamp some part has
    /// one, at no other, each the pose of one of the parts there. Which of overlapping poses it
    /// keeps is not checked, since that needs the confidence threshold.
    pub(crate) fn is_taken_together_as(&self, track: &PersonTrack) -> bool {
        let all = self.timestamped_poses();
        let mut next = 0;
        for (timestamp, pose) in track.poses() {
            let start = next;
            while next < all.len() && all[next].0 == *timestamp {
                next += 1;
            }
            if !all[start..next].iter().any(|(_, part)| *part == pose) {
                return false;
            }
        }
        next == all.len()
    }

    /// The poses of every part with their timestamps, in timestamp order, those of the part
    /// with the smaller track id first at the same timestamp.
    fn timestamped_poses(&self) -> Vec<(Timestamp, &Pose)> {
        let mut all: Vec<(Timestamp, &Pose)> = self
            .parts
            .iter()
            .flat_map(|part| part.poses().iter().map(|(at, pose)| (*at, pose)))
            .collect();
        // A stable sort keeps the parts in track id order at the same timestamp.
        all.sort_by_key(|&(at, _)| at);
        all
    }
}

/// Joins the candidates of a cast that the teacher says are one person, and separates a joined
/// candidate again into its parts.
///
/// The candidates are ranked again afterwards, none dropped: a joined candidate on screen for
/// longer may become the proposed candidate. A reference dancer joined to others becomes the
/// joined candidate; a joined candidate separated again leaves the reference dancer on the part
/// with its track id, the smallest. So does each player's dancer of the dancer line-up. The
/// reference mirroring, the video title and the extraction time stay as they were.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandidateJoining {
    threshold: Confidence,
}

impl CandidateJoining {
    /// Joining that trusts only keypoints reliable under the pose model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self { threshold }
    }

    /// `cast` with the candidates `ids` joined into one: their parts, when some were joined
    /// already, and the others as they are. The same id given twice counts once.
    ///
    /// # Errors
    ///
    /// Returns [`CandidateJoinError::UnknownCandidate`] when an id is no candidate's, and
    /// [`CandidateJoinError::TooFewParts`] with fewer than two different candidates.
    pub fn join(&self, cast: &Cast, ids: &[TrackId]) -> Result<Cast, CandidateJoinError> {
        self.join_as(cast, ids, false)
    }

    /// As [`join`](Self::join), the join being automatic when `automatic` is true.
    fn join_as(
        self,
        cast: &Cast,
        ids: &[TrackId],
        automatic: bool,
    ) -> Result<Cast, CandidateJoinError> {
        let mut joined_ids: Vec<TrackId> = Vec::with_capacity(ids.len());
        for &id in ids {
            if cast.candidate(id).is_none() {
                return Err(CandidateJoinError::UnknownCandidate(id));
            }
            if !joined_ids.contains(&id) {
                joined_ids.push(id);
            }
        }
        if joined_ids.len() < 2 {
            return Err(CandidateJoinError::TooFewParts);
        }
        let mut parts: Vec<PersonTrack> = Vec::new();
        let mut tracks: Vec<PersonTrack> = Vec::new();
        for track in cast.candidates() {
            if !joined_ids.contains(&track.id()) {
                tracks.push(track.clone());
            } else if let Some(join) = cast.join_of(track.id()) {
                parts.extend_from_slice(join.parts());
            } else {
                parts.push(track.clone());
            }
        }
        let join = if automatic {
            CandidateJoin::automatic(parts)?
        } else {
            CandidateJoin::new(parts)?
        };
        let reference_dancer = if joined_ids.contains(&cast.reference_dancer()) {
            join.id()
        } else {
            cast.reference_dancer()
        };
        tracks.push(join.joined_track(self.threshold));
        let mut joins: Vec<CandidateJoin> = cast
            .joins()
            .iter()
            .filter(|other| !joined_ids.contains(&other.id()))
            .cloned()
            .collect();
        joins.push(join);
        Ok(self.rebuild(cast, tracks, joins, reference_dancer, &[]))
    }

    /// `cast` with the joined candidate `id` separated again into its parts, exactly as they
    /// were joined. The parts of an automatic join are then kept apart, two by two: the teacher
    /// said that the people re-linking joined are different people.
    ///
    /// # Errors
    ///
    /// Returns [`CandidateJoinError::UnknownCandidate`] when `id` is no candidate's, and
    /// [`CandidateJoinError::NotJoined`] when that candidate joins nothing.
    pub fn separate(&self, cast: &Cast, id: TrackId) -> Result<Cast, CandidateJoinError> {
        let automatic = cast.join_of(id).is_some_and(CandidateJoin::is_automatic);
        let ids: Vec<TrackId> = cast
            .join_of(id)
            .filter(|_| automatic)
            .map_or_else(Vec::new, |join| join.part_ids().collect());
        let kept_apart: Vec<(TrackId, TrackId)> = ids
            .iter()
            .enumerate()
            .flat_map(|(index, &a)| ids[index + 1..].iter().map(move |&b| (a, b)))
            .collect();
        self.separate_keeping_apart(cast, id, &kept_apart)
    }

    /// `cast` with the joined candidate `id` separated again into its parts, and the tracks
    /// `kept_apart` kept apart.
    ///
    /// # Errors
    ///
    /// As [`separate`](Self::separate).
    pub(crate) fn separate_keeping_apart(
        self,
        cast: &Cast,
        id: TrackId,
        kept_apart: &[(TrackId, TrackId)],
    ) -> Result<Cast, CandidateJoinError> {
        if cast.candidate(id).is_none() {
            return Err(CandidateJoinError::UnknownCandidate(id));
        }
        let join = cast.join_of(id).ok_or(CandidateJoinError::NotJoined(id))?;
        let mut tracks: Vec<PersonTrack> = cast
            .candidates()
            .iter()
            .filter(|track| track.id() != id)
            .cloned()
            .collect();
        tracks.extend_from_slice(join.parts());
        let joins = cast
            .joins()
            .iter()
            .filter(|other| other.id() != id)
            .cloned()
            .collect();
        Ok(self.rebuild(cast, tracks, joins, cast.reference_dancer(), kept_apart))
    }

    /// `cast` with each of `groups` joined, a group naming its tracks by the track ids they
    /// had before: a part of an earlier join counts as the candidate it is now part of, so that
    /// groups sharing a track become one. Ids that are no candidate's nor part are left out,
    /// and a group of fewer than two candidates left joins nothing.
    #[must_use]
    pub fn join_groups(&self, cast: Cast, groups: &[Vec<TrackId>]) -> Cast {
        let groups: Vec<(Vec<TrackId>, bool)> =
            groups.iter().map(|group| (group.clone(), false)).collect();
        self.remake_joins(cast, &groups)
    }

    /// As [`join_groups`](Self::join_groups), each group with whether its join is automatic.
    #[must_use]
    pub(crate) fn remake_joins(self, cast: Cast, groups: &[(Vec<TrackId>, bool)]) -> Cast {
        groups.iter().fold(cast, |cast, (group, automatic)| {
            let ids: Vec<TrackId> = group
                .iter()
                .filter_map(|&id| cast.candidate_with(id))
                .collect();
            self.join_as(&cast, &ids, *automatic).unwrap_or(cast)
        })
    }

    /// The cast of `cast`'s video, timeline and choices, with the candidates `tracks` ranked
    /// again, the candidate joins `joins`, the reference dancer `reference_dancer`, and the
    /// tracks `kept_apart` kept apart besides those `cast` keeps apart.
    fn rebuild(
        self,
        cast: &Cast,
        tracks: Vec<PersonTrack>,
        joins: Vec<CandidateJoin>,
        reference_dancer: TrackId,
        kept_apart: &[(TrackId, TrackId)],
    ) -> Cast {
        let candidates = CandidateRanking::new(self.threshold).order(tracks, cast.sampling_rate());
        let rebuilt = Cast::with_reference_dancer(
            cast.video(),
            cast.sampling_rate(),
            cast.timeline().to_vec(),
            candidates,
            reference_dancer,
        )
        .and_then(|rebuilt| rebuilt.with_joins(joins));
        debug_assert!(rebuilt.is_ok(), "{rebuilt:?}");
        rebuilt
            .unwrap_or_else(|_| unreachable!("joining or separating candidates keeps a cast valid"))
            .with_reference_mirroring(cast.reference_mirroring())
            .with_video_title(cast.video_title().cloned())
            .with_extraction_time(cast.extraction_time())
            .with_last_danced(cast.last_danced())
            .with_camera_cuts(cast.camera_cuts().clone())
            .with_clothing_signatures(cast.clothing_signatures().to_vec())
            .with_kept_apart(
                cast.kept_apart()
                    .iter()
                    .chain(kept_apart)
                    .copied()
                    .collect(),
            )
            .with_lineup_followed(cast.dancer_lineup(), Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        pose_at, pose_with_confidence, rate, threshold, video_of_secs, weak_copy,
    };
    use crate::{
        BriefCandidates, DanceSegmentDetector, ExtractionTime, LastDanced, ReferenceMirroring,
        ScreenTimeThreshold, VideoTitle,
    };
    use body::{Keypoint, Landmark};
    use core::ops::Range;
    use core::time::Duration;

    fn joining() -> CandidateJoining {
        CandidateJoining::new(threshold())
    }

    fn at(index: u64) -> Timestamp {
        Timestamp::from_millis(index * 100)
    }

    fn id(value: u32) -> TrackId {
        TrackId::new(value)
    }

    /// Someone 0.8 tall dancing at `x`: the wrists up on odd samples.
    fn dancing(x: f32, index: u64) -> Pose {
        let pose = pose_at(x, 0.8);
        Pose::from_fn(|landmark| {
            let keypoint = pose.keypoint(landmark);
            match landmark {
                Landmark::LeftWrist | Landmark::RightWrist if index % 2 == 1 => {
                    Keypoint::from_raw(keypoint.position().x(), 0.05, 0.9).unwrap()
                }
                _ => keypoint,
            }
        })
    }

    /// A track `id` dancing at `x` at the 100 ms samples `samples`.
    fn part(value: u32, samples: Range<u64>, x: f32) -> PersonTrack {
        track_of(value, samples, |index| dancing(x, index))
    }

    fn track_of(value: u32, samples: Range<u64>, pose_of: impl Fn(u64) -> Pose) -> PersonTrack {
        let poses = samples.map(|index| (at(index), pose_of(index))).collect();
        PersonTrack::new(id(value), poses).unwrap()
    }

    /// A cast of a video `seconds` long sampled at 10 fps, with `tracks` ranked by candidate
    /// ranking, the proposed one the reference dancer.
    fn cast(seconds: u64, tracks: Vec<PersonTrack>) -> Cast {
        let candidates = CandidateRanking::new(threshold()).order(tracks, rate(10.0));
        Cast::new(
            video_of_secs(seconds),
            rate(10.0),
            (0..seconds * 10).map(at).collect(),
            candidates,
        )
        .unwrap()
    }

    fn ids(cast: &Cast) -> Vec<u32> {
        cast.candidates()
            .iter()
            .map(|track| track.id().value())
            .collect()
    }

    fn part_ids(join: &CandidateJoin) -> Vec<u32> {
        join.part_ids().map(TrackId::value).collect()
    }

    /// A 30 s video: someone at 1.0 seen throughout (1), and a dancer split by camera cuts
    /// into a first part at 0.5 (2) and a later one at 1.3 (5).
    fn cut_cast() -> Cast {
        cast(
            30,
            vec![
                part(1, 0..300, 1.0),
                part(2, 0..120, 0.5),
                part(5, 150..300, 1.3),
            ],
        )
    }

    #[test]
    fn separating_an_automatic_join_keeps_its_parts_apart() {
        let relinked = joining().remake_joins(cut_cast(), &[(vec![id(2), id(5)], true)]);
        let join = relinked.join_of(id(2)).unwrap();
        assert!(join.is_automatic());
        let separated = joining().separate(&relinked, id(2)).unwrap();
        assert_eq!(separated.kept_apart(), &[(id(2), id(5))]);
        assert_eq!(separated.clone().with_kept_apart(Vec::new()), cut_cast());
        // The teacher may still join them: that forgets the pair.
        let joined = joining().join(&separated, &[id(5), id(2)]).unwrap();
        assert_eq!(joined.kept_apart(), &[]);
        assert!(!joined.join_of(id(2)).unwrap().is_automatic());
    }

    #[test]
    fn separating_the_teachers_join_keeps_nothing_apart() {
        let joined = joining().join(&cut_cast(), &[id(5), id(2)]).unwrap();
        assert!(!joined.join_of(id(2)).unwrap().is_automatic());
        let separated = joining().separate(&joined, id(2)).unwrap();
        assert_eq!(separated.kept_apart(), &[]);
        assert_eq!(separated, cut_cast());
    }

    #[test]
    fn joins_two_candidates_into_one_on_screen_as_long_as_both() {
        let cast = cut_cast();
        assert_eq!(ids(&cast), [1, 5, 2]);
        let joined = joining().join(&cast, &[id(5), id(2)]).unwrap();
        assert_eq!(ids(&joined), [1, 2]);
        let dancer = joined.candidate(id(2)).unwrap();
        assert_eq!(dancer.screen_time(rate(10.0)), Duration::from_secs(27));
        assert_eq!(dancer.pose_at(at(10)), Some(&dancing(0.5, 10)));
        assert_eq!(dancer.pose_at(at(200)), Some(&dancing(1.3, 200)));
        assert_eq!(
            dancer.pose_at(at(130)),
            None,
            "the gap between the parts stays"
        );
        assert_eq!(joined.joins().len(), 1);
        let join = joined.join_of(id(2)).unwrap();
        assert_eq!(part_ids(join), [2, 5]);
        assert_eq!(join.overlap_count(), 0);
        assert_eq!(join.parts()[1], *cast.candidate(id(5)).unwrap());
        assert_eq!(joined.join_of(id(1)), None);
        assert_eq!(joined.reference_dancer(), id(1), "not joined, kept");
    }

    #[test]
    fn a_joined_candidate_on_screen_longer_than_the_others_becomes_the_proposed_one() {
        let cast = cast(
            30,
            vec![
                part(1, 0..200, 1.0),
                part(2, 0..120, 0.5),
                part(5, 120..300, 1.3),
            ],
        );
        assert_eq!(cast.proposed().id(), id(1));
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        assert_eq!(ids(&joined), [2, 1]);
        assert_eq!(joined.proposed().id(), id(2));
        assert_eq!(
            joined.reference_dancer(),
            id(1),
            "the teacher's choice stays"
        );
    }

    #[test]
    fn joins_three_candidates_under_the_smallest_track_id() {
        let cast = cast(
            30,
            vec![
                part(1, 0..300, 1.0),
                part(4, 0..80, 0.5),
                part(2, 100..180, 1.3),
                part(7, 200..300, 0.3),
            ],
        );
        let joined = joining().join(&cast, &[id(7), id(4), id(2)]).unwrap();
        assert_eq!(ids(&joined), [1, 2]);
        assert_eq!(joined.candidate(id(2)).unwrap().pose_count(), 260);
        assert_eq!(part_ids(joined.join_of(id(2)).unwrap()), [2, 4, 7]);
        assert_eq!(joined.candidate(id(4)), None);
        assert_eq!(joined.candidate(id(7)), None);
    }

    #[test]
    fn keeps_the_pose_with_more_reliable_keypoints_where_parts_overlap() {
        // Part 1 is found weakly from sample 130, part 3 well from sample 120.
        let first = track_of(1, 0..150, |index| {
            if index < 130 {
                pose_at(0.5, 0.8)
            } else {
                weak_copy(0.5)
            }
        });
        let second = track_of(3, 120..300, |_| pose_at(1.3, 0.8));
        let join = CandidateJoin::new(vec![second, first]).unwrap();
        assert_eq!(join.overlap_count(), 30);
        let joined = join.joined_track(threshold());
        assert_eq!(joined.id(), id(1));
        assert_eq!(joined.pose_count(), 300, "each overlapping sample once");
        assert_eq!(
            joined.pose_at(at(125)),
            Some(&pose_at(0.5, 0.8)),
            "a tie goes to the part with the smaller track id"
        );
        assert_eq!(joined.pose_at(at(140)), Some(&pose_at(1.3, 0.8)));
        assert_eq!(joined.pose_at(at(100)), Some(&pose_at(0.5, 0.8)));
        assert_eq!(joined.pose_at(at(200)), Some(&pose_at(1.3, 0.8)));
    }

    #[test]
    fn keeps_the_more_confident_pose_where_overlapping_parts_have_as_many_reliable_keypoints() {
        let unsure = track_of(2, 0..10, |_| pose_with_confidence(0.5, 0.8, 0.6));
        let sure = track_of(6, 5..20, |_| pose_with_confidence(1.3, 0.8, 0.9));
        let join = CandidateJoin::new(vec![unsure, sure]).unwrap();
        let joined = join.joined_track(threshold());
        assert_eq!(join.overlap_count(), 5);
        assert_eq!(
            joined.pose_at(at(7)),
            Some(&pose_with_confidence(1.3, 0.8, 0.9))
        );
        assert_eq!(
            joined.pose_at(at(2)),
            Some(&pose_with_confidence(0.5, 0.8, 0.6))
        );
    }

    #[test]
    fn counts_a_sample_where_three_parts_overlap_once() {
        let join = CandidateJoin::new(vec![
            track_of(0, 0..3, |_| pose_at(0.5, 0.8)),
            track_of(1, 2..4, |_| pose_at(1.0, 0.8)),
            track_of(2, 2..3, |_| pose_at(1.5, 0.8)),
        ])
        .unwrap();
        assert_eq!(join.overlap_count(), 1);
        assert_eq!(join.joined_track(threshold()).pose_count(), 4);
    }

    #[test]
    fn the_reference_dancer_joined_to_others_becomes_the_joined_candidate() {
        let mut cast = cut_cast();
        cast.choose_reference_dancer(id(5)).unwrap();
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        assert_eq!(joined.reference_dancer(), id(2));
        assert_eq!(joined.choreography().pose_count(), 270);
    }

    #[test]
    fn separating_a_joined_candidate_gives_back_the_cast_as_it_was() {
        let cast = cut_cast()
            .with_reference_mirroring(ReferenceMirroring::AsIs)
            .with_video_title(Some(VideoTitle::new("Final").unwrap()))
            .with_extraction_time(Some(ExtractionTime::from_unix_secs(1_798_000_000)))
            .with_last_danced(Some(LastDanced::from_unix_secs(1_799_000_000).unwrap()));
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        assert_eq!(joined.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(joined.video_title(), cast.video_title());
        assert_eq!(joined.extraction_time(), cast.extraction_time());
        assert_eq!(joined.last_danced(), cast.last_danced());
        let separated = joining().separate(&joined, id(2)).unwrap();
        assert_eq!(separated, cast);
        assert_eq!(separated.joins(), &[]);
    }

    fn lineup(ids: &[u32]) -> crate::DancerLineup {
        crate::DancerLineup::new(ids.iter().copied().map(id).collect()).unwrap()
    }

    #[test]
    fn players_whose_dancers_are_joined_follow_the_joined_candidate() {
        let cast = cut_cast()
            .with_dancer_lineup(Some(lineup(&[5, 1, 2])))
            .unwrap();
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        assert_eq!(joined.dancer_lineup(), Some(&lineup(&[2, 1, 2])));
        let separated = joining().separate(&joined, id(2)).unwrap();
        assert_eq!(
            separated.dancer_lineup(),
            Some(&lineup(&[2, 1, 2])),
            "on the part with the joined candidate's track id"
        );
        let plain = joining().join(&cut_cast(), &[id(2), id(5)]).unwrap();
        assert_eq!(plain.dancer_lineup(), None, "no line-up stays none");
    }

    #[test]
    fn separating_the_reference_dancer_leaves_it_on_the_part_with_its_track_id() {
        let mut cast = cut_cast();
        cast.choose_reference_dancer(id(5)).unwrap();
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        let separated = joining().separate(&joined, id(2)).unwrap();
        assert_eq!(ids(&separated), [1, 5, 2]);
        assert_eq!(separated.reference_dancer(), id(2));
    }

    #[test]
    fn separating_a_joined_candidate_keeps_the_other_joins() {
        let cast = cast(
            30,
            vec![
                part(1, 0..100, 1.0),
                part(3, 100..300, 1.5),
                part(2, 0..120, 0.5),
                part(5, 150..300, 0.3),
            ],
        );
        let once = joining().join(&cast, &[id(1), id(3)]).unwrap();
        let twice = joining().join(&once, &[id(2), id(5)]).unwrap();
        assert_eq!(twice.joins().len(), 2);
        let separated = joining().separate(&twice, id(2)).unwrap();
        assert_eq!(separated, once);
    }

    #[test]
    fn joining_a_joined_candidate_with_another_takes_all_their_parts_together() {
        let cast = cast(
            30,
            vec![
                part(1, 0..300, 1.0),
                part(2, 0..80, 0.5),
                part(5, 100..180, 1.3),
                part(7, 200..300, 0.3),
            ],
        );
        let first = joining().join(&cast, &[id(2), id(5)]).unwrap();
        let both = joining().join(&first, &[id(7), id(2)]).unwrap();
        assert_eq!(both.joins().len(), 1);
        assert_eq!(part_ids(both.join_of(id(2)).unwrap()), [2, 5, 7]);
        assert_eq!(both.candidate(id(2)).unwrap().pose_count(), 260);
        let separated = joining().separate(&both, id(2)).unwrap();
        assert_eq!(separated, cast, "every part comes back at once");
    }

    #[test]
    fn refuses_to_join_fewer_than_two_different_candidates() {
        let cast = cut_cast();
        assert_eq!(
            joining().join(&cast, &[id(2)]),
            Err(CandidateJoinError::TooFewParts)
        );
        assert_eq!(
            joining().join(&cast, &[id(2), id(2)]),
            Err(CandidateJoinError::TooFewParts)
        );
        assert_eq!(
            joining().join(&cast, &[]),
            Err(CandidateJoinError::TooFewParts)
        );
    }

    #[test]
    fn refuses_to_join_somebody_who_is_not_a_candidate() {
        let cast = cut_cast();
        assert_eq!(
            joining().join(&cast, &[id(2), id(9)]),
            Err(CandidateJoinError::UnknownCandidate(id(9)))
        );
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        assert_eq!(
            joining().join(&joined, &[id(1), id(5)]),
            Err(CandidateJoinError::UnknownCandidate(id(5))),
            "a part is no candidate any more"
        );
    }

    #[test]
    fn refuses_to_separate_a_candidate_that_joins_nothing() {
        let cast = cut_cast();
        assert_eq!(
            joining().separate(&cast, id(1)),
            Err(CandidateJoinError::NotJoined(id(1)))
        );
        assert_eq!(
            joining().separate(&cast, id(9)),
            Err(CandidateJoinError::UnknownCandidate(id(9)))
        );
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        assert_eq!(
            joining().separate(&joined, id(5)),
            Err(CandidateJoinError::UnknownCandidate(id(5)))
        );
    }

    #[test]
    fn a_join_needs_two_parts_with_their_own_track_ids() {
        assert_eq!(
            CandidateJoin::new(vec![part(1, 0..3, 0.5)]),
            Err(CandidateJoinError::TooFewParts)
        );
        assert_eq!(
            CandidateJoin::new(Vec::new()),
            Err(CandidateJoinError::TooFewParts)
        );
        assert_eq!(
            CandidateJoin::new(vec![part(4, 0..3, 0.5), part(4, 5..8, 1.0)]),
            Err(CandidateJoinError::DuplicatePart(id(4)))
        );
        let join = CandidateJoin::new(vec![part(4, 0..3, 0.5), part(1, 5..8, 1.0)]).unwrap();
        assert_eq!(join.id(), id(1));
        assert_eq!(part_ids(&join), [1, 4]);
        assert!(join.contains(id(4)));
        assert!(!join.contains(id(2)));
    }

    #[test]
    fn joins_groups_named_by_the_tracks_they_had_before() {
        let cast = cast(
            30,
            vec![
                part(1, 0..300, 1.0),
                part(2, 0..80, 0.5),
                part(5, 100..180, 1.3),
                part(7, 200..300, 0.3),
            ],
        );
        let joined = joining().join_groups(
            cast.clone(),
            &[vec![id(2), id(5)], vec![id(5), id(7), id(9)], vec![id(1)]],
        );
        assert_eq!(ids(&joined), [1, 2]);
        assert_eq!(part_ids(joined.join_of(id(2)).unwrap()), [2, 5, 7]);
        assert_eq!(joining().join_groups(cast.clone(), &[]), cast);
        assert_eq!(
            joining().join_groups(cast.clone(), &[vec![id(9), id(2)]]),
            cast,
            "a group of one candidate joins nothing"
        );
    }

    #[test]
    fn a_brief_candidate_joined_to_another_may_be_offered() {
        // A minute of video: the dancer split into two parts of 4 s, each below the 6 s needed.
        let cast = cast(
            60,
            vec![
                part(1, 0..600, 1.0),
                part(2, 0..40, 0.5),
                part(5, 300..340, 1.3),
            ],
        );
        let detector = DanceSegmentDetector::new(threshold());
        let brief = BriefCandidates::of(&cast, detector, ScreenTimeThreshold::default());
        assert!(brief.contains(id(2)) && brief.contains(id(5)));
        let joined = joining().join(&cast, &[id(2), id(5)]).unwrap();
        let brief = BriefCandidates::of(&joined, detector, ScreenTimeThreshold::default());
        assert!(brief.is_empty(), "{brief:?}");
    }

    #[test]
    fn explains_each_failure() {
        assert!(
            CandidateJoinError::TooFewParts
                .to_string()
                .contains("two different")
        );
        assert!(
            CandidateJoinError::DuplicatePart(id(3))
                .to_string()
                .contains("#3")
        );
        assert_eq!(
            CandidateJoinError::UnknownCandidate(id(4)).to_string(),
            "no candidate is called #4"
        );
        assert!(
            CandidateJoinError::NotJoined(id(5))
                .to_string()
                .contains("cannot be separated")
        );
    }
}
