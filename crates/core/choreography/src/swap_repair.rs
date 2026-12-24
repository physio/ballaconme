//! Swap repair: finding two person tracks that exchanged their people, after the fact, and
//! giving each its own person back.

use core::fmt;
use core::time::Duration;

use body::{Confidence, Pose, Position};

use crate::pose_distance::{Located, pose_distance};
use crate::{PersonTrack, StitchingLimits, Timestamp, TrackId};

/// When two person tracks count as having made an identity swap:
///
/// - the **swap window**: the stretch between the last frame where both were seen apart before
///   the swap and the first one after it lasts at most this long (1.5 s by default, at most
///   [`SwapLimits::MAX_WINDOW`]);
/// - the **swap evidence ratio**: their people's continuity across the stretch is at least this
///   many times better swapped than as tracked (3 by default, at least 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwapLimits {
    window: Duration,
    evidence_ratio: f32,
}

/// Why swap limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SwapLimitsError {
    /// The swap window is longer than [`SwapLimits::MAX_WINDOW`]. Holds the value.
    Window(Duration),
    /// The swap evidence ratio is below 1 or not finite. Holds the value.
    EvidenceRatio(f32),
}

impl fmt::Display for SwapLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Window(window) => write!(
                f,
                "a swap window must last at most {} s, not {} s",
                SwapLimits::MAX_WINDOW.as_secs_f32(),
                window.as_secs_f32()
            ),
            Self::EvidenceRatio(value) => write!(
                f,
                "a swap evidence ratio must be a finite number of at least 1, not {value}"
            ),
        }
    }
}

impl std::error::Error for SwapLimitsError {}

impl SwapLimits {
    /// The swap window used by default.
    pub const DEFAULT_WINDOW: Duration = Duration::from_millis(1500);
    /// The swap evidence ratio used by default.
    pub const DEFAULT_EVIDENCE_RATIO: f32 = 3.0;
    /// The longest swap window: over a longer stretch, two people may really have changed
    /// places unseen.
    pub const MAX_WINDOW: Duration = Duration::from_secs(3);
    /// The limits used by default.
    pub const DEFAULT: Self = Self {
        window: Self::DEFAULT_WINDOW,
        evidence_ratio: Self::DEFAULT_EVIDENCE_RATIO,
    };

    /// Limits of a swap window of `window` and a swap evidence ratio of `evidence_ratio`. A
    /// swap window of zero repairs nothing.
    ///
    /// # Errors
    ///
    /// Returns [`SwapLimitsError::Window`] when `window` is longer than
    /// [`SwapLimits::MAX_WINDOW`], and [`SwapLimitsError::EvidenceRatio`] when
    /// `evidence_ratio` is below 1 or not finite.
    pub fn new(window: Duration, evidence_ratio: f32) -> Result<Self, SwapLimitsError> {
        if window > Self::MAX_WINDOW {
            return Err(SwapLimitsError::Window(window));
        }
        if !evidence_ratio.is_finite() || evidence_ratio < 1.0 {
            return Err(SwapLimitsError::EvidenceRatio(evidence_ratio));
        }
        Ok(Self {
            window,
            evidence_ratio,
        })
    }

    /// The swap window.
    #[must_use]
    pub const fn window(self) -> Duration {
        self.window
    }

    /// The swap evidence ratio.
    #[must_use]
    pub const fn evidence_ratio(self) -> f32 {
        self.evidence_ratio
    }
}

impl Default for SwapLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// An identity swap that was undone: from `at` on, the two tracks exchanged their poses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepairedSwap {
    /// The two tracks, the smaller track id first.
    pub tracks: (TrackId, TrackId),
    /// The first timestamp whose poses were exchanged.
    pub at: Timestamp,
}

/// How far back a track's velocity is measured before a swap window.
const VELOCITY_BASELINE: Duration = Duration::from_millis(500);

/// The shortest time a track's velocity is measured over.
const MIN_VELOCITY_BASELINE: Duration = Duration::from_millis(200);

/// How many times every pair of tracks is looked at, at most: a repair may reveal another one.
const MAX_PASSES: usize = 4;

/// Finds and undoes the identity swaps of person tracks, by the stitching limits for plausible
/// hand-overs and the swap limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwapRepair {
    threshold: Confidence,
    stitching: StitchingLimits,
    limits: SwapLimits,
}

impl SwapRepair {
    /// Swap repair trusting only keypoints reliable under `threshold`, with `limits`, taking
    /// hand-overs as plausible within `stitching`.
    #[must_use]
    pub const fn new(
        threshold: Confidence,
        stitching: StitchingLimits,
        limits: SwapLimits,
    ) -> Self {
        Self {
            threshold,
            stitching,
            limits,
        }
    }

    /// `tracks` with their identity swaps undone, and the swaps undone in the order they were.
    /// Track ids and the order of the tracks are kept.
    #[must_use]
    pub fn repair(&self, mut tracks: Vec<PersonTrack>) -> (Vec<PersonTrack>, Vec<RepairedSwap>) {
        let mut repaired = Vec::new();
        if self.limits.window.is_zero() {
            return (tracks, repaired);
        }
        for _ in 0..MAX_PASSES {
            let before = repaired.len();
            for first in 0..tracks.len() {
                for second in first + 1..tracks.len() {
                    let mut from: Option<Timestamp> = None;
                    while let Some(cut) = self.next_swap(&tracks[first], &tracks[second], from) {
                        let (a, b) = exchange_from(&tracks[first], &tracks[second], cut);
                        let ids = (a.id().min(b.id()), a.id().max(b.id()));
                        tracks[first] = a;
                        tracks[second] = b;
                        repaired.push(RepairedSwap {
                            tracks: ids,
                            at: cut,
                        });
                        from = Some(cut);
                    }
                }
            }
            if repaired.len() == before {
                break;
            }
        }
        (tracks, repaired)
    }

    /// The timestamp from which `a` and `b` must exchange their poses to undo their first
    /// identity swap after `from` (anywhere when `None`), or `None` when they made none.
    fn next_swap(
        &self,
        a: &PersonTrack,
        b: &PersonTrack,
        from: Option<Timestamp>,
    ) -> Option<Timestamp> {
        if a.last_seen() < b.first_seen() || b.last_seen() < a.first_seen() {
            return None;
        }
        // The swap anchors: where both have a pose with a body size, and the two are apart.
        let anchors: Vec<Timestamp> = a
            .poses()
            .iter()
            .filter(|(at, _)| from.is_none_or(|from| *at >= from))
            .filter(|(at, pose)| b.pose_at(*at).is_some_and(|other| self.apart(pose, other)))
            .map(|&(at, _)| at)
            .collect();
        anchors
            .windows(2)
            .find_map(|pair| self.swap_between(a, b, pair[0], pair[1]))
    }

    /// The timestamp from which `a` and `b` must exchange their poses when they swapped people
    /// between `before` and `after`, two consecutive swap anchors, or `None` when they did not.
    fn swap_between(
        &self,
        a: &PersonTrack,
        b: &PersonTrack,
        before: Timestamp,
        after: Timestamp,
    ) -> Option<Timestamp> {
        let gap = after.offset().saturating_sub(before.offset());
        if gap > self.limits.window {
            return None;
        }
        // The poses in the stretch, and whether each is of `a`.
        let between: Vec<(Timestamp, &Pose, bool)> = a
            .poses()
            .iter()
            .map(|(at, pose)| (*at, pose, true))
            .chain(b.poses().iter().map(|(at, pose)| (*at, pose, false)))
            .filter(|(at, _, _)| *at > before && *at < after)
            .collect();
        let (a0, b0) = (self.located(a, before)?, self.located(b, before)?);
        let (a1, b1) = (self.located(a, after)?, self.located(b, after)?);
        let merged = between.iter().any(|(_, pose, _)| {
            Located::of(pose, self.threshold).is_some_and(|pose| {
                let holds_both = |x: Located<'_>, y: Located<'_>| {
                    pose.body_box().contains(x.body_box().centre())
                        && pose.body_box().contains(y.body_box().centre())
                };
                holds_both(a0, b0) || holds_both(a1, b1)
            })
        });
        if !merged {
            return None;
        }
        let shift_a = self.expected_shift(a, before, gap);
        let shift_b = self.expected_shift(b, before, gap);
        let straight_a = pose_distance(a0, shift_a, a1, self.threshold);
        let straight_b = pose_distance(b0, shift_b, b1, self.threshold);
        let swapped_a = pose_distance(a0, shift_a, b1, self.threshold);
        let swapped_b = pose_distance(b0, shift_b, a1, self.threshold);
        let allowed = self.stitching.allowed_shift(gap);
        let plausible = swapped_a <= allowed
            && swapped_b <= allowed
            && self.sizes_match(a0, b1)
            && self.sizes_match(b0, a1);
        let clear = swapped_a < straight_a
            && swapped_b < straight_b
            && (swapped_a + swapped_b) * self.limits.evidence_ratio <= straight_a + straight_b;
        if !plausible || !clear {
            return None;
        }
        // Each track's own person before and after the stretch, to tell whose the poses in
        // between are: `a` goes on as `b` after the swap, and `b` as `a`.
        let ends = [(a0, b1), (b0, a1)];
        let misfit = |pose: &Pose, person: usize| -> f32 {
            let Some(pose) = Located::of(pose, self.threshold) else {
                return 0.0;
            };
            let (start, end) = ends[person];
            pose_distance(start, (0.0, 0.0), pose, self.threshold).min(pose_distance(
                end,
                (0.0, 0.0),
                pose,
                self.threshold,
            ))
        };
        let mut cuts: Vec<Timestamp> = between.iter().map(|(at, _, _)| *at).collect();
        cuts.push(after);
        cuts.sort_unstable();
        cuts.dedup();
        cuts.into_iter()
            .map(|cut| {
                let cost: f32 = between
                    .iter()
                    .map(|(at, pose, in_a)| {
                        // Before the cut a pose stays with its track; from it, it goes over.
                        let person = usize::from(*in_a == (*at >= cut));
                        misfit(pose, person)
                    })
                    .sum();
                (cut, cost)
            })
            .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)))
            .map(|(cut, _)| cut)
    }

    /// Whether `a` and `b`, seen at the same time, are two people apart: both have a body size,
    /// and neither body box holds the other's centre.
    fn apart(&self, a: &Pose, b: &Pose) -> bool {
        match (
            Located::of(a, self.threshold),
            Located::of(b, self.threshold),
        ) {
            (Some(a), Some(b)) => {
                !a.body_box().contains(b.body_box().centre())
                    && !b.body_box().contains(a.body_box().centre())
            }
            _ => false,
        }
    }

    /// The pose of `track` at `at`, with its body box.
    fn located<'t>(&self, track: &'t PersonTrack, at: Timestamp) -> Option<Located<'t>> {
        Located::of(track.pose_at(at)?, self.threshold)
    }

    /// How far `track`, last seen at `before` as it was, is expected to move in `ahead`: its
    /// velocity over the half second before, or none when it was not seen then.
    fn expected_shift(
        &self,
        track: &PersonTrack,
        before: Timestamp,
        ahead: Duration,
    ) -> (f32, f32) {
        let Some(now) = self.located(track, before) else {
            return (0.0, 0.0);
        };
        let earliest = before.offset().saturating_sub(VELOCITY_BASELINE);
        let latest = before.offset().saturating_sub(MIN_VELOCITY_BASELINE);
        let Some((then, earlier)) = track
            .poses()
            .iter()
            .filter(|(at, _)| at.offset() >= earliest && at.offset() <= latest)
            .find_map(|(at, pose)| Some((*at, Located::of(pose, self.threshold)?)))
        else {
            return (0.0, 0.0);
        };
        let elapsed = before.offset().saturating_sub(then.offset()).as_secs_f32();
        let (from, to): (Position, Position) =
            (earlier.body_box().centre(), now.body_box().centre());
        let velocity = ((to.x() - from.x()) / elapsed, (to.y() - from.y()) / elapsed);
        if !velocity.0.is_finite() || !velocity.1.is_finite() {
            return (0.0, 0.0);
        }
        let ahead = ahead.as_secs_f32();
        (velocity.0 * ahead, velocity.1 * ahead)
    }

    /// Whether `from` and `to` are of body sizes plausible for one person, by the stitching
    /// size ratio.
    fn sizes_match(&self, from: Located<'_>, to: Located<'_>) -> bool {
        let (from, to) = (from.body_box().diagonal(), to.body_box().diagonal());
        let ratio = from.max(to) / from.min(to);
        ratio.is_finite() && ratio <= self.stitching.max_size_ratio()
    }
}

/// `a` and `b` with their poses from `cut` on exchanged; each keeps its track id.
fn exchange_from(a: &PersonTrack, b: &PersonTrack, cut: Timestamp) -> (PersonTrack, PersonTrack) {
    type Poses = Vec<(Timestamp, Pose)>;
    let split = |track: &PersonTrack| -> (Poses, Poses) {
        track.poses().iter().cloned().partition(|(at, _)| *at < cut)
    };
    let (mut a_before, a_after) = split(a);
    let (mut b_before, b_after) = split(b);
    a_before.extend(b_after);
    b_before.extend(a_after);
    let rebuilt = |id: TrackId, poses: Vec<(Timestamp, Pose)>| {
        PersonTrack::new(id, poses).unwrap_or_else(|_| {
            unreachable!("two tracks cut at one timestamp have increasing poses")
        })
    };
    (rebuilt(a.id(), a_before), rebuilt(b.id(), b_before))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{merged_pose, pose_at, threshold};
    use body::BodyBox;

    fn repair() -> SwapRepair {
        SwapRepair::new(threshold(), StitchingLimits::default(), SwapLimits::DEFAULT)
    }

    fn at(index: u64) -> Timestamp {
        Timestamp::from_millis(index * 100)
    }

    /// A track `id` with, at each sample of a 100 ms timeline, the pose `pose_of` gives for it,
    /// if any.
    fn track(
        id: u32,
        samples: core::ops::Range<u64>,
        pose_of: impl Fn(u64) -> Option<Pose>,
    ) -> PersonTrack {
        let poses = samples
            .filter_map(|index| Some((at(index), pose_of(index)?)))
            .collect();
        PersonTrack::new(TrackId::new(id), poses).unwrap()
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

    /// Two dancers standing at 0.5 and 0.75: from sample 11 to 14 the estimator finds only a
    /// pose spread over both, which went to the first track; then the two tracks go on with
    /// each other's dancer.
    fn swapped_tracks() -> Vec<PersonTrack> {
        let (left, right) = (pose_at(0.5, 0.8), pose_at(0.75, 0.8));
        let merged = merged_pose(0.5, 0.75, 0.6);
        let first = track(0, 0..30, |index| match index {
            0..=10 => Some(left.clone()),
            11..=14 => Some(merged.clone()),
            _ => Some(right.clone()),
        });
        let second = track(1, 0..30, |index| match index {
            0..=10 => Some(right.clone()),
            11..=14 => None,
            _ => Some(left.clone()),
        });
        vec![first, second]
    }

    #[test]
    fn undoes_a_swap_across_a_stretch_of_merged_poses() {
        let (tracks, swaps) = repair().repair(swapped_tracks());
        assert_eq!(
            swaps,
            vec![RepairedSwap {
                tracks: (TrackId::new(0), TrackId::new(1)),
                at: at(15),
            }]
        );
        assert_eq!(tracks[0].id(), TrackId::new(0));
        assert_eq!(tracks[1].id(), TrackId::new(1));
        let merged_centre = path(&swapped_tracks()[0])[11];
        let first: Vec<i32> = [vec![50; 11], vec![merged_centre; 4], vec![50; 15]].concat();
        assert_eq!(
            path(&tracks[0]),
            first,
            "the left dancer, and the merged poses"
        );
        assert_eq!(path(&tracks[1]), [vec![75; 11], vec![75; 15]].concat());
    }

    #[test]
    fn repairing_again_changes_nothing() {
        let (tracks, _) = repair().repair(swapped_tracks());
        let (again, swaps) = repair().repair(tracks.clone());
        assert_eq!(swaps, Vec::new());
        assert_eq!(again, tracks);
    }

    #[test]
    fn cuts_where_the_poses_in_between_fit_their_people_best() {
        // As at 71 s of the two-dancer video: the left dancer is found alone in the stretch,
        // and the right one twice, in the track that then goes on with her, before the other
        // track goes on with the left one.
        let (left, right) = (pose_at(0.5, 0.8), pose_at(0.75, 0.8));
        let left = || Some(left.clone());
        let right = || Some(right.clone());
        let merged = || Some(merged_pose(0.5, 0.75, 0.6));
        let first = track(0, 0..26, |index| match index {
            0..=10 | 13..=14 => left(),
            11..=12 => merged(),
            _ => right(),
        });
        let second = track(1, 0..26, |index| match index {
            0..=10 => right(),
            11..=12 => None,
            13..=16 => merged(),
            _ => left(),
        });
        let (tracks, swaps) = repair().repair(vec![first, second]);
        assert_eq!(swaps.len(), 1);
        assert_eq!(swaps[0].at, at(15));
        // Apart from the merged poses, which are nobody's, each track has its own dancer.
        let merged_centre = path(&swapped_tracks()[0])[11];
        let own = |track: &PersonTrack| -> Vec<i32> {
            path(track)
                .into_iter()
                .filter(|&x| x != merged_centre)
                .collect()
        };
        assert_eq!(own(&tracks[0]), vec![50; 22]);
        assert_eq!(own(&tracks[1]), vec![75; 22]);
    }

    #[test]
    fn leaves_dancers_who_cross_and_really_change_sides() {
        // Walking towards each other at one height, the second one hidden as they cross, a
        // pose spread over both found where they meet.
        let step = |index: u64| f32::from(u8::try_from(index).unwrap()) * 0.05;
        let first = track(0, 0..13, |index| {
            let x = 0.3 + step(index);
            Some(if index == 6 {
                merged_pose(0.55, 0.65, 0.6)
            } else {
                pose_at(x, 0.8)
            })
        });
        let second = track(1, 0..13, |index| {
            (!(5..=7).contains(&index)).then(|| pose_at(0.9 - step(index), 0.8))
        });
        let tracks = vec![first, second];
        let (repaired, swaps) = repair().repair(tracks.clone());
        assert_eq!(swaps, Vec::new());
        assert_eq!(repaired, tracks);
    }

    #[test]
    fn needs_a_merged_pose_between_the_two() {
        // The same exchange, with both dancers simply not found in between: no sign that the
        // tracks were confused.
        let (left, right) = (pose_at(0.5, 0.8), pose_at(0.75, 0.8));
        let first = track(0, 0..30, |index| match index {
            0..=10 => Some(left.clone()),
            11..=14 => None,
            _ => Some(right.clone()),
        });
        let second = track(1, 0..30, |index| match index {
            0..=10 => Some(right.clone()),
            11..=14 => None,
            _ => Some(left.clone()),
        });
        let (_, swaps) = repair().repair(vec![first, second]);
        assert_eq!(swaps, Vec::new());
    }

    #[test]
    fn leaves_an_exchange_without_clear_evidence() {
        // After the stretch the two are found nearer each other, on swapped sides: swapping
        // fits better, but not three times better.
        let tracks = || {
            let merged = merged_pose(0.5, 0.8, 0.6);
            vec![
                track(0, 0..30, |index| match index {
                    0..=10 => Some(pose_at(0.5, 0.8)),
                    11..=14 => Some(merged.clone()),
                    _ => Some(pose_at(0.72, 0.8)),
                }),
                track(1, 0..30, |index| match index {
                    0..=10 => Some(pose_at(0.8, 0.8)),
                    11..=14 => None,
                    _ => Some(pose_at(0.58, 0.8)),
                }),
            ]
        };
        assert_eq!(repair().repair(tracks()).1, Vec::new());
        let bold = SwapLimits::new(SwapLimits::DEFAULT_WINDOW, 2.0).unwrap();
        let bolder = SwapRepair::new(threshold(), StitchingLimits::default(), bold);
        assert_eq!(
            bolder.repair(tracks()).1.len(),
            1,
            "with an evidence ratio of 2"
        );
    }

    #[test]
    fn leaves_a_stretch_longer_than_the_swap_window() {
        let (left, right) = (pose_at(0.5, 0.8), pose_at(0.75, 0.8));
        let merged = merged_pose(0.5, 0.75, 0.6);
        let tracks = || {
            vec![
                track(0, 0..40, |index| match index {
                    0..=10 => Some(left.clone()),
                    11..=26 => Some(merged.clone()),
                    _ => Some(right.clone()),
                }),
                track(1, 0..40, |index| match index {
                    0..=10 => Some(right.clone()),
                    11..=26 => None,
                    _ => Some(left.clone()),
                }),
            ]
        };
        assert_eq!(repair().repair(tracks()).1, Vec::new(), "1.7 s");
        let wide = SwapLimits::new(Duration::from_secs(2), SwapLimits::DEFAULT_EVIDENCE_RATIO);
        let wider = SwapRepair::new(threshold(), StitchingLimits::default(), wide.unwrap());
        assert_eq!(wider.repair(tracks()).1.len(), 1);
    }

    #[test]
    fn a_swap_must_be_a_plausible_hand_over() {
        // The track of the dancer on the right goes on with a child half her size.
        let (left, right, child) = (pose_at(0.5, 0.8), pose_at(0.8, 0.8), pose_at(0.5, 0.35));
        let merged = merged_pose(0.5, 0.8, 0.6);
        let first = track(0, 0..30, |index| match index {
            0..=10 => Some(left.clone()),
            11..=14 => Some(merged.clone()),
            _ => Some(right.clone()),
        });
        let second = track(1, 0..30, |index| match index {
            0..=10 => Some(right.clone()),
            11..=14 => None,
            _ => Some(child.clone()),
        });
        assert_eq!(repair().repair(vec![first, second]).1, Vec::new());
    }

    #[test]
    fn undoes_a_swap_and_its_swap_back() {
        // The two-dancer video's tracks swapped at 71 s and back at 130 s.
        let (left, right) = (pose_at(0.5, 0.8), pose_at(0.75, 0.8));
        let merged = merged_pose(0.5, 0.75, 0.6);
        let first = track(0, 0..60, |index| match index {
            0..=10 | 45.. => Some(left.clone()),
            11..=14 | 41..=44 => Some(merged.clone()),
            _ => Some(right.clone()),
        });
        let second = track(1, 0..60, |index| match index {
            0..=10 | 45.. => Some(right.clone()),
            11..=14 | 41..=44 => None,
            _ => Some(left.clone()),
        });
        let (tracks, swaps) = repair().repair(vec![first, second]);
        // Back at 130 s, the merged poses were in the second track: they go over with the left
        // dancer.
        assert_eq!(
            swaps.iter().map(|swap| swap.at).collect::<Vec<_>>(),
            vec![at(15), at(41)]
        );
        assert!(path(&tracks[0]).iter().all(|&x| x < 70));
        assert!(path(&tracks[1]).iter().all(|&x| x == 75));
    }

    #[test]
    fn repairs_nothing_with_a_swap_window_of_zero_or_tracks_apart_in_time() {
        let never = SwapLimits::new(Duration::ZERO, 3.0).unwrap();
        let tracks = swapped_tracks();
        let (kept, swaps) =
            SwapRepair::new(threshold(), StitchingLimits::default(), never).repair(tracks.clone());
        assert_eq!((kept, swaps), (tracks, Vec::new()));
        let earlier = track(0, 0..10, |_| Some(pose_at(0.5, 0.8)));
        let later = track(1, 20..30, |_| Some(pose_at(0.75, 0.8)));
        assert_eq!(repair().repair(vec![earlier, later]).1, Vec::new());
        assert_eq!(repair().repair(Vec::new()), (Vec::new(), Vec::new()));
    }

    #[test]
    fn validates_the_swap_limits() {
        assert_eq!(SwapLimits::default(), SwapLimits::DEFAULT);
        assert_eq!(SwapLimits::DEFAULT.window(), Duration::from_millis(1500));
        assert_eq!(SwapLimits::DEFAULT.evidence_ratio(), 3.0);
        assert!(SwapLimits::new(SwapLimits::MAX_WINDOW, 1.0).is_ok());
        let too_long = SwapLimits::MAX_WINDOW + Duration::from_millis(1);
        assert_eq!(
            SwapLimits::new(too_long, 3.0),
            Err(SwapLimitsError::Window(too_long))
        );
        for ratio in [0.99, -1.0, f32::NAN, f32::INFINITY] {
            assert!(matches!(
                SwapLimits::new(SwapLimits::DEFAULT_WINDOW, ratio),
                Err(SwapLimitsError::EvidenceRatio(_))
            ));
        }
        assert!(
            SwapLimitsError::Window(too_long)
                .to_string()
                .contains("3.001")
        );
        assert!(
            SwapLimitsError::EvidenceRatio(0.5)
                .to_string()
                .contains("0.5")
        );
    }
}
