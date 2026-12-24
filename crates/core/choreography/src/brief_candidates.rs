//! Brief candidates: the people on screen too little, for the video they are in, to be offered
//! to the teacher without asking.

use core::fmt;
use core::time::Duration;

use crate::{Cast, DanceSegmentDetector, PersonTrack, TrackId};

/// The screen time a candidate needs, for the video it is in, to be offered to the teacher
/// without asking: the **screen time share** of the dance time, at least the **screen time
/// floor**, and never more than the dance time itself.
///
/// The defaults (10 % and 5 s) hide, in a 3-minute video, a person seen for less than 18 s,
/// and in a 30 s clip one seen for less than 5 s, while a group of dancers on screen for most of
/// the video all pass. The cap at the dance time lets a person seen throughout a clip shorter
/// than the floor pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenTimeThreshold {
    share: f32,
    floor: Duration,
}

/// Why a screen time threshold is not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScreenTimeThresholdError {
    /// The screen time share is not a finite number from 0 to 1. Holds the value.
    Share(f32),
}

impl fmt::Display for ScreenTimeThresholdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Share(value) => write!(
                f,
                "a screen time share must be a finite number from 0 to 1, not {value}"
            ),
        }
    }
}

impl std::error::Error for ScreenTimeThresholdError {}

impl ScreenTimeThreshold {
    /// The screen time share used by default: a tenth of the dance time.
    pub const DEFAULT_SHARE: f32 = 0.1;
    /// The screen time floor used by default.
    pub const DEFAULT_FLOOR: Duration = Duration::from_secs(5);

    /// A threshold of `share` of the dance time, at least `floor`.
    ///
    /// # Errors
    ///
    /// Returns [`ScreenTimeThresholdError::Share`] when `share` is not finite or lies outside
    /// 0 to 1.
    pub fn new(share: f32, floor: Duration) -> Result<Self, ScreenTimeThresholdError> {
        if !share.is_finite() || !(0.0..=1.0).contains(&share) {
            return Err(ScreenTimeThresholdError::Share(share));
        }
        Ok(Self { share, floor })
    }

    /// The share of the dance time a candidate needs, from 0 to 1.
    #[must_use]
    pub const fn share(self) -> f32 {
        self.share
    }

    /// The least screen time a candidate needs, whatever the dance time.
    #[must_use]
    pub const fn floor(self) -> Duration {
        self.floor
    }

    /// The screen time a candidate needs in a video danced for `dance_time`, to the
    /// millisecond: the share of it, at least the floor, at most `dance_time` itself.
    #[must_use]
    pub fn for_dance_time(self, dance_time: Duration) -> Duration {
        let millis = (dance_time.as_secs_f64() * f64::from(self.share) * 1000.0).round();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the share is from 0 to 1, so the product is finite, non-negative and at \
                      most the dance time in milliseconds"
        )]
        let share = Duration::from_millis(millis as u64);
        share.max(self.floor).min(dance_time)
    }
}

impl Default for ScreenTimeThreshold {
    fn default() -> Self {
        Self {
            share: Self::DEFAULT_SHARE,
            floor: Self::DEFAULT_FLOOR,
        }
    }
}

/// The dance time of `cast`: the total length of the dance segments `detector` finds in the
/// proposed candidate's choreography, or the video duration when it finds none.
///
/// It is measured on the proposed candidate, not on the reference dancer, so that choosing
/// another reference dancer never changes which candidates are brief.
#[must_use]
pub fn dance_time(cast: &Cast, detector: DanceSegmentDetector) -> Duration {
    let segments = detector.detect(&cast.proposed_choreography());
    let danced: Duration = segments
        .as_slice()
        .iter()
        .map(|segment| segment.duration())
        .sum();
    if danced.is_zero() {
        cast.video().duration()
    } else {
        danced
    }
}

/// The brief candidates of a cast: those whose screen time, over the whole video, is below the
/// screen time threshold for its dance time. The proposed candidate and the reference dancer
/// are never brief, so at least one candidate is always offered and a teacher's past choice
/// never disappears.
///
/// Screen time is measured over the whole video, not only inside the dance time: the dance
/// time comes from one person's dance segments, and a camera cut that splits the dancer into
/// two person tracks would otherwise leave the second part with no screen time at all. The
/// dance time only sets the scale.
///
/// Brief candidates stay in the cast (track everyone, select later): the ready screen hides them
/// until the teacher asks to show everyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefCandidates {
    dance_time: Duration,
    required_screen_time: Duration,
    brief: Vec<TrackId>,
}

impl BriefCandidates {
    /// The brief candidates of `cast`, its dance time found by `detector`, judged by
    /// `threshold`.
    #[must_use]
    pub fn of(cast: &Cast, detector: DanceSegmentDetector, threshold: ScreenTimeThreshold) -> Self {
        let dance_time = dance_time(cast, detector);
        let required_screen_time = threshold.for_dance_time(dance_time);
        let proposed = cast.proposed().id();
        let reference_dancer = cast.reference_dancer();
        let brief = cast
            .candidates()
            .iter()
            .filter(|track| track.id() != proposed && track.id() != reference_dancer)
            .filter(|track| track.screen_time(cast.sampling_rate()) < required_screen_time)
            .map(PersonTrack::id)
            .collect();
        Self {
            dance_time,
            required_screen_time,
            brief,
        }
    }

    /// The dance time of the cast.
    #[must_use]
    pub const fn dance_time(&self) -> Duration {
        self.dance_time
    }

    /// The screen time a candidate needs not to be brief.
    #[must_use]
    pub const fn required_screen_time(&self) -> Duration {
        self.required_screen_time
    }

    /// Whether the candidate `id` is brief. A track that is not a candidate is not.
    #[must_use]
    pub fn contains(&self, id: TrackId) -> bool {
        self.brief.contains(&id)
    }

    /// How many candidates are brief.
    #[must_use]
    pub fn len(&self) -> usize {
        self.brief.len()
    }

    /// Whether no candidate is brief.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.brief.is_empty()
    }

    /// The offered candidates of `cast`, the one these brief candidates were found in: those
    /// that are not brief, in ranking order. Never empty.
    #[must_use]
    pub fn offered<'cast>(&self, cast: &'cast Cast) -> Vec<&'cast PersonTrack> {
        cast.candidates()
            .iter()
            .filter(|track| !self.contains(track.id()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate};
    use crate::{FrameRate, Timestamp, VideoInfo};
    use body::{Confidence, Keypoint, Pose};

    fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    fn detector() -> DanceSegmentDetector {
        DanceSegmentDetector::new(Confidence::new(0.3).unwrap())
    }

    fn sampling() -> FrameRate {
        rate(10.0)
    }

    /// A pose that jumps between two heights on alternate samples: someone dancing.
    fn jumping(x: f32, index: u64) -> Pose {
        let lift = if index.is_multiple_of(2) { 0.0 } else { 0.1 };
        let pose = pose_at(x, 0.8);
        Pose::from_fn(|landmark| {
            let keypoint = pose.keypoint(landmark);
            Keypoint::from_raw(keypoint.position().x(), keypoint.position().y() + lift, 0.9)
                .unwrap()
        })
    }

    /// A track `id` with a pose at each 100 ms sample from `start` for `count` samples, made
    /// by `pose_of` from the sample index.
    fn track(id: u32, start: u64, count: u64, pose_of: impl Fn(u64) -> Pose) -> PersonTrack {
        let poses = (start..start + count)
            .map(|index| (Timestamp::from_millis(index * 100), pose_of(index)))
            .collect();
        PersonTrack::new(TrackId::new(id), poses).unwrap()
    }

    /// Someone dancing at `x`, from sample `start` for `count` samples.
    fn dancer(id: u32, x: f32, start: u64, count: u64) -> PersonTrack {
        track(id, start, count, |index| jumping(x, index))
    }

    /// Someone standing still at `x`, from sample `start` for `count` samples.
    fn bystander(id: u32, x: f32, start: u64, count: u64) -> PersonTrack {
        track(id, start, count, |_| pose_at(x, 0.8))
    }

    /// A cast of a video `seconds` long sampled at 10 fps, with `candidates` ranked as given.
    fn cast(seconds: u64, candidates: Vec<PersonTrack>) -> Cast {
        let timeline = (0..seconds * 10)
            .map(|index| Timestamp::from_millis(index * 100))
            .collect();
        Cast::new(
            VideoInfo::new(secs(seconds), rate(25.0)),
            sampling(),
            timeline,
            candidates,
        )
        .unwrap()
    }

    fn brief_ids(cast: &Cast) -> Vec<u32> {
        let brief = BriefCandidates::of(cast, detector(), ScreenTimeThreshold::default());
        cast.candidates()
            .iter()
            .map(PersonTrack::id)
            .filter(|&id| brief.contains(id))
            .map(TrackId::value)
            .collect()
    }

    #[test]
    fn defaults_to_a_tenth_of_the_dance_time_and_at_least_five_seconds() {
        let threshold = ScreenTimeThreshold::default();
        assert!((threshold.share() - 0.1).abs() < f32::EPSILON);
        assert_eq!(threshold.floor(), secs(5));
        assert_eq!(
            ScreenTimeThreshold::new(0.1, secs(5)).unwrap(),
            threshold,
            "the defaults are a valid threshold"
        );
    }

    #[test]
    fn needs_a_share_of_a_long_dance_time() {
        let threshold = ScreenTimeThreshold::default();
        assert_eq!(threshold.for_dance_time(secs(180)), secs(18));
        assert_eq!(
            threshold.for_dance_time(secs(100)),
            secs(10),
            "rounded to the millisecond, not a hair above"
        );
        assert_eq!(
            threshold.for_dance_time(Duration::from_millis(123_456)),
            Duration::from_millis(12_346)
        );
    }

    #[test]
    fn needs_at_least_the_floor_in_a_short_video() {
        let threshold = ScreenTimeThreshold::default();
        assert_eq!(threshold.for_dance_time(secs(30)), secs(5));
        assert_eq!(threshold.for_dance_time(secs(50)), secs(5));
    }

    #[test]
    fn never_needs_more_than_the_dance_time_itself() {
        let threshold = ScreenTimeThreshold::default();
        assert_eq!(threshold.for_dance_time(secs(3)), secs(3));
        assert_eq!(threshold.for_dance_time(Duration::ZERO), Duration::ZERO);
        let everything = ScreenTimeThreshold::new(1.0, Duration::ZERO).unwrap();
        assert_eq!(everything.for_dance_time(secs(60)), secs(60));
        let floor_only = ScreenTimeThreshold::new(0.0, secs(2)).unwrap();
        assert_eq!(floor_only.for_dance_time(secs(600)), secs(2));
    }

    #[test]
    fn refuses_a_share_that_is_not_from_zero_to_one() {
        for share in [-0.1, 1.01, f32::NAN, f32::INFINITY] {
            let refused = ScreenTimeThreshold::new(share, secs(5)).unwrap_err();
            assert!(matches!(refused, ScreenTimeThresholdError::Share(_)));
            assert!(refused.to_string().contains("screen time share"));
        }
        assert!(ScreenTimeThreshold::new(0.0, Duration::ZERO).is_ok());
        assert!(ScreenTimeThreshold::new(1.0, Duration::MAX).is_ok());
    }

    #[test]
    fn measures_the_dance_time_on_the_dance_segments_of_the_proposed_candidate() {
        // Dancing from 20 s to 80 s of a 100 s video.
        let mut cast = cast(
            100,
            vec![dancer(0, 0.5, 200, 600), bystander(1, 1.5, 0, 1000)],
        );
        let danced = dance_time(&cast, detector());
        assert!(
            danced > secs(55) && danced <= secs(60),
            "about the 60 s danced, not the 100 s of video: {danced:?}"
        );
        cast.choose_reference_dancer(TrackId::new(1)).unwrap();
        assert_eq!(
            dance_time(&cast, detector()),
            danced,
            "choosing another reference dancer changes nothing"
        );
    }

    #[test]
    fn takes_the_video_duration_as_the_dance_time_when_nobody_dances() {
        let cast = cast(40, vec![bystander(0, 0.5, 0, 100)]);
        assert_eq!(dance_time(&cast, detector()), secs(40));
    }

    #[test]
    fn hides_a_person_seen_for_seconds_in_a_long_video() {
        // A 3-minute video: the dancer throughout, a passer-by for 4 s, another dancer for 30 s.
        let cast = cast(
            180,
            vec![
                dancer(0, 0.5, 0, 1800),
                dancer(1, 1.2, 600, 300),
                dancer(2, 1.6, 900, 40),
            ],
        );
        let brief = BriefCandidates::of(&cast, detector(), ScreenTimeThreshold::default());
        assert!(brief.required_screen_time() > secs(17));
        assert_eq!(brief_ids(&cast), [2]);
        assert_eq!(brief.len(), 1);
        assert!(!brief.is_empty());
        let offered: Vec<u32> = brief
            .offered(&cast)
            .iter()
            .map(|track| track.id().value())
            .collect();
        assert_eq!(offered, [0, 1]);
    }

    #[test]
    fn hides_only_those_below_the_floor_in_a_short_video() {
        // A 20 s clip: 5 s on screen is enough, 4.9 s is not.
        let cast = cast(
            20,
            vec![
                dancer(0, 0.5, 0, 200),
                dancer(1, 1.2, 0, 50),
                dancer(2, 1.6, 0, 49),
            ],
        );
        let brief = BriefCandidates::of(&cast, detector(), ScreenTimeThreshold::default());
        assert_eq!(brief.required_screen_time(), secs(5));
        assert_eq!(brief_ids(&cast), [2]);
    }

    #[test]
    fn offers_a_candidate_on_screen_for_exactly_the_threshold() {
        // Nobody dances, so the dance time is the whole 100 s and the threshold 10 s.
        let cast = cast(
            100,
            vec![
                bystander(0, 0.5, 0, 1000),
                bystander(1, 1.2, 0, 100),
                bystander(2, 1.6, 0, 99),
            ],
        );
        let brief = BriefCandidates::of(&cast, detector(), ScreenTimeThreshold::default());
        assert_eq!(brief.dance_time(), secs(100));
        assert_eq!(brief.required_screen_time(), secs(10));
        assert_eq!(brief_ids(&cast), [2]);
    }

    #[test]
    fn always_offers_the_proposed_candidate_even_when_everyone_is_brief() {
        // A 2-minute video with nobody dancing: everyone is seen for less than the 12 s needed.
        let cast = cast(
            120,
            vec![
                bystander(0, 0.5, 0, 80),
                bystander(1, 1.2, 100, 60),
                bystander(2, 1.6, 300, 30),
            ],
        );
        let brief = BriefCandidates::of(&cast, detector(), ScreenTimeThreshold::default());
        assert_eq!(brief.required_screen_time(), secs(12));
        assert_eq!(brief_ids(&cast), [1, 2]);
        assert_eq!(brief.offered(&cast).len(), 1);
        assert_eq!(brief.offered(&cast)[0].id(), TrackId::new(0));
    }

    #[test]
    fn hides_nobody_in_a_group_dancing_together() {
        let cast = cast(
            60,
            (0..6)
                .map(|id| {
                    #[expect(clippy::cast_precision_loss, reason = "small test values")]
                    let x = 0.3 + id as f32 * 0.3;
                    dancer(id, x, 0, 570)
                })
                .collect(),
        );
        assert_eq!(brief_ids(&cast), Vec::<u32>::new());
        let brief = BriefCandidates::of(&cast, detector(), ScreenTimeThreshold::default());
        assert!(brief.is_empty());
        assert_eq!(brief.offered(&cast).len(), 6);
    }

    #[test]
    fn always_offers_the_reference_dancer_the_teacher_chose() {
        let mut cast = cast(
            180,
            vec![
                dancer(0, 0.5, 0, 1800),
                dancer(1, 1.2, 0, 40),
                dancer(2, 1.6, 0, 30),
            ],
        );
        cast.choose_reference_dancer(TrackId::new(2)).unwrap();
        assert_eq!(brief_ids(&cast), [1]);
    }

    #[test]
    fn hides_nobody_in_a_cast_of_one() {
        let cast = cast(180, vec![dancer(0, 0.5, 0, 30)]);
        let brief = BriefCandidates::of(&cast, detector(), ScreenTimeThreshold::default());
        assert!(brief.is_empty());
        assert!(!brief.contains(TrackId::new(0)));
        assert!(!brief.contains(TrackId::new(9)), "not a candidate at all");
        assert_eq!(brief.offered(&cast).len(), 1);
    }
}
