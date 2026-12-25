//! Track stitching: joining the person tracks that person tracking split one person into.

use core::fmt;
use core::time::Duration;

use body::{Confidence, Pose};

use crate::pose_distance::{Located, pose_distance};
use crate::{
    CameraCuts, CandidateJoining, CandidateRanking, Cast, ClothingSignature, DuplicatePoses,
    PersonTrack, RepairedSwap, SwapLimits, SwapRepair, Timestamp, TrackId,
};

/// How far apart the two poses of a hand-over may be for track stitching to join their tracks.
///
/// - The **stitching gap**: at most this long between them (3 s by default).
/// - The **stitching shift**: their pose distance at most this many body sizes (0.3 by
///   default), plus the **shift growth** for each second between them (0.5 body sizes by
///   default), since a person moves on while unseen.
/// - The **stitching size ratio**: their body sizes, larger over smaller, at most this far apart
///   (2 by default): poses of one person change size with their arms and legs, but not twofold.
/// - The **ghost limit**: how long a ghost part of a track may last at most (1 s by default).
///
/// The limits are for one camera: no hand-over across a camera cut is ever plausible, since the
/// same person may then appear anywhere and someone else where they stood. Re-linking joins
/// tracks across camera cuts, by their clothes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StitchingLimits {
    max_gap: Duration,
    max_shift: f32,
    shift_growth: f32,
    max_size_ratio: f32,
    max_ghost: Duration,
}

/// Why stitching limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StitchingLimitsError {
    /// The stitching shift or the shift growth is negative or not finite. Holds the value.
    Shift(f32),
    /// The stitching size ratio is below 1 or not finite. Holds the value.
    SizeRatio(f32),
}

impl fmt::Display for StitchingLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shift(value) => write!(
                f,
                "a stitching shift must be a finite, non-negative number of body sizes, not {value}"
            ),
            Self::SizeRatio(value) => write!(
                f,
                "a stitching size ratio must be a finite number of at least 1, not {value}"
            ),
        }
    }
}

impl std::error::Error for StitchingLimitsError {}

impl StitchingLimits {
    /// The stitching gap used by default.
    pub const DEFAULT_MAX_GAP: Duration = Duration::from_secs(3);
    /// The stitching shift used by default, in body sizes.
    pub const DEFAULT_MAX_SHIFT: f32 = 0.3;
    /// The shift growth used by default, in body sizes per second.
    pub const DEFAULT_SHIFT_GROWTH: f32 = 0.5;
    /// The stitching size ratio used by default.
    pub const DEFAULT_MAX_SIZE_RATIO: f32 = 2.0;
    /// The ghost limit used by default.
    pub const DEFAULT_MAX_GHOST: Duration = Duration::from_secs(1);

    /// Limits of `max_gap` in time, `max_shift` body sizes plus `shift_growth` body sizes per
    /// second of the gap in place, and `max_size_ratio` in body size, with the default ghost
    /// limit.
    ///
    /// # Errors
    ///
    /// Returns [`StitchingLimitsError::Shift`] when `max_shift` or `shift_growth` is negative
    /// or not finite, and [`StitchingLimitsError::SizeRatio`] when `max_size_ratio` is below 1
    /// or not finite.
    pub fn new(
        max_gap: Duration,
        max_shift: f32,
        shift_growth: f32,
        max_size_ratio: f32,
    ) -> Result<Self, StitchingLimitsError> {
        for shift in [max_shift, shift_growth] {
            if !shift.is_finite() || shift < 0.0 {
                return Err(StitchingLimitsError::Shift(shift));
            }
        }
        if !max_size_ratio.is_finite() || max_size_ratio < 1.0 {
            return Err(StitchingLimitsError::SizeRatio(max_size_ratio));
        }
        Ok(Self {
            max_gap,
            max_shift,
            shift_growth,
            max_size_ratio,
            max_ghost: Self::DEFAULT_MAX_GHOST,
        })
    }

    /// The same limits with a ghost limit of `max_ghost`; zero trims no ghost part.
    #[must_use]
    pub const fn with_max_ghost(mut self, max_ghost: Duration) -> Self {
        self.max_ghost = max_ghost;
        self
    }

    /// The longest a ghost part of a track may last.
    #[must_use]
    pub const fn max_ghost(self) -> Duration {
        self.max_ghost
    }

    /// The longest time between the two poses of a hand-over.
    #[must_use]
    pub const fn max_gap(self) -> Duration {
        self.max_gap
    }

    /// The largest pose distance of a hand-over without a gap, in body sizes.
    #[must_use]
    pub const fn max_shift(self) -> f32 {
        self.max_shift
    }

    /// How much the largest pose distance grows for each second of the gap, in body sizes.
    #[must_use]
    pub const fn shift_growth(self) -> f32 {
        self.shift_growth
    }

    /// The largest ratio, larger over smaller, of the body sizes of a hand-over.
    #[must_use]
    pub const fn max_size_ratio(self) -> f32 {
        self.max_size_ratio
    }

    /// The largest pose distance of a hand-over `gap` long, in body sizes.
    #[must_use]
    pub fn allowed_shift(self, gap: Duration) -> f32 {
        self.max_shift + self.shift_growth * gap.as_secs_f32()
    }
}

impl Default for StitchingLimits {
    fn default() -> Self {
        Self {
            max_gap: Self::DEFAULT_MAX_GAP,
            max_shift: Self::DEFAULT_MAX_SHIFT,
            shift_growth: Self::DEFAULT_SHIFT_GROWTH,
            max_size_ratio: Self::DEFAULT_MAX_SIZE_RATIO,
            max_ghost: Self::DEFAULT_MAX_GHOST,
        }
    }
}

/// The person tracks after track stitching, and which tracks were joined into which.
#[derive(Debug, Clone, PartialEq)]
pub struct StitchedTracks {
    tracks: Vec<PersonTrack>,
    joins: Vec<(TrackId, TrackId)>,
    swaps: Vec<RepairedSwap>,
}

impl StitchedTracks {
    /// The tracks, in track id order.
    #[must_use]
    pub fn tracks(&self) -> &[PersonTrack] {
        &self.tracks
    }

    /// Takes the tracks, in track id order.
    #[must_use]
    pub fn into_tracks(self) -> Vec<PersonTrack> {
        self.tracks
    }

    /// Whether any two tracks were joined.
    #[must_use]
    pub fn joined_any(&self) -> bool {
        !self.joins.is_empty()
    }

    /// The identity swaps undone before joining, in the order they were undone.
    #[must_use]
    pub fn repaired_swaps(&self) -> &[RepairedSwap] {
        &self.swaps
    }

    /// Whether stitching changed anything: it undid an identity swap or joined two tracks.
    #[must_use]
    pub fn changed_any(&self) -> bool {
        self.joined_any() || !self.swaps.is_empty()
    }

    /// The track that the track `id`, as it was before stitching, is now part of: `id` itself
    /// when it was not joined into another one.
    #[must_use]
    pub fn stitched_id(&self, id: TrackId) -> TrackId {
        let mut current = id;
        while let Some(&(_, into)) = self.joins.iter().find(|(part, _)| *part == current) {
            current = into;
        }
        current
    }
}

/// Joins the person tracks of one person that person tracking split: it loses a person hidden
/// for longer than the track memory, and a person may move or change more between two sampled
/// frames than it allows.
///
/// Taken together in time, two tracks are the same person when:
/// - in every sampled frame where both have a pose, the two poses are duplicate poses: two
///   people seen at the same time, anywhere else, are never joined;
/// - every **hand-over**, where one track's pose is followed by the other's with no pose of
///   either between them, lies within the [`StitchingLimits`].
///
/// Tracks are joined two at a time, the pair whose farthest hand-over is the nearest first, until
/// no two can be joined; stitching its own result changes nothing. The joined track keeps the
/// smaller track id, that of the part seen first; in a frame where both parts have a pose, it
/// keeps the better pose.
///
/// A track may end or start with a **ghost part**: a track that lost its person, when two
/// people come close, may jump to a weak copy of the other one and follow it for a moment before
/// it ends, while its own person goes on in a new track. A ghost part lies across a **track
/// jump**, two consecutive poses of a track farther apart than a hand-over may be: it is the
/// part after the last jump (a ghost tail) or before the first one (a ghost head), it spans at
/// most the ghost limit, and each of its poses has fewer reliable keypoints than the pose across
/// the jump. Before joining, the ghost parts that keep two tracks from being joined are split off
/// as tracks of their own, with new track ids after all others, unless that would keep their
/// track from a join it could make with them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackStitching {
    threshold: Confidence,
    limits: StitchingLimits,
    swap_limits: SwapLimits,
}

impl TrackStitching {
    /// Track stitching with the default limits, trusting only keypoints reliable under the
    /// pose model's `threshold`.
    #[must_use]
    pub fn new(threshold: Confidence) -> Self {
        Self {
            threshold,
            limits: StitchingLimits::default(),
            swap_limits: SwapLimits::DEFAULT,
        }
    }

    /// The same stitching with `limits`.
    #[must_use]
    pub const fn with_limits(mut self, limits: StitchingLimits) -> Self {
        self.limits = limits;
        self
    }

    /// The stitching limits.
    #[must_use]
    pub const fn limits(&self) -> StitchingLimits {
        self.limits
    }

    /// The same stitching, undoing identity swaps by `swap_limits`.
    #[must_use]
    pub const fn with_swap_limits(mut self, swap_limits: SwapLimits) -> Self {
        self.swap_limits = swap_limits;
        self
    }

    /// The swap limits.
    #[must_use]
    pub const fn swap_limits(&self) -> SwapLimits {
        self.swap_limits
    }

    /// Joins those of `tracks` that are the same person, in a video without camera cuts. Track
    /// ids are expected distinct.
    #[must_use]
    pub fn stitch(&self, tracks: Vec<PersonTrack>) -> StitchedTracks {
        self.stitch_between_cuts(tracks, &CameraCuts::none())
    }

    /// Joins those of `tracks` that are the same person, never two tracks with one of `cuts`
    /// between them: no hand-over across a camera cut is plausible. Track ids are expected
    /// distinct.
    #[must_use]
    pub fn stitch_between_cuts(
        &self,
        tracks: Vec<PersonTrack>,
        cuts: &CameraCuts,
    ) -> StitchedTracks {
        let (tracks, swaps) =
            SwapRepair::new(self.threshold, self.limits, self.swap_limits).repair(tracks);
        let mut slots: Vec<Option<PersonTrack>> = self
            .without_blocking_ghosts(tracks, cuts)
            .into_iter()
            .map(Some)
            .collect();
        slots.sort_by_key(|slot| slot.as_ref().map(PersonTrack::id));
        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for first in 0..slots.len() {
            for second in first + 1..slots.len() {
                if let (Some(a), Some(b)) = (&slots[first], &slots[second])
                    && let Some(cost) = self.join_cost(a, b, cuts)
                {
                    pairs.push((cost, first, second));
                }
            }
        }
        let mut joins = Vec::new();
        // Slots are in track id order, so of two slots the first holds the smaller id.
        while let Some(&(_, kept, absorbed)) = pairs
            .iter()
            .min_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))))
        {
            let (Some(a), Some(b)) = (slots[kept].take(), slots[absorbed].take()) else {
                unreachable!("pairs name only tracks not joined yet");
            };
            joins.push((b.id(), a.id()));
            slots[kept] = Some(self.join(&a, &b));
            pairs.retain(|&(_, first, second)| {
                first != kept && second != kept && first != absorbed && second != absorbed
            });
            for other in 0..slots.len() {
                if other == kept {
                    continue;
                }
                if let (Some(joined), Some(track)) = (&slots[kept], &slots[other])
                    && let Some(cost) = self.join_cost(joined, track, cuts)
                {
                    pairs.push((cost, kept.min(other), kept.max(other)));
                }
            }
        }
        StitchedTracks {
            tracks: slots.into_iter().flatten().collect(),
            joins,
            swaps,
        }
    }

    /// `cast` with the candidates that are the same person joined, ranked again by
    /// `CandidateRanking` with its default settings, or `None` when no two candidates are the
    /// same person. The reference dancer becomes the joined track they are part of, the
    /// proposed candidate when it is no longer a candidate; each player's dancer of the dancer
    /// line-up becomes the joined track they are part of too, the reference dancer when it is no
    /// longer a candidate; everything else is kept.
    ///
    /// The candidate joins, the teacher's and the automatic ones, are taken apart first, so
    /// that stitching sees the tracks as they were, and made again afterwards, on the tracks
    /// their parts are now part of. Stitching never joins across the cast's camera cuts. The
    /// clothing signatures of joined tracks are merged, and the tracks kept apart followed into
    /// the tracks they are now part of.
    #[must_use]
    pub fn stitch_cast(&self, cast: &Cast) -> Option<Cast> {
        let stitched = self.stitch_between_cuts(cast.separated_tracks(), cast.camera_cuts());
        if !stitched.changed_any() {
            return None;
        }
        let groups: Vec<(Vec<TrackId>, bool)> = cast
            .joins()
            .iter()
            .map(|join| {
                let ids = join.part_ids().map(|id| stitched.stitched_id(id)).collect();
                (ids, join.is_automatic())
            })
            .collect();
        let mut signatures: Vec<(TrackId, ClothingSignature)> = Vec::new();
        for &(id, signature) in cast.clothing_signatures() {
            let into = stitched.stitched_id(id);
            match signatures.iter_mut().find(|(own, _)| *own == into) {
                Some((_, merged)) => *merged = merged.merged(signature),
                None => signatures.push((into, signature)),
            }
        }
        let kept_apart: Vec<(TrackId, TrackId)> = cast
            .kept_apart()
            .iter()
            .map(|&(a, b)| (stitched.stitched_id(a), stitched.stitched_id(b)))
            .collect();
        let reference_dancer = stitched.stitched_id(cast.reference_dancer());
        let lineup = cast
            .dancer_lineup()
            .map(|lineup| lineup.followed(|id| stitched.stitched_id(id)));
        let candidates = CandidateRanking::new(self.threshold)
            .rank(stitched.into_tracks(), cast.sampling_rate());
        let reference_dancer = if candidates
            .iter()
            .any(|track| track.id() == reference_dancer)
        {
            reference_dancer
        } else {
            candidates.first()?.id()
        };
        let restitched = Cast::with_reference_dancer(
            cast.video(),
            cast.sampling_rate(),
            cast.timeline().to_vec(),
            candidates,
            reference_dancer,
        );
        debug_assert!(restitched.is_ok(), "{restitched:?}");
        let restitched = restitched
            .ok()?
            .with_reference_mirroring(cast.reference_mirroring())
            .with_video_title(cast.video_title().cloned())
            .with_extraction_time(cast.extraction_time())
            .with_last_danced(cast.last_danced())
            .with_camera_cuts(cast.camera_cuts().clone());
        // The joins carry the line-up over to the joined candidates.
        let restitched = restitched.with_lineup_followed(lineup.as_ref(), Some);
        let joined = CandidateJoining::new(self.threshold).remake_joins(restitched, &groups);
        Some(
            joined
                .with_clothing_signatures(signatures)
                .with_kept_apart(kept_apart),
        )
    }

    /// `tracks`, in track id order, with the ghost parts that keep two of them from being joined
    /// split off as tracks of their own, after them, with new track ids after all others. A
    /// ghost part is kept when its track could be joined with another track with it but not
    /// without it.
    fn without_blocking_ghosts(
        &self,
        mut tracks: Vec<PersonTrack>,
        cuts: &CameraCuts,
    ) -> Vec<PersonTrack> {
        tracks.sort_by_key(PersonTrack::id);
        let ghostless: Vec<Option<Ghostless>> =
            tracks.iter().map(|track| self.ghostless(track)).collect();
        let core = |index: usize, trim: bool| -> Option<&PersonTrack> {
            if trim {
                ghostless[index].as_ref().map(|ghostless| &ghostless.core)
            } else {
                Some(&tracks[index])
            }
        };
        let mut trim = vec![false; tracks.len()];
        let mut keep = vec![false; tracks.len()];
        for first in 0..tracks.len() {
            for second in first + 1..tracks.len() {
                if ghostless[first].is_none() && ghostless[second].is_none() {
                    continue;
                }
                if self
                    .join_cost(&tracks[first], &tracks[second], cuts)
                    .is_some()
                {
                    // A join their ghost parts take part in: keep those that it needs.
                    for (index, other) in [(first, second), (second, first)] {
                        if let Some(trimmed) = core(index, true)
                            && self.join_cost(trimmed, &tracks[other], cuts).is_none()
                        {
                            keep[index] = true;
                        }
                    }
                    continue;
                }
                for (trim_first, trim_second) in [(true, false), (false, true), (true, true)] {
                    if let (Some(a), Some(b)) = (core(first, trim_first), core(second, trim_second))
                        && self.join_cost(a, b, cuts).is_some()
                    {
                        trim[first] |= trim_first;
                        trim[second] |= trim_second;
                        break;
                    }
                }
            }
        }
        let mut next_id = tracks
            .iter()
            .map(|track| track.id().value().saturating_add(1))
            .max()
            .unwrap_or(0);
        let mut kept = Vec::with_capacity(tracks.len());
        let mut ghosts = Vec::new();
        for (((track, ghostless), trim), keep) in
            tracks.into_iter().zip(ghostless).zip(trim).zip(keep)
        {
            match ghostless {
                Some(ghostless) if trim && !keep => {
                    kept.push(ghostless.core);
                    for part in ghostless.parts {
                        let ghost = PersonTrack::new(TrackId::new(next_id), part)
                            .unwrap_or_else(|_| unreachable!("a ghost part has increasing poses"));
                        next_id = next_id.saturating_add(1);
                        ghosts.push(ghost);
                    }
                }
                _ => kept.push(track),
            }
        }
        kept.extend(ghosts);
        kept
    }

    /// `track` split into its core and its ghost parts, or `None` when it has no ghost part.
    fn ghostless(&self, track: &PersonTrack) -> Option<Ghostless> {
        let poses = track.poses();
        let jumps: Vec<usize> = (1..poses.len())
            .filter(|&index| self.is_jump(&poses[index - 1], &poses[index]))
            .collect();
        let mut end = poses.len();
        if let Some(&jump) = jumps.last()
            && self.is_ghost(&poses[jump..], &poses[jump - 1].1)
        {
            end = jump;
        }
        let mut start = 0;
        if let Some(&jump) = jumps.first()
            && jump < end
            && self.is_ghost(&poses[..jump], &poses[jump].1)
        {
            start = jump;
        }
        if start == 0 && end == poses.len() {
            return None;
        }
        let parts = [&poses[..start], &poses[end..]]
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(<[_]>::to_vec)
            .collect();
        let core = PersonTrack::new(track.id(), poses[start..end].to_vec())
            .unwrap_or_else(|_| unreachable!("the core of a track has increasing poses"));
        Some(Ghostless { core, parts })
    }

    /// Whether the step from `from` to `to`, two consecutive poses of a track, is a track jump:
    /// farther than a hand-over may be. A step from or to a pose without a body size is not.
    fn is_jump(&self, from: &(Timestamp, Pose), to: &(Timestamp, Pose)) -> bool {
        Located::of(&from.1, self.threshold).is_some()
            && Located::of(&to.1, self.threshold).is_some()
            && self.hand_over_cost(from.0, &from.1, to.0, &to.1).is_none()
    }

    /// Whether `part`, the poses of a track on one side of a track jump, is a ghost part, given
    /// `across`, the pose on the other side of the jump.
    fn is_ghost(&self, part: &[(Timestamp, Pose)], across: &Pose) -> bool {
        let quality = DuplicatePoses::new(self.threshold);
        let (Some(first), Some(last)) = (part.first(), part.last()) else {
            return false;
        };
        let reliable = quality.reliable_quality(across).0;
        last.0.offset().saturating_sub(first.0.offset()) <= self.limits.max_ghost
            && part
                .iter()
                .all(|(_, pose)| quality.reliable_quality(pose).0 < reliable)
    }

    /// How far apart `a` and `b` are at their farthest hand-over, in shares of the allowed
    /// shift (0 without a hand-over), or `None` when they cannot be the same person: a
    /// hand-over across one of `cuts` never can.
    fn join_cost(&self, a: &PersonTrack, b: &PersonTrack, cuts: &CameraCuts) -> Option<f32> {
        let (first, second) = if a.first_seen() <= b.first_seen() {
            (a, b)
        } else {
            (b, a)
        };
        let gap = second
            .first_seen()
            .offset()
            .saturating_sub(first.last_seen().offset());
        if gap > self.limits.max_gap {
            return None;
        }
        let duplicates = DuplicatePoses::new(self.threshold);
        let mut cost = 0.0_f32;
        // The last pose seen, and which track it belongs to; `None` for a pose of both.
        let mut previous: Option<(Timestamp, Option<Side>, &Pose)> = None;
        for (timestamp, poses) in Merged::new(a.poses(), b.poses()) {
            let (side, pose) = match poses {
                Shared::Both(pose_a, pose_b) => {
                    if !duplicates.are_duplicates(pose_a, pose_b) {
                        return None;
                    }
                    previous = Some((timestamp, None, pose_a));
                    continue;
                }
                Shared::A(pose) => (Side::A, pose),
                Shared::B(pose) => (Side::B, pose),
            };
            if let Some((then, Some(previous_side), previous_pose)) = previous
                && previous_side != side
            {
                if cuts.between(then, timestamp) {
                    return None;
                }
                cost = cost.max(self.hand_over_cost(then, previous_pose, timestamp, pose)?);
            }
            previous = Some((timestamp, Some(side), pose));
        }
        Some(cost)
    }

    /// How far apart the hand-over from `from`, seen at `then`, to `to`, seen at `now`, is, in
    /// shares of the allowed shift, or `None` when it lies beyond the stitching limits.
    fn hand_over_cost(
        &self,
        then: Timestamp,
        from: &Pose,
        now: Timestamp,
        to: &Pose,
    ) -> Option<f32> {
        let gap = now.offset().saturating_sub(then.offset());
        if gap > self.limits.max_gap {
            return None;
        }
        let from = Located::of(from, self.threshold)?;
        let to = Located::of(to, self.threshold)?;
        let (from_size, to_size) = (from.body_box().diagonal(), to.body_box().diagonal());
        let ratio = from_size.max(to_size) / from_size.min(to_size);
        if !ratio.is_finite() || ratio > self.limits.max_size_ratio {
            return None;
        }
        let distance = pose_distance(from, (0.0, 0.0), to, self.threshold);
        let allowed = self.limits.allowed_shift(gap);
        if distance > allowed {
            return None;
        }
        Some(if allowed > 0.0 {
            distance / allowed
        } else {
            0.0
        })
    }

    /// `a` and `b` joined into one track, with the smaller track id; where both have a pose,
    /// the better one.
    fn join(&self, a: &PersonTrack, b: &PersonTrack) -> PersonTrack {
        let id = a.id().min(b.id());
        let duplicates = DuplicatePoses::new(self.threshold);
        let poses: Vec<(Timestamp, Pose)> = Merged::new(a.poses(), b.poses())
            .map(|(timestamp, poses)| {
                let pose = match poses {
                    Shared::A(pose) | Shared::B(pose) => pose,
                    Shared::Both(pose_a, pose_b) => duplicates.better(pose_a, pose_b),
                };
                (timestamp, pose.clone())
            })
            .collect();
        PersonTrack::new(id, poses)
            .unwrap_or_else(|_| unreachable!("two tracks joined have increasing poses"))
    }
}

/// A track split into its core and its ghost parts.
#[derive(Debug, Clone, PartialEq)]
struct Ghostless {
    core: PersonTrack,
    parts: Vec<Vec<(Timestamp, Pose)>>,
}

/// One of two tracks taken together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    A,
    B,
}

/// The poses two tracks taken together have at one timestamp.
#[derive(Debug, Clone, Copy)]
enum Shared<'t> {
    A(&'t Pose),
    B(&'t Pose),
    Both(&'t Pose, &'t Pose),
}

/// The poses of two tracks taken together, in timestamp order.
struct Merged<'t> {
    a: &'t [(Timestamp, Pose)],
    b: &'t [(Timestamp, Pose)],
}

impl<'t> Merged<'t> {
    const fn new(a: &'t [(Timestamp, Pose)], b: &'t [(Timestamp, Pose)]) -> Self {
        Self { a, b }
    }
}

impl<'t> Iterator for Merged<'t> {
    type Item = (Timestamp, Shared<'t>);

    fn next(&mut self) -> Option<Self::Item> {
        let (a, b) = (self.a, self.b);
        let take_a = || (a[0].0, Shared::A(&a[0].1));
        let take_b = || (b[0].0, Shared::B(&b[0].1));
        let next = match (a.first(), b.first()) {
            (None, None) => return None,
            (Some(_), None) => take_a(),
            (None, Some(_)) => take_b(),
            (Some((at_a, pose_a)), Some((at_b, pose_b))) => match at_a.cmp(at_b) {
                core::cmp::Ordering::Less => take_a(),
                core::cmp::Ordering::Greater => take_b(),
                core::cmp::Ordering::Equal => (*at_a, Shared::Both(pose_a, pose_b)),
            },
        };
        if !matches!(next.1, Shared::B(_)) {
            self.a = &a[1..];
        }
        if !matches!(next.1, Shared::A(_)) {
            self.b = &b[1..];
        }
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, threshold, video_of_secs, weak_copy};
    use crate::{ExtractionTime, LastDanced, ReferenceMirroring, VideoTitle};
    use body::{BodyBox, Keypoint};

    fn stitching() -> TrackStitching {
        TrackStitching::new(threshold())
    }

    fn at(index: u64) -> Timestamp {
        Timestamp::from_millis(index * 100)
    }

    /// A track `id` with a pose at each of the samples `indices` of a 100 ms timeline, made by
    /// `pose_of` from the sample index.
    fn track(
        id: u32,
        indices: impl IntoIterator<Item = u64>,
        pose_of: impl Fn(u64) -> Pose,
    ) -> PersonTrack {
        let poses = indices
            .into_iter()
            .map(|index| (at(index), pose_of(index)))
            .collect();
        PersonTrack::new(TrackId::new(id), poses).unwrap()
    }

    /// Someone standing at `x`, 0.8 tall.
    fn standing(x: f32) -> impl Fn(u64) -> Pose {
        move |_| pose_at(x, 0.8)
    }

    /// `pose` turned around: left and right swapped, every keypoint staying where it is.
    fn turned(pose: &Pose) -> Pose {
        Pose::from_fn(|landmark| pose.keypoint(landmark.mirrored()))
    }

    fn ids(stitched: &StitchedTracks) -> Vec<u32> {
        stitched
            .tracks()
            .iter()
            .map(|track| track.id().value())
            .collect()
    }

    fn counts(stitched: &StitchedTracks) -> Vec<usize> {
        stitched
            .tracks()
            .iter()
            .map(PersonTrack::pose_count)
            .collect()
    }

    #[test]
    fn joins_a_dancer_lost_for_longer_than_the_track_memory() {
        // Hidden for 2.5 s, found again where they were.
        let before = track(0, 0..30, standing(0.5));
        let after = track(1, 55..90, standing(0.52));
        let stitched = stitching().stitch(vec![before, after]);
        assert_eq!(ids(&stitched), [0]);
        assert_eq!(counts(&stitched), [65]);
        assert!(stitched.joined_any());
        assert_eq!(
            stitched.tracks()[0].pose_at(at(40)),
            None,
            "the gap stays a gap"
        );
    }

    #[test]
    fn joins_a_dancer_split_by_a_spin() {
        let facing = track(0, 0..30, standing(0.5));
        let back = track(1, 30..60, |_| turned(&pose_at(0.5, 0.8)));
        let stitched = stitching().stitch(vec![facing, back]);
        assert_eq!(ids(&stitched), [0]);
        assert_eq!(counts(&stitched), [60]);
    }

    #[test]
    fn joins_tracks_seen_together_only_as_duplicate_poses() {
        // As in a real video: the dancer found twice in a few frames, each copy followed by a
        // track of its own, and the two tracks taking turns.
        let first = track(0, (0..40).filter(|i| i % 4 != 1), standing(0.5));
        let second = track(
            1,
            (10..300).filter(|i| i % 4 == 1 || *i % 7 == 0),
            standing(0.505),
        );
        let stitched = stitching().stitch(vec![second, first]);
        assert_eq!(ids(&stitched), [0]);
        let joined = &stitched.tracks()[0];
        assert_eq!(joined.first_seen(), at(0));
        assert_eq!(joined.last_seen(), at(297));
    }

    #[test]
    fn joins_a_fragment_found_in_a_gap_of_a_longer_track() {
        let long = track(
            0,
            (0..300).filter(|i| !(150..170).contains(i)),
            standing(0.5),
        );
        let fragment = track(1, 148..172, standing(0.51));
        let stitched = stitching().stitch(vec![long, fragment]);
        assert_eq!(ids(&stitched), [0]);
        assert_eq!(counts(&stitched), [300]);
    }

    #[test]
    fn keeps_the_better_pose_where_both_parts_have_one() {
        let partial = |_| {
            let pose = pose_at(0.5, 0.8);
            Pose::from_fn(|landmark| {
                let keypoint = pose.keypoint(landmark);
                if landmark.index() < 9 {
                    keypoint
                } else {
                    Keypoint::new(keypoint.position(), Confidence::ZERO)
                }
            })
        };
        let rough = track(0, 0..20, partial);
        let sharp = track(1, 15..40, standing(0.5));
        let stitched = stitching().stitch(vec![rough, sharp]);
        let joined = &stitched.tracks()[0];
        assert_eq!(joined.pose_at(at(16)), Some(&pose_at(0.5, 0.8)));
        assert_eq!(joined.pose_at(at(10)), Some(&partial(10)));
    }

    #[test]
    fn never_joins_two_people_dancing_side_by_side() {
        let left = track(0, 0..100, standing(0.5));
        let right = track(1, 0..100, standing(0.7));
        let stitched = stitching().stitch(vec![left, right]);
        assert_eq!(ids(&stitched), [0, 1]);
        assert!(!stitched.joined_any());
    }

    #[test]
    fn never_joins_two_people_side_by_side_found_in_turns() {
        // The detector finds only one of them in each frame.
        let left = track(0, (0..100).filter(|i| i % 2 == 0), standing(0.5));
        let right = track(1, (0..100).filter(|i| i % 2 == 1), standing(0.9));
        assert_eq!(ids(&stitching().stitch(vec![left, right])), [0, 1]);
    }

    #[test]
    fn never_joins_two_people_who_cross() {
        #[expect(clippy::cast_precision_loss, reason = "small test values")]
        let walking =
            |from: f32, speed: f32| move |index: u64| pose_at(from + speed * index as f32, 0.8);
        // They cross at sample 25; the one behind is hidden there.
        let rightwards = track(0, 0..50, walking(0.3, 0.02));
        let leftwards = track(1, (0..50).filter(|i| *i != 25), walking(1.3, -0.02));
        assert_eq!(
            ids(&stitching().stitch(vec![rightwards, leftwards])),
            [0, 1]
        );
    }

    #[test]
    fn never_joins_someone_leaving_and_someone_else_coming_after_a_long_gap() {
        let leaving = track(0, 0..50, standing(0.5));
        let coming = track(1, 100..150, standing(0.5));
        assert_eq!(ids(&stitching().stitch(vec![leaving, coming])), [0, 1]);
    }

    #[test]
    fn never_joins_a_hand_over_too_far_away_or_of_another_size() {
        let here = track(0, 0..30, standing(0.5));
        let there = track(1, 30..60, standing(1.5));
        assert_eq!(ids(&stitching().stitch(vec![here.clone(), there])), [0, 1]);
        let child = track(1, 30..60, |_| pose_at(0.5, 0.3));
        assert_eq!(ids(&stitching().stitch(vec![here, child])), [0, 1]);
    }

    #[test]
    fn allows_a_wider_shift_after_a_longer_gap() {
        // Half a body size away: too far right away, near enough after two seconds.
        let size = BodyBox::of(&pose_at(0.5, 0.8), threshold())
            .unwrap()
            .diagonal();
        let here = track(0, 0..30, standing(0.5));
        let soon = track(1, 30..60, standing(0.5 + 0.5 * size));
        let later = track(1, 50..80, standing(0.5 + 0.5 * size));
        assert_eq!(ids(&stitching().stitch(vec![here.clone(), soon])), [0, 1]);
        assert_eq!(ids(&stitching().stitch(vec![here, later])), [0]);
    }

    #[test]
    fn joins_several_parts_into_the_one_seen_first() {
        let parts = vec![
            track(7, 60..90, standing(0.5)),
            track(2, 0..30, standing(0.5)),
            track(5, 30..60, standing(0.5)),
            track(9, 0..90, standing(1.5)),
        ];
        let stitched = stitching().stitch(parts);
        assert_eq!(ids(&stitched), [2, 9]);
        assert_eq!(counts(&stitched), [90, 90]);
        assert_eq!(stitched.stitched_id(TrackId::new(7)), TrackId::new(2));
        assert_eq!(stitched.stitched_id(TrackId::new(5)), TrackId::new(2));
        assert_eq!(stitched.stitched_id(TrackId::new(2)), TrackId::new(2));
        assert_eq!(stitched.stitched_id(TrackId::new(9)), TrackId::new(9));
        assert_eq!(stitched.stitched_id(TrackId::new(42)), TrackId::new(42));
    }

    #[test]
    fn stitching_its_own_result_changes_nothing() {
        let parts = vec![
            track(0, 0..30, standing(0.5)),
            track(1, 32..60, standing(0.51)),
            track(2, 0..60, standing(1.5)),
        ];
        let once = stitching().stitch(parts).into_tracks();
        let twice = stitching().stitch(once.clone());
        assert!(!twice.joined_any());
        assert_eq!(twice.into_tracks(), once);
    }

    #[test]
    fn stitches_nothing_without_tracks_or_with_one() {
        let nothing = stitching().stitch(Vec::new());
        assert_eq!(nothing.tracks(), &[]);
        assert!(!nothing.joined_any());
        let alone = track(3, 0..10, standing(0.5));
        assert_eq!(
            stitching().stitch(vec![alone.clone()]).into_tracks(),
            vec![alone]
        );
    }

    #[test]
    fn joins_single_pose_tracks_of_one_person() {
        let blips = vec![
            track(0, [0], standing(0.5)),
            track(1, [1], standing(0.5)),
            track(2, [3], standing(0.5)),
        ];
        let stitched = stitching().stitch(blips);
        assert_eq!(ids(&stitched), [0]);
        assert_eq!(counts(&stitched), [3]);
    }

    #[test]
    fn never_joins_tracks_without_a_body_size_at_the_hand_over() {
        let faint = |_| {
            Pose::from_fn(|landmark| {
                Keypoint::new(
                    pose_at(0.5, 0.8).keypoint(landmark).position(),
                    Confidence::ZERO,
                )
            })
        };
        let seen = track(0, 0..10, standing(0.5));
        let unseen = track(1, 10..20, faint);
        assert_eq!(ids(&stitching().stitch(vec![seen, unseen])), [0, 1]);
    }

    /// The dancer on the right of two close together, as person tracking split her: track 1
    /// follows her at 1.1 until sample 30, then jumps to a weak copy of the dancer on the left
    /// (track 0, at 0.5 all along) for samples 32 to 37, while track 2 follows her from sample
    /// 31 on.
    fn split_by_a_ghost_tail() -> Vec<PersonTrack> {
        vec![
            track(0, 0..60, standing(0.5)),
            track(1, (0..=30).chain(32..=37), |index| {
                if index <= 30 {
                    pose_at(1.1, 0.8)
                } else {
                    weak_copy(0.5)
                }
            }),
            track(2, 31..60, standing(1.1)),
        ]
    }

    #[test]
    fn joins_a_dancer_whose_track_ended_in_a_ghost_tail() {
        let stitched = stitching().stitch(split_by_a_ghost_tail());
        assert_eq!(ids(&stitched), [0, 1], "{stitched:?}");
        assert_eq!(counts(&stitched), [60, 60]);
        let right = &stitched.tracks()[1];
        assert!(
            right
                .poses()
                .iter()
                .all(|(_, pose)| *pose == pose_at(1.1, 0.8)),
            "the ghost tail is not part of her"
        );
        assert_eq!(stitched.stitched_id(TrackId::new(2)), TrackId::new(1));
        assert_eq!(
            stitched.tracks()[0].pose_at(at(33)),
            Some(&pose_at(0.5, 0.8)),
            "the weak copy joined the dancer on the left, who keeps her better poses"
        );
    }

    #[test]
    fn a_ghost_tail_left_alone_becomes_a_track_of_its_own() {
        // The copy is someone else's than the dancer on the left: too far to be a duplicate.
        let mut tracks = split_by_a_ghost_tail();
        tracks[0] = track(0, 0..60, standing(0.2));
        let stitched = stitching().stitch(tracks);
        assert_eq!(ids(&stitched), [0, 1, 3], "a new track id after all others");
        assert_eq!(counts(&stitched), [60, 60, 6]);
        assert_eq!(stitched.tracks()[2].first_seen(), at(32));
    }

    #[test]
    fn joins_a_dancer_whose_track_started_with_a_ghost_head() {
        // Mirrored in time: track 2 starts on a weak copy of the dancer on the left, then
        // jumps to the one on the right, whom track 1 followed until then.
        let tracks = vec![
            track(0, 0..60, standing(0.5)),
            track(1, 0..30, standing(1.1)),
            track(2, (24..=28).chain(30..60), |index| {
                if index <= 28 {
                    weak_copy(0.5)
                } else {
                    pose_at(1.1, 0.8)
                }
            }),
        ];
        let stitched = stitching().stitch(tracks);
        assert_eq!(ids(&stitched), [0, 1], "{stitched:?}");
        assert_eq!(counts(&stitched), [60, 60]);
    }

    #[test]
    fn never_trims_a_tail_as_complete_as_the_track() {
        // The jump goes to someone as well found as the dancer was: not a ghost.
        let mut tracks = split_by_a_ghost_tail();
        tracks[1] = track(1, (0..=30).chain(32..=37), |index| {
            pose_at(if index <= 30 { 1.1 } else { 0.62 }, 0.8)
        });
        assert_eq!(ids(&stitching().stitch(tracks)), [0, 1, 2]);
    }

    #[test]
    fn never_trims_a_tail_longer_than_the_ghost_limit() {
        let mut tracks = split_by_a_ghost_tail();
        tracks[1] = track(1, (0..=30).chain(32..=45), |index| {
            if index <= 30 {
                pose_at(1.1, 0.8)
            } else {
                weak_copy(0.5)
            }
        });
        assert_eq!(ids(&stitching().stitch(tracks.clone())), [0, 1, 2]);
        let longer = StitchingLimits::default().with_max_ghost(Duration::from_secs(2));
        assert_eq!(ids(&stitching().with_limits(longer).stitch(tracks)), [0, 1]);
    }

    #[test]
    fn a_zero_ghost_limit_trims_only_single_poses() {
        let none = StitchingLimits::default().with_max_ghost(Duration::ZERO);
        assert_eq!(none.max_ghost(), Duration::ZERO);
        let strict = stitching().with_limits(none);
        assert_eq!(ids(&strict.stitch(split_by_a_ghost_tail())), [0, 1, 2]);
        let mut tracks = split_by_a_ghost_tail();
        tracks[1] = track(1, (0..=30).chain([32]), |index| {
            if index <= 30 {
                pose_at(1.1, 0.8)
            } else {
                weak_copy(0.5)
            }
        });
        assert_eq!(ids(&strict.stitch(tracks)), [0, 1]);
    }

    #[test]
    fn never_joins_two_dancers_on_screen_at_once_even_without_a_ghost_tail() {
        // Track 2 is a third dancer at 1.6, seen while track 1 still follows the one at 1.1.
        let mut tracks = split_by_a_ghost_tail();
        tracks[2] = track(2, 20..60, standing(1.6));
        assert_eq!(ids(&stitching().stitch(tracks)), [0, 1, 2]);
    }

    #[test]
    fn keeps_a_ghost_tail_that_joins_its_track_to_another() {
        // Track 1's "ghost tail" is someone found weakly, who goes on as track 2: trimming it
        // would join track 1 to track 3 instead, and keep it from track 2.
        let tracks = vec![
            track(1, (0..=30).chain(32..=37), |index| {
                if index <= 30 {
                    pose_at(1.1, 0.8)
                } else {
                    weak_copy(0.5)
                }
            }),
            track(2, 38..60, |_| weak_copy(0.5)),
            track(3, 32..60, standing(1.1)),
        ];
        let stitched = stitching().stitch(tracks);
        assert_eq!(ids(&stitched), [1, 3], "{stitched:?}");
        assert_eq!(counts(&stitched), [59, 28]);
    }

    #[test]
    fn stitching_a_result_with_a_ghost_tail_split_off_changes_nothing() {
        let once = stitching().stitch(split_by_a_ghost_tail()).into_tracks();
        let twice = stitching().stitch(once.clone());
        assert!(!twice.joined_any());
        assert_eq!(twice.into_tracks(), once);
    }

    #[test]
    fn stitches_a_cast_split_by_a_ghost_tail_and_keeps_the_teachers_choice() {
        let cast = Cast::with_reference_dancer(
            video_of_secs(10),
            rate(10.0),
            (0..60).map(at).collect(),
            split_by_a_ghost_tail(),
            TrackId::new(2),
        )
        .unwrap();
        let stitched = stitching().stitch_cast(&cast).unwrap();
        assert_eq!(stitched.candidates().len(), 2);
        assert_eq!(stitched.reference_dancer(), TrackId::new(1));
        assert_eq!(stitched.choreography().pose_count(), 60);
        assert_eq!(stitching().stitch_cast(&stitched), None, "already stitched");
    }

    #[test]
    fn validates_the_stitching_limits() {
        let limits = StitchingLimits::default();
        assert_eq!(limits.max_gap(), Duration::from_secs(3));
        assert_eq!(limits.max_shift(), 0.3);
        assert_eq!(limits.shift_growth(), 0.5);
        assert_eq!(limits.max_size_ratio(), 2.0);
        assert_eq!(limits.max_ghost(), Duration::from_secs(1));
        assert_eq!(
            StitchingLimits::new(Duration::ZERO, 0.0, 0.0, 1.0)
                .unwrap()
                .max_ghost(),
            Duration::from_secs(1)
        );
        assert_eq!(limits.allowed_shift(Duration::ZERO), 0.3);
        assert!((limits.allowed_shift(Duration::from_secs(2)) - 1.3).abs() < 1e-6);
        assert_eq!(
            StitchingLimits::new(Duration::ZERO, 0.0, 0.0, 1.0)
                .unwrap()
                .allowed_shift(Duration::from_secs(1)),
            0.0
        );
        for (shift, growth) in [
            (-0.1, 0.5),
            (f32::NAN, 0.5),
            (0.3, f32::INFINITY),
            (0.3, -1.0),
        ] {
            assert!(matches!(
                StitchingLimits::new(Duration::from_secs(1), shift, growth, 2.0),
                Err(StitchingLimitsError::Shift(_))
            ));
        }
        for ratio in [0.9, f32::NAN, f32::INFINITY] {
            assert!(matches!(
                StitchingLimits::new(Duration::from_secs(1), 0.3, 0.5, ratio),
                Err(StitchingLimitsError::SizeRatio(_))
            ));
        }
        assert!(StitchingLimitsError::Shift(-1.0).to_string().contains("-1"));
        assert!(
            StitchingLimitsError::SizeRatio(0.5)
                .to_string()
                .contains("0.5")
        );
    }

    #[test]
    fn stricter_limits_join_less() {
        let none = StitchingLimits::new(Duration::ZERO, 0.0, 0.0, 1.0).unwrap();
        let strict = stitching().with_limits(none);
        assert_eq!(strict.limits(), none);
        let before = track(0, 0..30, standing(0.5));
        let after = track(1, 31..60, standing(0.5));
        assert_eq!(ids(&strict.stitch(vec![before, after])), [0, 1]);
    }

    /// A 30 s cast at 10 fps: a dancer split into two candidates, the later part chosen, and
    /// someone else; with a title, an extraction time and the reference mirroring as is.
    fn split_cast() -> Cast {
        let timeline = (0..300).map(at).collect();
        let dancing = |index: u64| {
            let pose = pose_at(0.5, 0.8);
            if index.is_multiple_of(2) {
                pose
            } else {
                turned(&pose)
            }
        };
        Cast::with_reference_dancer(
            video_of_secs(30),
            rate(10.0),
            timeline,
            vec![
                track(4, 100..300, dancing),
                track(1, 0..95, dancing),
                track(2, 0..300, standing(1.5)),
            ],
            TrackId::new(4),
        )
        .unwrap()
        .with_reference_mirroring(ReferenceMirroring::AsIs)
        .with_video_title(Some(VideoTitle::new("Solo").unwrap()))
        .with_extraction_time(Some(ExtractionTime::from_unix_secs(1_798_000_000)))
        .with_last_danced(Some(LastDanced::from_unix_secs(1_799_000_000).unwrap()))
    }

    #[test]
    fn never_joins_tracks_across_a_camera_cut() {
        let before = track(0, 0..30, standing(0.5));
        let after = track(1, 31..60, standing(0.5));
        let tracks = vec![before, after];
        assert_eq!(ids(&stitching().stitch(tracks.clone())), [0]);
        let cut = CameraCuts::new(vec![at(31)]).unwrap();
        let stitched = stitching().stitch_between_cuts(tracks.clone(), &cut);
        assert_eq!(ids(&stitched), [0, 1]);
        assert!(!stitched.changed_any());
        let elsewhere = CameraCuts::new(vec![at(10), at(70)]).unwrap();
        assert_eq!(
            ids(&stitching().stitch_between_cuts(tracks, &elsewhere)),
            [0],
            "cuts away from the hand-over change nothing"
        );
    }

    #[test]
    fn does_not_stitch_a_cast_split_at_one_of_its_camera_cuts() {
        let cast = split_cast().with_camera_cuts(CameraCuts::new(vec![at(97)]).unwrap());
        assert_eq!(stitching().stitch_cast(&cast), None);
    }

    fn signature(luma: f32) -> ClothingSignature {
        let colour = crate::ClothingColour::new(luma, 0.0, 0.0).unwrap();
        ClothingSignature::new(crate::SignaturePart::new(colour, 10), None).unwrap()
    }

    /// A 30 s cast at 10 fps cut at 9.7 s: a dancer seen in both shots (1 and 4) joined by
    /// re-linking, someone at 1.5 split by a hidden moment (2 and 6) and someone at 1.0 (5),
    /// kept apart from 6; with the clothing signatures of all five.
    fn relinked_cast() -> Cast {
        let cast = split_cast();
        let mut candidates = cast.candidates().to_vec();
        candidates.retain(|track| track.id() != TrackId::new(2));
        candidates.extend([
            track(2, 0..140, standing(1.5)),
            track(6, 145..300, standing(1.5)),
            track(5, 0..300, standing(1.0)),
        ]);
        let cast = Cast::with_reference_dancer(
            cast.video(),
            cast.sampling_rate(),
            cast.timeline().to_vec(),
            candidates,
            TrackId::new(5),
        )
        .unwrap()
        .with_camera_cuts(CameraCuts::new(vec![at(97)]).unwrap());
        CandidateJoining::new(threshold())
            .remake_joins(cast, &[(vec![TrackId::new(1), TrackId::new(4)], true)])
            .with_clothing_signatures(
                [(1, 0.8), (4, 0.8), (2, 0.3), (6, 0.5), (5, 0.1)]
                    .map(|(id, luma)| (TrackId::new(id), signature(luma)))
                    .to_vec(),
            )
            .with_kept_apart(vec![(TrackId::new(6), TrackId::new(5))])
    }

    #[test]
    fn stitches_a_cast_and_keeps_its_cuts_automatic_joins_signatures_and_tracks_kept_apart() {
        let cast = relinked_cast();
        assert_eq!(cast.candidates().len(), 4);
        let stitched = stitching().stitch_cast(&cast).unwrap();
        let ids: Vec<u32> = stitched
            .candidates()
            .iter()
            .map(|track| track.id().value())
            .collect();
        assert_eq!(ids, [1, 5, 2]);
        assert_eq!(stitched.camera_cuts(), cast.camera_cuts());
        let join = stitched.join_of(TrackId::new(1)).unwrap();
        assert!(join.is_automatic(), "still re-linking's, not the teacher's");
        assert_eq!(
            join.part_ids().map(TrackId::value).collect::<Vec<_>>(),
            [1, 4]
        );
        let merged = stitched.clothing_signature(TrackId::new(2)).unwrap();
        assert!((merged.torso().unwrap().colour().luma() - 0.4).abs() < 1e-6);
        assert_eq!(merged.torso().unwrap().samples(), 20);
        assert_eq!(stitched.clothing_signatures().len(), 4);
        assert_eq!(
            stitched.kept_apart(),
            &[(TrackId::new(2), TrackId::new(5))],
            "6 is part of 2 now"
        );
        assert_eq!(stitched.reference_dancer(), TrackId::new(5));
        assert_eq!(stitching().stitch_cast(&stitched), None, "already stitched");
    }

    #[test]
    fn stitches_a_cast_and_keeps_the_teachers_choices() {
        let cast = split_cast();
        let stitched = stitching().stitch_cast(&cast).unwrap();
        let ids: Vec<u32> = stitched
            .candidates()
            .iter()
            .map(|track| track.id().value())
            .collect();
        assert_eq!(ids, [1, 2], "the joined dancer ranks first");
        assert_eq!(stitched.candidates()[0].pose_count(), 295);
        assert_eq!(stitched.reference_dancer(), TrackId::new(1));
        assert_eq!(stitched.reference_mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(stitched.video_title(), cast.video_title());
        assert_eq!(stitched.extraction_time(), cast.extraction_time());
        assert_eq!(stitched.last_danced(), cast.last_danced());
        assert_eq!(stitched.timeline(), cast.timeline());
        assert_eq!(stitched.video(), cast.video());
        assert_eq!(stitched.choreography().pose_count(), 295);
        assert_eq!(stitching().stitch_cast(&stitched), None, "already stitched");
    }

    #[test]
    fn players_follow_their_dancers_into_the_stitched_tracks() {
        let ids = |values: &[u32]| values.iter().copied().map(TrackId::new).collect();
        let cast = split_cast()
            .with_dancer_lineup(Some(crate::DancerLineup::new(ids(&[4, 2, 1])).unwrap()))
            .unwrap();
        let stitched = stitching().stitch_cast(&cast).unwrap();
        assert_eq!(
            stitched.dancer_lineup().map(crate::DancerLineup::dancers),
            Some(ids(&[1, 2, 1]).as_slice()),
            "the parts 4 and 1 are one track, 1"
        );
        let plain = stitching().stitch_cast(&split_cast()).unwrap();
        assert_eq!(plain.dancer_lineup(), None);
    }

    #[test]
    fn keeps_a_reference_dancer_who_was_not_joined() {
        let mut cast = split_cast();
        cast.choose_reference_dancer(TrackId::new(2)).unwrap();
        let stitched = stitching().stitch_cast(&cast).unwrap();
        assert_eq!(stitched.reference_dancer(), TrackId::new(2));
        assert_eq!(stitched.proposed().id(), TrackId::new(1));
    }

    /// `split_cast` with the teacher's join of the candidates `ids`, and someone else standing
    /// at 1.0 throughout (5).
    fn split_cast_joined(ids: &[u32]) -> Cast {
        let cast = split_cast();
        let mut candidates = cast.candidates().to_vec();
        candidates.push(track(5, 0..300, standing(1.0)));
        let with_other = Cast::with_reference_dancer(
            cast.video(),
            cast.sampling_rate(),
            cast.timeline().to_vec(),
            candidates,
            cast.reference_dancer(),
        )
        .unwrap();
        let ids: Vec<TrackId> = ids.iter().copied().map(TrackId::new).collect();
        CandidateJoining::new(threshold())
            .join(&with_other, &ids)
            .unwrap()
    }

    #[test]
    fn stitches_a_cast_the_teacher_joined_and_makes_the_join_again() {
        let cast = split_cast_joined(&[2, 5]);
        let stitched = stitching().stitch_cast(&cast).unwrap();
        let ids: Vec<u32> = stitched
            .candidates()
            .iter()
            .map(|track| track.id().value())
            .collect();
        assert_eq!(ids, [1, 2]);
        assert_eq!(stitched.candidates()[0].pose_count(), 295);
        assert_eq!(stitched.reference_dancer(), TrackId::new(1));
        assert_eq!(stitched.joins().len(), 1);
        assert_eq!(
            stitched.join_of(TrackId::new(2)),
            cast.join_of(TrackId::new(2))
        );
        assert_eq!(stitching().stitch_cast(&stitched), None, "already stitched");
    }

    #[test]
    fn a_teachers_join_follows_its_part_into_the_track_it_was_stitched_into() {
        // The teacher joined the later part of the dancer (4), the reference dancer, with 5.
        let cast = split_cast_joined(&[4, 5]);
        assert_eq!(cast.reference_dancer(), TrackId::new(4));
        let stitched = stitching().stitch_cast(&cast).unwrap();
        let join = stitched.join_of(TrackId::new(1)).unwrap();
        let parts: Vec<u32> = join.part_ids().map(TrackId::value).collect();
        assert_eq!(parts, [1, 5]);
        assert_eq!(join.parts()[0].pose_count(), 295, "the dancer stitched");
        assert_eq!(stitched.reference_dancer(), TrackId::new(1));
        assert_eq!(stitched.candidate(TrackId::new(4)), None);
        assert!(stitched.candidate(TrackId::new(2)).is_some());
        assert_eq!(stitching().stitch_cast(&stitched), None);
    }

    #[test]
    fn leaves_a_joined_cast_with_nothing_to_stitch_as_it_is() {
        let stitched = stitching().stitch_cast(&split_cast()).unwrap();
        let cast = CandidateJoining::new(threshold())
            .join(&stitched, &[TrackId::new(1), TrackId::new(2)])
            .unwrap();
        assert_eq!(cast.joins().len(), 1);
        assert_eq!(stitching().stitch_cast(&cast), None);
    }

    #[test]
    fn leaves_a_cast_of_different_people_as_it_is() {
        let cast = Cast::new(
            video_of_secs(10),
            rate(10.0),
            (0..100).map(at).collect(),
            vec![
                track(0, 0..100, standing(0.5)),
                track(1, 0..100, standing(1.5)),
            ],
        )
        .unwrap();
        assert_eq!(stitching().stitch_cast(&cast), None);
    }

    /// A 6 s cast at 10 fps of two dancers standing at 0.5 and 0.75, whose tracks swapped
    /// them at 1.5 s after a stretch where only a pose spread over both was found; the teacher
    /// chose the first track, the left dancer when they chose.
    fn swapped_cast() -> Cast {
        let (left, right) = (pose_at(0.5, 0.8), pose_at(0.75, 0.8));
        let merged = crate::test_support::merged_pose(0.5, 0.75, 0.6);
        let first = PersonTrack::new(
            TrackId::new(0),
            (0..60)
                .map(|index| {
                    let pose = match index {
                        0..=10 => left.clone(),
                        11..=14 => merged.clone(),
                        _ => right.clone(),
                    };
                    (at(index), pose)
                })
                .collect(),
        )
        .unwrap();
        let second = PersonTrack::new(
            TrackId::new(1),
            (0..60)
                .filter(|index| !(11..=14).contains(index))
                .map(|index| {
                    let pose = if index <= 10 {
                        right.clone()
                    } else {
                        left.clone()
                    };
                    (at(index), pose)
                })
                .collect(),
        )
        .unwrap();
        Cast::with_reference_dancer(
            video_of_secs(6),
            rate(10.0),
            (0..60).map(at).collect(),
            vec![first, second],
            TrackId::new(0),
        )
        .unwrap()
        .with_reference_mirroring(ReferenceMirroring::AsIs)
    }

    #[test]
    fn undoes_an_identity_swap_before_joining() {
        let stitched = stitching().stitch(swapped_cast().candidates().to_vec());
        assert!(stitched.changed_any());
        assert!(!stitched.joined_any());
        assert_eq!(
            stitched.repaired_swaps(),
            [RepairedSwap {
                tracks: (TrackId::new(0), TrackId::new(1)),
                at: at(15),
            }]
        );
        let right = stitched.tracks()[1].pose_at(at(30)).unwrap();
        assert_eq!(right, &pose_at(0.75, 0.8));
    }

    #[test]
    fn undoes_an_identity_swap_of_a_stored_cast_and_keeps_the_teachers_choices() {
        let cast = swapped_cast();
        let repaired = stitching().stitch_cast(&cast).unwrap();
        assert_eq!(repaired.reference_dancer(), TrackId::new(0));
        assert_eq!(repaired.reference_mirroring(), ReferenceMirroring::AsIs);
        let left = pose_at(0.5, 0.8);
        let choreography = repaired.choreography();
        assert_eq!(
            repaired.candidate(TrackId::new(0)).unwrap().pose_at(at(40)),
            Some(&left),
            "the teacher's dancer throughout: {choreography:?}"
        );
        assert_eq!(stitching().stitch_cast(&repaired), None, "already repaired");
    }

    #[test]
    fn swap_limits_can_turn_swap_repair_off() {
        let never = SwapLimits::new(Duration::ZERO, SwapLimits::DEFAULT_EVIDENCE_RATIO).unwrap();
        let stitching = stitching().with_swap_limits(never);
        assert_eq!(stitching.swap_limits(), never);
        assert_eq!(stitching.stitch_cast(&swapped_cast()), None);
        assert_eq!(
            TrackStitching::new(threshold()).swap_limits(),
            SwapLimits::DEFAULT
        );
    }

    #[test]
    fn walks_the_merged_poses_of_two_tracks_in_time() {
        let a = track(0, [0, 2, 3], standing(0.5));
        let b = track(1, [1, 2, 4], standing(0.6));
        let sides: Vec<(Timestamp, &str)> = Merged::new(a.poses(), b.poses())
            .map(|(timestamp, shared)| {
                let side = match shared {
                    Shared::A(_) => "a",
                    Shared::B(_) => "b",
                    Shared::Both(..) => "both",
                };
                (timestamp, side)
            })
            .collect();
        assert_eq!(
            sides,
            [
                (at(0), "a"),
                (at(1), "b"),
                (at(2), "both"),
                (at(3), "a"),
                (at(4), "b")
            ]
        );
        assert_eq!(Merged::new(&[], &[]).count(), 0);
        assert_eq!(Merged::new(a.poses(), &[]).count(), 3);
    }
}
