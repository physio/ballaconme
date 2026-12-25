//! Re-linking: joining the person tracks of one person that camera cuts split, by their
//! clothing signatures.

use core::fmt;

use crate::{CameraCuts, ClothingSignature, PersonTrack, Timestamp, TrackId};

/// When two person tracks on the two sides of a camera cut are re-linked:
///
/// - the **relink distance**: their signature distance is at most this (0.1 by default);
/// - the **ambiguity margin**: no other track on screen at the same time as one of them lies
///   within this of that distance from the other (0.05 by default);
/// - the **minimum samples**: a part of two signatures is compared only when both were seen
///   with it in at least this many clothing samples (5 by default, at least 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RelinkLimits {
    max_distance: f32,
    ambiguity_margin: f32,
    min_samples: u32,
}

/// Why relink limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RelinkLimitsError {
    /// The relink distance or the ambiguity margin is negative or not finite. Holds the value.
    Distance(f32),
    /// The minimum samples is zero.
    NoSamples,
}

impl fmt::Display for RelinkLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Distance(value) => write!(
                f,
                "a relink distance or ambiguity margin must be finite and not negative, not {value}"
            ),
            Self::NoSamples => write!(f, "the minimum samples must be at least 1"),
        }
    }
}

impl std::error::Error for RelinkLimitsError {}

impl RelinkLimits {
    /// The relink distance used by default.
    pub const DEFAULT_MAX_DISTANCE: f32 = 0.1;
    /// The ambiguity margin used by default.
    pub const DEFAULT_AMBIGUITY_MARGIN: f32 = 0.05;
    /// The minimum samples used by default.
    pub const DEFAULT_MIN_SAMPLES: u32 = 5;
    /// The limits used by default.
    pub const DEFAULT: Self = Self {
        max_distance: Self::DEFAULT_MAX_DISTANCE,
        ambiguity_margin: Self::DEFAULT_AMBIGUITY_MARGIN,
        min_samples: Self::DEFAULT_MIN_SAMPLES,
    };

    /// Limits of a relink distance of `max_distance`, an ambiguity margin of
    /// `ambiguity_margin` and a minimum samples of `min_samples`.
    ///
    /// # Errors
    ///
    /// Returns [`RelinkLimitsError::Distance`] when `max_distance` or `ambiguity_margin` is
    /// negative or not finite, and [`RelinkLimitsError::NoSamples`] when `min_samples` is zero.
    pub fn new(
        max_distance: f32,
        ambiguity_margin: f32,
        min_samples: u32,
    ) -> Result<Self, RelinkLimitsError> {
        for value in [max_distance, ambiguity_margin] {
            if !value.is_finite() || value < 0.0 {
                return Err(RelinkLimitsError::Distance(value));
            }
        }
        if min_samples == 0 {
            return Err(RelinkLimitsError::NoSamples);
        }
        Ok(Self {
            max_distance,
            ambiguity_margin,
            min_samples,
        })
    }

    /// The relink distance.
    #[must_use]
    pub const fn max_distance(self) -> f32 {
        self.max_distance
    }

    /// The ambiguity margin.
    #[must_use]
    pub const fn ambiguity_margin(self) -> f32 {
        self.ambiguity_margin
    }

    /// The minimum samples.
    #[must_use]
    pub const fn min_samples(self) -> u32 {
        self.min_samples
    }
}

impl Default for RelinkLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Re-links the person tracks of one person that camera cuts split, by their clothing
/// signatures.
///
/// Two person tracks, or two groups of tracks already re-linked, are re-linked when:
/// - they share no shot: a camera cut lies between every track of one and every track of the
///   other, so they are never on screen together, and re-linking never does the work of track
///   stitching inside a shot;
/// - their signature distance is at most the relink distance;
/// - the match is clear: no other track on screen at the same time as one of them (their first
///   and last poses overlapping in time) is within the ambiguity margin of that distance from
///   the other. People dressed alike, or a group in uniform, are left apart: no join is better
///   than a wrong one.
///
/// The nearest pair is re-linked first (on a tie, the one with the smaller track ids), and its
/// signature is the two merged, until no pair is left. Tracks without a signature are never
/// re-linked, and a video without camera cuts has nothing to re-link.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TrackRelinking {
    limits: RelinkLimits,
}

/// A track, or tracks already re-linked.
#[derive(Debug, Clone)]
struct Group {
    ids: Vec<TrackId>,
    shots: Vec<usize>,
    spans: Vec<(Timestamp, Timestamp)>,
    signature: ClothingSignature,
}

impl Group {
    fn shares_shot(&self, other: &Self) -> bool {
        self.shots.iter().any(|shot| other.shots.contains(shot))
    }

    fn on_screen_with(&self, other: &Self) -> bool {
        self.spans.iter().any(|&(start, end)| {
            other
                .spans
                .iter()
                .any(|&(other_start, other_end)| start <= other_end && other_start <= end)
        })
    }

    fn absorb(&mut self, other: Self) {
        self.ids.extend(other.ids);
        self.ids.sort_unstable();
        self.shots.extend(other.shots);
        self.shots.sort_unstable();
        self.shots.dedup();
        self.spans.extend(other.spans);
        self.signature = self.signature.merged(other.signature);
    }
}

impl TrackRelinking {
    /// Re-linking with `limits`.
    #[must_use]
    pub const fn new(limits: RelinkLimits) -> Self {
        Self { limits }
    }

    /// The relink limits.
    #[must_use]
    pub const fn limits(self) -> RelinkLimits {
        self.limits
    }

    /// The groups of `tracks` that are one person, each of at least two track ids in
    /// increasing order, the groups in the order of their first track id. `signature` gives the
    /// clothing signature of a track, if any; `cuts` are the camera cuts of the video.
    #[must_use]
    pub fn relink(
        self,
        tracks: &[PersonTrack],
        signature: impl Fn(TrackId) -> Option<ClothingSignature>,
        cuts: &CameraCuts,
    ) -> Vec<Vec<TrackId>> {
        if cuts.is_empty() {
            return Vec::new();
        }
        let mut groups: Vec<Group> = tracks
            .iter()
            .filter_map(|track| {
                let mut shots: Vec<usize> = track
                    .poses()
                    .iter()
                    .map(|(at, _)| cuts.shot_of(*at))
                    .collect();
                shots.dedup();
                Some(Group {
                    ids: vec![track.id()],
                    shots,
                    spans: vec![(track.first_seen(), track.last_seen())],
                    signature: signature(track.id())?,
                })
            })
            .collect();
        groups.sort_by_key(|group| group.ids[0]);
        while let Some((first, second)) = self.nearest_clear_pair(&groups) {
            let absorbed = groups.remove(second);
            groups[first].absorb(absorbed);
        }
        groups
            .into_iter()
            .filter(|group| group.ids.len() >= 2)
            .map(|group| group.ids)
            .collect()
    }

    /// The indices of the nearest pair of `groups` that may be re-linked, the first smaller.
    fn nearest_clear_pair(self, groups: &[Group]) -> Option<(usize, usize)> {
        let mut best: Option<(f32, usize, usize)> = None;
        for first in 0..groups.len() {
            for second in first + 1..groups.len() {
                let (a, b) = (&groups[first], &groups[second]);
                if a.shares_shot(b) {
                    continue;
                }
                let Some(distance) = self.distance(a, b) else {
                    continue;
                };
                if distance > self.limits.max_distance
                    || self.is_ambiguous(groups, first, second, distance)
                {
                    continue;
                }
                // Groups are in the order of their first track id, so the first pair found at
                // a distance has the smaller ids.
                if best.is_none_or(|(nearest, _, _)| distance < nearest) {
                    best = Some((distance, first, second));
                }
            }
        }
        best.map(|(_, first, second)| (first, second))
    }

    /// Whether a group other than `first` and `second`, on screen at the same time as one of
    /// them, lies within the ambiguity margin of `distance` from the other.
    fn is_ambiguous(self, groups: &[Group], first: usize, second: usize, distance: f32) -> bool {
        let rival_within = distance + self.limits.ambiguity_margin;
        groups.iter().enumerate().any(|(index, rival)| {
            if index == first || index == second {
                return false;
            }
            [(first, second), (second, first)]
                .into_iter()
                .any(|(matched, other)| {
                    rival.on_screen_with(&groups[matched])
                        && self
                            .distance(rival, &groups[other])
                            .is_some_and(|rival_distance| rival_distance <= rival_within)
                })
        })
    }

    fn distance(self, a: &Group, b: &Group) -> Option<f32> {
        a.signature.distance(b.signature, self.limits.min_samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::pose_at;
    use crate::{ClothingColour, SignaturePart};

    const WHITE: [u8; 3] = [240, 240, 240];
    const YELLOW: [u8; 3] = [250, 230, 150];
    const JEANS: [u8; 3] = [70, 100, 140];
    const RED: [u8; 3] = [180, 40, 40];
    const ORANGE: [u8; 3] = [190, 90, 40];

    fn at(index: u64) -> Timestamp {
        Timestamp::from_millis(index * 100)
    }

    /// A track `id` seen at the samples `from..to` of a 100 ms timeline.
    fn track(id: u32, from: u64, to: u64) -> PersonTrack {
        PersonTrack::new(
            TrackId::new(id),
            (from..to)
                .map(|index| (at(index), pose_at(0.5, 0.5)))
                .collect(),
        )
        .unwrap()
    }

    fn dressed(torso: [u8; 3], legs: Option<[u8; 3]>) -> ClothingSignature {
        let part = |rgb: [u8; 3]| SignaturePart::new(ClothingColour::of_pixel(rgb), 20);
        ClothingSignature::new(part(torso), legs.and_then(part)).unwrap()
    }

    /// Cuts at 10 s and 20 s: three shots of 100 samples each.
    fn cuts() -> CameraCuts {
        CameraCuts::new(vec![at(100), at(200)]).unwrap()
    }

    fn relink(
        tracks: &[PersonTrack],
        signatures: &[(u32, ClothingSignature)],
        cuts: &CameraCuts,
    ) -> Vec<Vec<u32>> {
        TrackRelinking::default()
            .relink(
                tracks,
                |id| {
                    signatures
                        .iter()
                        .find(|(own, _)| *own == id.value())
                        .map(|(_, signature)| *signature)
                },
                cuts,
            )
            .into_iter()
            .map(|group| group.into_iter().map(TrackId::value).collect())
            .collect()
    }

    /// A wide shot of three people, a close-up of the first, and a wide shot again.
    fn performance() -> (Vec<PersonTrack>, Vec<(u32, ClothingSignature)>) {
        let tracks = vec![
            track(0, 0, 100),
            track(1, 0, 100),
            track(2, 0, 100),
            track(3, 100, 200),
            track(4, 200, 300),
            track(5, 200, 300),
            track(6, 200, 300),
        ];
        let signatures = vec![
            (0, dressed(YELLOW, Some(ORANGE))),
            (1, dressed(WHITE, Some(JEANS))),
            (2, dressed(WHITE, Some(RED))),
            (3, dressed(YELLOW, None)),
            (4, dressed(WHITE, Some(RED))),
            (5, dressed(YELLOW, Some(ORANGE))),
            (6, dressed(WHITE, Some(JEANS))),
        ];
        (tracks, signatures)
    }

    #[test]
    fn relinks_each_person_across_the_cuts_by_their_clothes() {
        let (tracks, signatures) = performance();
        assert_eq!(
            relink(&tracks, &signatures, &cuts()),
            vec![vec![0, 3, 5], vec![1, 6], vec![2, 4]]
        );
    }

    #[test]
    fn relinks_nothing_without_a_cut() {
        let (tracks, signatures) = performance();
        assert_eq!(relink(&tracks, &signatures, &CameraCuts::none()).len(), 0);
    }

    #[test]
    fn relinks_nothing_without_signatures() {
        let (tracks, _) = performance();
        assert_eq!(relink(&tracks, &[], &cuts()).len(), 0);
    }

    #[test]
    fn never_relinks_tracks_in_one_shot() {
        // Two tracks of the same clothes in the first shot, one after the other.
        let tracks = vec![track(0, 0, 40), track(1, 50, 100)];
        let same = dressed(WHITE, Some(JEANS));
        assert_eq!(relink(&tracks, &[(0, same), (1, same)], &cuts()).len(), 0);
    }

    #[test]
    fn does_not_relink_tracks_when_two_dancers_wear_the_same_clothes() {
        // Two children dressed alike in the first shot; one of them after the cut.
        let tracks = vec![track(0, 0, 100), track(1, 0, 100), track(2, 100, 200)];
        let uniform = dressed(WHITE, Some(JEANS));
        let signatures = [(0, uniform), (1, uniform), (2, uniform)];
        assert_eq!(relink(&tracks, &signatures, &cuts()).len(), 0);
    }

    #[test]
    fn does_not_relink_a_group_in_uniform() {
        let mut tracks = Vec::new();
        let mut signatures = Vec::new();
        let uniform = dressed(RED, Some(JEANS));
        for shot in 0..3 {
            for person in 0..4 {
                let id = shot * 4 + person;
                tracks.push(track(
                    id,
                    u64::from(shot) * 100,
                    u64::from(shot) * 100 + 100,
                ));
                signatures.push((id, uniform));
            }
        }
        assert_eq!(relink(&tracks, &signatures, &cuts()).len(), 0);
    }

    #[test]
    fn does_not_relink_similar_clothes_beyond_the_relink_distance() {
        let tracks = vec![track(0, 0, 100), track(1, 100, 200)];
        let signatures = [
            (0, dressed(WHITE, Some(JEANS))),
            (1, dressed(YELLOW, Some(JEANS))),
        ];
        assert_eq!(relink(&tracks, &signatures, &cuts()).len(), 0);
    }

    #[test]
    fn leaves_a_person_seen_on_one_side_of_the_cut_only() {
        // Someone only in the first shot, someone else only after it: different clothes.
        let tracks = vec![track(0, 0, 100), track(1, 100, 200)];
        let signatures = [
            (0, dressed(WHITE, Some(JEANS))),
            (1, dressed(WHITE, Some(RED))),
        ];
        assert_eq!(relink(&tracks, &signatures, &cuts()).len(), 0);
        let alone = vec![track(0, 0, 100)];
        assert_eq!(relink(&alone, &signatures, &cuts()).len(), 0);
    }

    #[test]
    fn does_not_relink_when_a_rival_on_screen_matches_almost_as_well() {
        // After the cut, two people whose clothes both lie near the one before it.
        let tracks = vec![track(0, 0, 100), track(1, 100, 200), track(2, 150, 200)];
        let signatures = [
            (0, dressed([200, 200, 200], None)),
            (1, dressed([210, 210, 210], None)),
            (2, dressed([190, 190, 190], None)),
        ];
        assert_eq!(relink(&tracks, &signatures, &cuts()).len(), 0);
        // A rival not on screen at the same time is no rival: it may be the same person again.
        let later = vec![track(0, 0, 100), track(1, 100, 140), track(2, 150, 200)];
        assert_eq!(relink(&later, &signatures, &cuts()), vec![vec![0, 1]]);
    }

    #[test]
    fn does_not_relink_a_signature_of_too_few_samples() {
        let tracks = vec![track(0, 0, 100), track(1, 100, 200)];
        let glimpse =
            ClothingSignature::new(SignaturePart::new(ClothingColour::of_pixel(WHITE), 4), None)
                .unwrap();
        let signatures = [(0, dressed(WHITE, None)), (1, glimpse)];
        assert_eq!(relink(&tracks, &signatures, &cuts()).len(), 0);
    }

    #[test]
    fn relinking_is_the_same_whatever_the_order_of_the_tracks() {
        let (mut tracks, signatures) = performance();
        tracks.reverse();
        assert_eq!(
            relink(&tracks, &signatures, &cuts()),
            vec![vec![0, 3, 5], vec![1, 6], vec![2, 4]]
        );
    }

    #[test]
    fn validates_the_relink_limits() {
        let limits = RelinkLimits::new(0.2, 0.0, 1).unwrap();
        assert_eq!(limits.max_distance(), 0.2);
        assert_eq!(limits.ambiguity_margin(), 0.0);
        assert_eq!(limits.min_samples(), 1);
        assert_eq!(TrackRelinking::new(limits).limits(), limits);
        assert_eq!(
            RelinkLimits::new(-0.1, 0.0, 1),
            Err(RelinkLimitsError::Distance(-0.1))
        );
        assert!(matches!(
            RelinkLimits::new(0.1, f32::NAN, 1),
            Err(RelinkLimitsError::Distance(_))
        ));
        assert_eq!(
            RelinkLimits::new(0.1, 0.05, 0),
            Err(RelinkLimitsError::NoSamples)
        );
        assert_eq!(RelinkLimits::default(), RelinkLimits::DEFAULT);
        assert!(
            RelinkLimitsError::NoSamples
                .to_string()
                .contains("at least 1")
        );
        assert!(
            RelinkLimitsError::Distance(-1.0)
                .to_string()
                .contains("not negative")
        );
    }

    #[test]
    fn a_relink_distance_of_zero_relinks_only_identical_clothes() {
        let (tracks, signatures) = performance();
        let strict = TrackRelinking::new(RelinkLimits::new(0.0, 0.0, 5).unwrap());
        let groups = strict.relink(
            &tracks,
            |id| {
                signatures
                    .iter()
                    .find(|(own, _)| *own == id.value())
                    .map(|(_, signature)| *signature)
            },
            &cuts(),
        );
        // The clothes of each person are identical in every shot.
        let ids: Vec<Vec<u32>> = groups
            .into_iter()
            .map(|group| group.into_iter().map(TrackId::value).collect())
            .collect();
        assert_eq!(ids, vec![vec![0, 3, 5], vec![1, 6], vec![2, 4]]);
    }
}
