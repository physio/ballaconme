//! Choice carry-over: moving the teacher's choices from a stored cast to the cast of a
//! re-analysis of the same video.

use core::fmt;

use body::{BodyBox, Confidence};

use crate::{CandidateJoin, CandidateJoining, Cast, DancerLineup, PersonTrack, TrackId};

/// When a person track of the previous cast is carried over to a candidate of the fresh one:
///
/// - the **carry-over overlap**: two poses at the same timestamp show the same person when the
///   intersection over union of their body boxes is at least this (0.5 by default);
/// - the **carry-over share**: the candidate must show the same person in at least this share of
///   the track's poses (0.5 by default).
///
/// Both lie in (0, 1].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarryOverLimits {
    overlap: f32,
    share: f32,
}

/// Why carry-over limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CarryOverLimitsError {
    /// The carry-over overlap is not in (0, 1]. Holds the value.
    Overlap(f32),
    /// The carry-over share is not in (0, 1]. Holds the value.
    Share(f32),
}

impl fmt::Display for CarryOverLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Overlap(value) => write!(
                f,
                "a carry-over overlap must be more than 0 and at most 1, not {value}"
            ),
            Self::Share(value) => write!(
                f,
                "a carry-over share must be more than 0 and at most 1, not {value}"
            ),
        }
    }
}

impl std::error::Error for CarryOverLimitsError {}

impl CarryOverLimits {
    /// The carry-over overlap used by default.
    pub const DEFAULT_OVERLAP: f32 = 0.5;
    /// The carry-over share used by default.
    pub const DEFAULT_SHARE: f32 = 0.5;
    /// The limits used by default.
    pub const DEFAULT: Self = Self {
        overlap: Self::DEFAULT_OVERLAP,
        share: Self::DEFAULT_SHARE,
    };

    /// Limits of a carry-over overlap of `overlap` and a carry-over share of `share`.
    ///
    /// # Errors
    ///
    /// Returns [`CarryOverLimitsError::Overlap`] or [`CarryOverLimitsError::Share`] when the
    /// value is not more than 0 and at most 1.
    pub fn new(overlap: f32, share: f32) -> Result<Self, CarryOverLimitsError> {
        let valid = |value: f32| value > 0.0 && value <= 1.0;
        if !valid(overlap) {
            return Err(CarryOverLimitsError::Overlap(overlap));
        }
        if !valid(share) {
            return Err(CarryOverLimitsError::Share(share));
        }
        Ok(Self { overlap, share })
    }

    /// The carry-over overlap.
    #[must_use]
    pub const fn overlap(self) -> f32 {
        self.overlap
    }

    /// The carry-over share.
    #[must_use]
    pub const fn share(self) -> f32 {
        self.share
    }
}

impl Default for CarryOverLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Which of the teacher's choices a re-analysis carried over to the fresh cast, and which it
/// dropped. The reference mirroring is always carried over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarriedOver {
    reference_dancer: bool,
    joins_kept: usize,
    joins_dropped: usize,
    player_dancers_dropped: usize,
}

impl CarriedOver {
    /// What was carried over: whether the reference dancer was, and how many candidate joins
    /// were made again and how many were dropped.
    #[must_use]
    pub const fn new(reference_dancer: bool, joins_kept: usize, joins_dropped: usize) -> Self {
        Self {
            reference_dancer,
            joins_kept,
            joins_dropped,
            player_dancers_dropped: 0,
        }
    }

    /// The same report, with `dropped` player's dancers of the dancer line-up not carried
    /// over.
    #[must_use]
    pub const fn with_player_dancers_dropped(mut self, dropped: usize) -> Self {
        self.player_dancers_dropped = dropped;
        self
    }

    /// Whether the reference dancer was carried over; if not, the fresh cast's proposed
    /// candidate is the reference dancer.
    #[must_use]
    pub const fn reference_dancer(self) -> bool {
        self.reference_dancer
    }

    /// How many candidate joins were carried over: made again on the fresh cast, or not needed
    /// since their parts became one candidate.
    #[must_use]
    pub const fn joins_kept(self) -> usize {
        self.joins_kept
    }

    /// How many candidate joins were dropped, fewer than two of their parts being found again.
    #[must_use]
    pub const fn joins_dropped(self) -> usize {
        self.joins_dropped
    }

    /// How many players of the dancer line-up had their dancer dropped, not found again: they
    /// follow the reference dancer instead. Zero without a line-up.
    #[must_use]
    pub const fn player_dancers_dropped(self) -> usize {
        self.player_dancers_dropped
    }

    /// Whether every choice was carried over.
    #[must_use]
    pub const fn all(self) -> bool {
        self.reference_dancer && self.joins_dropped == 0 && self.player_dancers_dropped == 0
    }
}

/// Carries the teacher's choices over from the previous cast of a video to the fresh cast of
/// its re-analysis, whose person tracks are numbered and cut anew.
///
/// A person track of the previous cast is carried over to the fresh candidate that shows the same
/// person (body boxes overlapping by at least the carry-over overlap at the same timestamp) in
/// the most of its poses, when that is at least the carry-over share of them; otherwise it is
/// not carried over.
///
/// - The **reference dancer** goes to the candidate its track is carried over to, or, for a
///   joined candidate whose whole track is not, the one its largest part that is goes to.
///   Otherwise the fresh cast's proposed candidate stays the reference dancer.
/// - Each of the teacher's **candidate joins** is made again of the candidates its parts are
///   carried over to, when at least two of its parts are; parts carried over to one candidate
///   need no join. A join with fewer parts carried over is dropped. **Automatic joins** are not
///   carried over: the fresh cast was re-linked anew.
/// - Two tracks **kept apart** stay kept apart: each is carried over to a fresh person track as
///   it was before any join (a candidate that joins nothing, or a part), by the same rule; when
///   both go to parts of one automatic join, that join is separated first.
/// - Each player's dancer of the **dancer line-up** goes to the candidate their dancer is carried
///   over to, as the reference dancer does, then to the joined candidate it may be part of. A
///   player whose dancer is not carried over follows the reference dancer of the result.
/// - The **reference mirroring** is kept.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChoiceCarryOver {
    threshold: Confidence,
    limits: CarryOverLimits,
}

impl ChoiceCarryOver {
    /// Carry-over with the default limits, trusting only keypoints reliable under the pose
    /// model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self {
            threshold,
            limits: CarryOverLimits::DEFAULT,
        }
    }

    /// The same carry-over with `limits`.
    #[must_use]
    pub const fn with_limits(mut self, limits: CarryOverLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The carry-over limits.
    #[must_use]
    pub const fn limits(self) -> CarryOverLimits {
        self.limits
    }

    /// `fresh` with the choices of `previous` carried over, and what was.
    #[must_use]
    pub fn carry_over(&self, previous: &Cast, fresh: Cast) -> (Cast, CarriedOver) {
        let fresh = self.kept_apart_carried_over(previous, fresh);
        let mut cast = fresh.with_reference_mirroring(previous.reference_mirroring());
        let reference = self.candidate_counterpart(previous, previous.reference_dancer(), &cast);
        let lineup: Option<Vec<Option<TrackId>>> = previous.dancer_lineup().map(|lineup| {
            lineup
                .dancers()
                .iter()
                .map(|&dancer| self.candidate_counterpart(previous, dancer, &cast))
                .collect()
        });
        if let Some(id) = reference {
            let chosen = cast.choose_reference_dancer(id);
            debug_assert!(chosen.is_ok(), "a counterpart is a fresh candidate");
        }
        let mut groups: Vec<Vec<TrackId>> = Vec::new();
        let mut dropped = 0;
        let mut kept = 0;
        for join in previous.joins().iter().filter(|join| !join.is_automatic()) {
            let mut ids: Vec<TrackId> = join
                .parts()
                .iter()
                .filter_map(|part| self.counterpart(part, &cast))
                .collect();
            if ids.len() < 2 {
                dropped += 1;
                continue;
            }
            kept += 1;
            ids.sort_unstable();
            ids.dedup();
            // Parts that all went to one candidate are one person already.
            if ids.len() >= 2 {
                groups.push(ids);
            }
        }
        let cast = CandidateJoining::new(self.threshold).join_groups(cast, &groups);
        let player_dancers_dropped = lineup
            .iter()
            .flatten()
            .filter(|counterpart| counterpart.is_none())
            .count();
        let lineup = lineup.and_then(|dancers| {
            // Joined candidates take their parts' place; a dancer not found follows the
            // reference dancer.
            let dancers = dancers
                .into_iter()
                .map(|dancer| {
                    dancer
                        .and_then(|id| cast.candidate_with(id))
                        .unwrap_or_else(|| cast.reference_dancer())
                })
                .collect();
            DancerLineup::new(dancers).ok()
        });
        let mut cast = cast;
        let chosen = cast.choose_dancer_lineup(lineup);
        debug_assert!(chosen.is_ok(), "every player's dancer is a fresh candidate");
        let report = CarriedOver::new(reference.is_some(), kept, dropped)
            .with_player_dancers_dropped(player_dancers_dropped);
        (cast, report)
    }

    /// `fresh` with the tracks `previous` keeps apart carried over and kept apart: an automatic
    /// join of `fresh` that two of them are carried over to is separated.
    fn kept_apart_carried_over(&self, previous: &Cast, fresh: Cast) -> Cast {
        if previous.kept_apart().is_empty() {
            return fresh;
        }
        let previous_tracks = previous.separated_tracks();
        let find = |id: TrackId| previous_tracks.iter().find(|track| track.id() == id);
        let mut cast = fresh;
        let mut kept_apart: Vec<(TrackId, TrackId)> = cast.kept_apart().to_vec();
        for &(a, b) in previous.kept_apart() {
            let (Some(a), Some(b)) = (find(a), find(b)) else {
                continue;
            };
            let fresh_tracks = cast.separated_tracks();
            let (Some(a), Some(b)) = (
                self.counterpart_in(a, &fresh_tracks),
                self.counterpart_in(b, &fresh_tracks),
            ) else {
                continue;
            };
            if a == b {
                continue;
            }
            if let Some(joined) = cast.candidate_with(a)
                && cast.candidate_with(b) == Some(joined)
                && cast
                    .join_of(joined)
                    .is_some_and(CandidateJoin::is_automatic)
            {
                let separated = CandidateJoining::new(self.threshold).separate_keeping_apart(
                    &cast,
                    joined,
                    &[],
                );
                debug_assert!(separated.is_ok(), "an automatic join can be separated");
                cast = separated.unwrap_or(cast);
            }
            kept_apart.push((a, b));
        }
        cast.with_kept_apart(kept_apart)
    }

    /// The fresh candidate the candidate `id` of `previous` is carried over to, if any: the
    /// one its track is carried over to, or, for a joined candidate whose whole track is not,
    /// the one its largest part carried over is.
    fn candidate_counterpart(&self, previous: &Cast, id: TrackId, fresh: &Cast) -> Option<TrackId> {
        let track = previous.candidate(id)?;
        if let Some(id) = self.counterpart(track, fresh) {
            return Some(id);
        }
        let mut parts: Vec<&PersonTrack> = previous
            .join_of(track.id())
            .map_or_else(Vec::new, |join| join.parts().iter().collect());
        parts.sort_by_key(|part| core::cmp::Reverse(part.pose_count()));
        parts
            .into_iter()
            .find_map(|part| self.counterpart(part, fresh))
    }

    /// The fresh candidate `track` is carried over to, if any.
    fn counterpart(&self, track: &PersonTrack, fresh: &Cast) -> Option<TrackId> {
        self.counterpart_in(track, fresh.candidates())
    }

    /// The track of `fresh` that `track` is carried over to, if any.
    fn counterpart_in(&self, track: &PersonTrack, fresh: &[PersonTrack]) -> Option<TrackId> {
        let (best, shared) = fresh
            .iter()
            .map(|candidate| (candidate.id(), self.shared_poses(track, candidate)))
            .fold(
                None,
                |best: Option<(TrackId, usize)>, (id, shared)| match best {
                    Some((_, most)) if most >= shared => best,
                    _ => Some((id, shared)),
                },
            )?;
        #[expect(clippy::cast_precision_loss, reason = "pose counts are far below 2^23")]
        let enough = shared > 0 && shared as f32 >= self.limits.share * track.pose_count() as f32;
        enough.then_some(best)
    }

    /// How many poses of `track` `candidate` shows the same person in.
    fn shared_poses(&self, track: &PersonTrack, candidate: &PersonTrack) -> usize {
        track
            .poses()
            .iter()
            .filter(|(at, pose)| {
                let (Some(own), Some(other)) = (
                    BodyBox::of(pose, self.threshold),
                    candidate
                        .pose_at(*at)
                        .and_then(|other| BodyBox::of(other, self.threshold)),
                ) else {
                    return false;
                };
                own.intersection_over_union(other) >= self.limits.overlap
            })
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, threshold, video_of_secs};
    use crate::{ReferenceMirroring, Timestamp};
    use body::Pose;

    fn at(index: u64) -> Timestamp {
        Timestamp::from_millis(index * 100)
    }

    /// A track `id` standing at `x(index)` at each sample `indices` of a 100 ms timeline.
    fn track(id: u32, indices: core::ops::Range<u64>, x: impl Fn(u64) -> f32) -> PersonTrack {
        let poses: Vec<(Timestamp, Pose)> = indices
            .map(|index| (at(index), pose_at(x(index), 0.8)))
            .collect();
        PersonTrack::new(TrackId::new(id), poses).unwrap()
    }

    /// A 10 s cast at 10 fps of `tracks`, `reference` chosen.
    fn cast(tracks: Vec<PersonTrack>, reference: u32) -> Cast {
        Cast::with_reference_dancer(
            video_of_secs(10),
            rate(10.0),
            (0..100).map(at).collect(),
            tracks,
            TrackId::new(reference),
        )
        .unwrap()
    }

    fn carry_over() -> ChoiceCarryOver {
        ChoiceCarryOver::new(threshold())
    }

    /// A 10 s cast at 10 fps whose single candidate is `parts` joined by re-linking.
    fn relinked(parts: Vec<PersonTrack>) -> Cast {
        let join = CandidateJoin::automatic(parts).unwrap();
        let joined = join.joined_track(threshold());
        Cast::new(
            video_of_secs(10),
            rate(10.0),
            (0..100).map(at).collect(),
            vec![joined],
        )
        .unwrap()
        .with_joins(vec![join])
        .unwrap()
    }

    /// The same dancer before (0–4 s) and after (6–10 s) a camera cut, as tracks `a` and `b`.
    fn split_dancer(a: u32, b: u32) -> Vec<PersonTrack> {
        vec![track(a, 0..40, |_| 0.5), track(b, 60..100, |_| 0.5)]
    }

    #[test]
    fn does_not_carry_an_automatic_join_over_to_the_fresh_cast() {
        let previous = relinked(split_dancer(3, 4));
        let fresh = cast(split_dancer(0, 1), 0);
        let (carried, report) = carry_over().carry_over(&previous, fresh.clone());
        assert_eq!(carried.joins(), &[], "re-linking decides anew");
        assert_eq!(carried.candidates(), fresh.candidates());
        assert_eq!(report.joins_dropped(), 0, "no teacher's join was lost");
    }

    #[test]
    fn keeps_apart_the_tracks_the_teacher_kept_apart_separating_a_fresh_automatic_join() {
        let previous =
            cast(split_dancer(3, 4), 3).with_kept_apart(vec![(TrackId::new(3), TrackId::new(4))]);
        let fresh = relinked(split_dancer(0, 1));
        assert_eq!(fresh.candidates().len(), 1);
        let (carried, _) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.candidates().len(), 2, "separated again");
        assert_eq!(carried.joins(), &[]);
        assert_eq!(carried.kept_apart(), &[(TrackId::new(0), TrackId::new(1))]);
    }

    #[test]
    fn keeps_apart_tracks_the_fresh_cast_did_not_join_and_drops_those_found_nowhere() {
        let previous = cast(
            vec![
                track(3, 0..40, |_| 0.5),
                track(4, 60..100, |_| 0.5),
                track(5, 0..100, |_| 1.6),
            ],
            3,
        )
        .with_kept_apart(vec![
            (TrackId::new(3), TrackId::new(4)),
            (TrackId::new(4), TrackId::new(5)),
        ]);
        let fresh = cast(split_dancer(0, 1), 0);
        let (carried, _) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.candidates().len(), 2);
        assert_eq!(
            carried.kept_apart(),
            &[(TrackId::new(0), TrackId::new(1))],
            "track 5 has no counterpart"
        );
    }

    #[test]
    fn leaves_a_fresh_automatic_join_alone_without_tracks_kept_apart_in_it() {
        let previous = cast(split_dancer(3, 4), 3);
        let fresh = relinked(split_dancer(0, 1));
        let (carried, _) = carry_over().carry_over(&previous, fresh.clone());
        assert_eq!(carried.joins(), fresh.joins());
        assert_eq!(carried.kept_apart(), &[]);
    }

    #[test]
    fn carries_the_reference_dancer_and_the_mirroring_over_to_the_same_person() {
        let previous = cast(
            vec![track(3, 0..100, |_| 0.5), track(7, 0..100, |_| 1.2)],
            7,
        )
        .with_reference_mirroring(ReferenceMirroring::AsIs);
        let fresh = cast(
            vec![track(0, 0..100, |_| 1.2), track(1, 0..100, |_| 0.5)],
            0,
        );
        let fresh = fresh.with_reference_mirroring(ReferenceMirroring::Mirrored);
        let (carried, report) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.reference_dancer(), TrackId::new(0));
        assert_eq!(carried.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(report, CarriedOver::new(true, 0, 0));
        assert!(report.all());
    }

    #[test]
    fn carries_a_mixed_track_over_to_the_person_it_shows_the_most() {
        // The stored track followed the dancer on the left for 3 s, then the one on the right.
        let mixed = |index: u64| if index < 30 { 0.5 } else { 1.2 };
        let previous = cast(
            vec![
                track(3, 0..100, mixed),
                track(4, 0..100, |index| if index < 30 { 1.2 } else { 0.5 }),
            ],
            3,
        );
        let fresh = cast(
            vec![track(0, 0..100, |_| 0.5), track(1, 0..100, |_| 1.2)],
            0,
        );
        let (carried, report) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.reference_dancer(), TrackId::new(1));
        assert!(report.reference_dancer());
    }

    #[test]
    fn drops_a_reference_dancer_found_nowhere_in_the_fresh_cast() {
        let previous = cast(
            vec![track(3, 0..100, |_| 0.5), track(7, 0..100, |_| 1.6)],
            7,
        );
        let fresh = cast(vec![track(0, 0..100, |_| 0.5)], 0);
        let (carried, report) = carry_over().carry_over(&previous, fresh);
        assert_eq!(
            carried.reference_dancer(),
            TrackId::new(0),
            "the proposed candidate"
        );
        assert_eq!(report, CarriedOver::new(false, 0, 0));
        assert!(!report.all());
    }

    #[test]
    fn needs_the_same_person_in_the_share_of_the_poses() {
        // The fresh candidate shows the dancer for 4 s of her 10.
        let previous = cast(vec![track(3, 0..100, |_| 0.5)], 3);
        let fresh = || cast(vec![track(0, 0..40, |_| 0.5), track(1, 0..100, |_| 1.4)], 1);
        let (carried, report) = carry_over().carry_over(&previous, fresh());
        assert!(!report.reference_dancer());
        assert_eq!(carried.reference_dancer(), TrackId::new(1));
        let lenient = CarryOverLimits::new(0.5, 0.4).unwrap();
        let (carried, report) = carry_over()
            .with_limits(lenient)
            .carry_over(&previous, fresh());
        assert!(report.reference_dancer());
        assert_eq!(carried.reference_dancer(), TrackId::new(0));
    }

    #[test]
    fn needs_body_boxes_overlapping_by_the_carry_over_overlap() {
        // A step to the side: the body boxes overlap by about a third.
        let previous = cast(vec![track(3, 0..100, |_| 0.5)], 3);
        let fresh = || cast(vec![track(0, 0..100, |_| 0.63)], 0);
        assert!(
            !carry_over()
                .carry_over(&previous, fresh())
                .1
                .reference_dancer()
        );
        let loose = CarryOverLimits::new(0.3, 0.5).unwrap();
        let carried = carry_over()
            .with_limits(loose)
            .carry_over(&previous, fresh());
        assert!(carried.1.reference_dancer());
    }

    /// A cast where the teacher joined the dancer filmed at 0.5 until 5 s and at 1.0 after a
    /// camera cut (2 and 5), chose her, and left someone at 1.6 (8) apart.
    fn joined_cast() -> Cast {
        let tracks = vec![
            track(2, 0..50, |_| 0.5),
            track(5, 50..100, |_| 1.0),
            track(8, 0..100, |_| 1.6),
        ];
        CandidateJoining::new(threshold())
            .join(&cast(tracks, 2), &[TrackId::new(2), TrackId::new(5)])
            .unwrap()
    }

    #[test]
    fn makes_the_teachers_join_again_on_the_fresh_candidates() {
        let fresh = cast(
            vec![
                track(0, 0..100, |_| 1.6),
                track(1, 0..50, |_| 0.5),
                track(4, 50..100, |_| 1.0),
            ],
            0,
        );
        let (carried, report) = carry_over().carry_over(&joined_cast(), fresh);
        assert_eq!(report, CarriedOver::new(true, 1, 0));
        let join = carried.join_of(TrackId::new(1)).expect("joined again");
        let parts: Vec<TrackId> = join.parts().iter().map(PersonTrack::id).collect();
        assert_eq!(parts, [TrackId::new(1), TrackId::new(4)]);
        assert_eq!(
            carried.reference_dancer(),
            TrackId::new(1),
            "the joined candidate"
        );
        assert_eq!(carried.candidates().len(), 2);
    }

    #[test]
    fn a_join_whose_parts_became_one_candidate_needs_no_join() {
        let fresh = cast(
            vec![
                track(0, 0..100, |index| if index < 50 { 0.5 } else { 1.0 }),
                track(1, 0..100, |_| 1.6),
            ],
            1,
        );
        let (carried, report) = carry_over().carry_over(&joined_cast(), fresh);
        assert_eq!(report, CarriedOver::new(true, 1, 0));
        assert_eq!(carried.joins(), []);
        assert_eq!(carried.reference_dancer(), TrackId::new(0));
    }

    #[test]
    fn drops_a_join_with_fewer_than_two_parts_found_again() {
        // The fresh extraction found the dancer only before the cut.
        let fresh = cast(vec![track(0, 0..100, |_| 1.6), track(1, 0..50, |_| 0.5)], 0);
        let (carried, report) = carry_over().carry_over(&joined_cast(), fresh);
        assert_eq!(report, CarriedOver::new(true, 0, 1));
        assert!(!report.all());
        assert_eq!(carried.joins(), []);
        assert_eq!(
            carried.reference_dancer(),
            TrackId::new(1),
            "the joined reference dancer, through her largest part found again"
        );
    }

    fn lineup(ids: &[u32]) -> DancerLineup {
        DancerLineup::new(ids.iter().copied().map(TrackId::new).collect()).unwrap()
    }

    #[test]
    fn carries_each_players_dancer_over_to_the_same_person() {
        let previous = cast(
            vec![track(3, 0..100, |_| 0.5), track(7, 0..100, |_| 1.2)],
            3,
        )
        .with_dancer_lineup(Some(lineup(&[3, 7, 7])))
        .unwrap();
        let fresh = cast(
            vec![track(0, 0..100, |_| 1.2), track(1, 0..100, |_| 0.5)],
            0,
        );
        let (carried, report) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.dancer_lineup(), Some(&lineup(&[1, 0, 0])));
        assert_eq!(carried.reference_dancer(), TrackId::new(1));
        assert_eq!(report.player_dancers_dropped(), 0);
        assert!(report.all());
    }

    #[test]
    fn a_player_whose_dancer_is_found_nowhere_follows_the_reference_dancer() {
        let previous = cast(
            vec![track(3, 0..100, |_| 0.5), track(7, 0..100, |_| 1.6)],
            3,
        )
        .with_dancer_lineup(Some(lineup(&[3, 7])))
        .unwrap();
        let fresh = cast(
            vec![track(0, 0..100, |_| 0.5), track(1, 0..100, |_| 1.0)],
            1,
        );
        let (carried, report) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.reference_dancer(), TrackId::new(0));
        assert_eq!(carried.dancer_lineup(), Some(&lineup(&[0, 0])));
        assert_eq!(report.player_dancers_dropped(), 1);
        assert!(report.reference_dancer());
        assert!(!report.all(), "the teacher is told");
    }

    #[test]
    fn carries_no_line_up_when_there_was_none() {
        let previous = cast(vec![track(3, 0..100, |_| 0.5)], 3);
        let fresh = cast(vec![track(0, 0..100, |_| 0.5)], 0);
        let (carried, report) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.dancer_lineup(), None);
        assert_eq!(report.player_dancers_dropped(), 0);
    }

    #[test]
    fn a_players_dancer_joined_again_follows_the_joined_candidate() {
        let previous = joined_cast()
            .with_dancer_lineup(Some(lineup(&[2, 8])))
            .unwrap();
        let fresh = cast(
            vec![
                track(0, 0..100, |_| 1.6),
                track(1, 0..50, |_| 0.5),
                track(4, 50..100, |_| 1.0),
            ],
            0,
        );
        let (carried, report) = carry_over().carry_over(&previous, fresh);
        assert_eq!(carried.dancer_lineup(), Some(&lineup(&[1, 0])));
        assert_eq!(report.player_dancers_dropped(), 0);
        let fresh_parts = cast(
            vec![track(0, 0..100, |_| 1.6), track(4, 50..100, |_| 1.0)],
            0,
        );
        let (carried, report) = carry_over().carry_over(&previous, fresh_parts);
        assert_eq!(
            carried.dancer_lineup(),
            Some(&lineup(&[4, 0])),
            "through her largest part found again"
        );
        assert_eq!(report.player_dancers_dropped(), 0);
        assert_eq!(report.joins_dropped(), 1);
    }

    #[test]
    fn validates_the_carry_over_limits() {
        assert_eq!(CarryOverLimits::default(), CarryOverLimits::DEFAULT);
        assert_eq!(CarryOverLimits::DEFAULT.overlap(), 0.5);
        assert_eq!(CarryOverLimits::DEFAULT.share(), 0.5);
        assert_eq!(carry_over().limits(), CarryOverLimits::DEFAULT);
        assert!(CarryOverLimits::new(1.0, 1.0).is_ok());
        for bad in [0.0, -0.1, 1.01, f32::NAN, f32::INFINITY] {
            assert_eq!(
                CarryOverLimits::new(bad, 0.5)
                    .map_err(|error| matches!(error, CarryOverLimitsError::Overlap(_))),
                Err(true)
            );
            assert_eq!(
                CarryOverLimits::new(0.5, bad)
                    .map_err(|error| matches!(error, CarryOverLimitsError::Share(_))),
                Err(true)
            );
        }
        assert!(
            CarryOverLimitsError::Overlap(1.5)
                .to_string()
                .contains("1.5")
        );
        assert!(
            CarryOverLimitsError::Share(0.0)
                .to_string()
                .contains("share")
        );
    }
}
