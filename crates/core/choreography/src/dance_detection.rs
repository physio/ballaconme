//! Dance segment detection: finding where in a choreography the reference dancer is visible
//! and dancing.

use core::fmt;
use core::time::Duration;

use body::{Confidence, Landmark, Pose};

use crate::{Choreography, DanceSegment, DanceSegments, PoseSample, Timestamp};

/// How much the reference dancer moves, in body sizes per second. Finite and never negative.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct MotionEnergy(f32);

impl MotionEnergy {
    /// No motion at all.
    pub const ZERO: Self = Self(0.0);

    /// A motion energy of `body_sizes_per_second`.
    ///
    /// # Errors
    ///
    /// Returns [`DanceDetectionError::InvalidMotionEnergy`] when the value is NaN, infinite or
    /// negative.
    pub fn new(body_sizes_per_second: f32) -> Result<Self, DanceDetectionError> {
        if body_sizes_per_second.is_finite() && body_sizes_per_second >= 0.0 {
            // Adding zero turns −0.0 into +0.0.
            Ok(Self(body_sizes_per_second + 0.0))
        } else {
            Err(DanceDetectionError::InvalidMotionEnergy(
                body_sizes_per_second,
            ))
        }
    }

    /// The motion energy in body sizes per second.
    #[must_use]
    pub const fn body_sizes_per_second(self) -> f32 {
        self.0
    }
}

/// Why the settings of dance segment detection are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DanceDetectionError {
    /// A motion energy was NaN, infinite or negative. Holds the rejected value.
    InvalidMotionEnergy(f32),
    /// The minimum reliable keypoints were zero or more than a pose has. Holds the rejected
    /// count.
    InvalidMinReliableKeypoints(usize),
    /// The motion window was zero.
    ZeroMotionWindow,
}

impl fmt::Display for DanceDetectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMotionEnergy(value) => write!(
                f,
                "a motion energy must be finite and not negative, got {value}"
            ),
            Self::InvalidMinReliableKeypoints(count) => write!(
                f,
                "the minimum reliable keypoints must lie between 1 and {}, got {count}",
                Landmark::COUNT
            ),
            Self::ZeroMotionWindow => write!(f, "the motion window must not be zero"),
        }
    }
}

impl std::error::Error for DanceDetectionError {}

/// Finds the dance segments of a choreography.
///
/// A pose sample is **dancing** when it is visible, with at least the minimum reliable
/// keypoints, and its motion energy over the motion window reaches the motion threshold.
/// Dancing stretches separated by dance pauses no longer than the maximum pause are joined, so
/// that a lost frame, a short pause or a frozen pose that belongs to the choreography does not
/// split a segment. Joined stretches shorter than the minimum segment length are dropped, so
/// that a gesture during an intro does not count as dancing.
///
/// The defaults suit a choreography sampled at 10 fps from a dance video. They are a first
/// estimate, to be tuned on real videos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DanceSegmentDetector {
    threshold: Confidence,
    min_reliable_keypoints: usize,
    motion_window: Duration,
    motion_threshold: MotionEnergy,
    max_pause: Duration,
    min_segment: Duration,
}

impl DanceSegmentDetector {
    /// How many reliable keypoints a pose needs, by default, for the reference dancer to be
    /// visible: more than a face and shoulders.
    pub const DEFAULT_MIN_RELIABLE_KEYPOINTS: usize = 10;
    /// The motion window used by default.
    pub const DEFAULT_MOTION_WINDOW: Duration = Duration::from_secs(1);
    /// The motion threshold used by default, in body sizes per second. Pose model jitter on a
    /// dancer standing still stays well below it.
    pub const DEFAULT_MOTION_THRESHOLD: f32 = 0.2;
    /// The longest dance pause filled in by default.
    pub const DEFAULT_MAX_PAUSE: Duration = Duration::from_secs(3);
    /// The shortest dance segment kept by default.
    pub const DEFAULT_MIN_SEGMENT: Duration = Duration::from_secs(3);

    /// A detector with the default settings, trusting only keypoints reliable under the pose
    /// model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self {
            threshold,
            min_reliable_keypoints: Self::DEFAULT_MIN_RELIABLE_KEYPOINTS,
            motion_window: Self::DEFAULT_MOTION_WINDOW,
            motion_threshold: MotionEnergy(Self::DEFAULT_MOTION_THRESHOLD),
            max_pause: Self::DEFAULT_MAX_PAUSE,
            min_segment: Self::DEFAULT_MIN_SEGMENT,
        }
    }

    /// The same detector, needing `count` reliable keypoints for the dancer to be visible.
    ///
    /// # Errors
    ///
    /// Returns [`DanceDetectionError::InvalidMinReliableKeypoints`] when `count` is zero or
    /// more than a pose has.
    pub const fn with_min_reliable_keypoints(
        self,
        count: usize,
    ) -> Result<Self, DanceDetectionError> {
        if count == 0 || count > Landmark::COUNT {
            return Err(DanceDetectionError::InvalidMinReliableKeypoints(count));
        }
        Ok(Self {
            min_reliable_keypoints: count,
            ..self
        })
    }

    /// The same detector, averaging motion over `window` centred on each sample.
    ///
    /// # Errors
    ///
    /// Returns [`DanceDetectionError::ZeroMotionWindow`] when `window` is zero.
    pub const fn with_motion_window(self, window: Duration) -> Result<Self, DanceDetectionError> {
        if window.is_zero() {
            return Err(DanceDetectionError::ZeroMotionWindow);
        }
        Ok(Self {
            motion_window: window,
            ..self
        })
    }

    /// The same detector, with `threshold` as the motion threshold.
    #[must_use]
    pub const fn with_motion_threshold(self, threshold: MotionEnergy) -> Self {
        Self {
            motion_threshold: threshold,
            ..self
        }
    }

    /// The same detector, filling in dance pauses up to `pause` long.
    #[must_use]
    pub const fn with_max_pause(self, pause: Duration) -> Self {
        Self {
            max_pause: pause,
            ..self
        }
    }

    /// The same detector, dropping dance segments shorter than `length`.
    #[must_use]
    pub const fn with_min_segment(self, length: Duration) -> Self {
        Self {
            min_segment: length,
            ..self
        }
    }

    /// The confidence threshold that makes a keypoint reliable.
    #[must_use]
    pub const fn threshold(self) -> Confidence {
        self.threshold
    }

    /// How many reliable keypoints a pose needs for the dancer to be visible.
    #[must_use]
    pub const fn min_reliable_keypoints(self) -> usize {
        self.min_reliable_keypoints
    }

    /// The span of time, centred on a sample, over which its motion energy is averaged.
    #[must_use]
    pub const fn motion_window(self) -> Duration {
        self.motion_window
    }

    /// The motion energy a visible sample needs to be dancing.
    #[must_use]
    pub const fn motion_threshold(self) -> MotionEnergy {
        self.motion_threshold
    }

    /// The longest dance pause that is filled in.
    #[must_use]
    pub const fn max_pause(self) -> Duration {
        self.max_pause
    }

    /// The shortest dance segment that is kept.
    #[must_use]
    pub const fn min_segment(self) -> Duration {
        self.min_segment
    }

    /// The dance segments of `choreography`. Empty when the reference dancer never dances.
    #[must_use]
    pub fn detect(self, choreography: &Choreography) -> DanceSegments {
        let samples = choreography.samples();
        let dancing = self.dancing_samples(choreography);
        let video_end = Timestamp::from_offset(choreography.video().duration());
        let sample_coverage = choreography.sampling_rate().frame_interval();

        let mut stretches: Vec<(Timestamp, Timestamp)> = Vec::new();
        let mut index = 0;
        while index < samples.len() {
            if !dancing[index] {
                index += 1;
                continue;
            }
            let first = index;
            while index < samples.len() && dancing[index] {
                index += 1;
            }
            let start = samples[first].timestamp();
            // A stretch lasts until the next sample, or one sampling interval past its last
            // sample when it reaches the end of the choreography.
            let end = samples.get(index).map_or_else(
                || {
                    let last = samples[index - 1].timestamp().offset();
                    Timestamp::from_offset(last.saturating_add(sample_coverage)).min(video_end)
                },
                PoseSample::timestamp,
            );
            match stretches.last_mut() {
                Some((_, previous_end))
                    if start.offset().saturating_sub(previous_end.offset()) <= self.max_pause =>
                {
                    *previous_end = end;
                }
                _ => stretches.push((start, end)),
            }
        }

        let segments = stretches
            .into_iter()
            .filter(|(start, end)| end.offset().saturating_sub(start.offset()) >= self.min_segment)
            .filter_map(|(start, end)| DanceSegment::new(start, end).ok())
            .collect();
        // Stretches follow the samples, which lie inside the video, and each one starts after
        // the sample that ended the one before it.
        let segments = DanceSegments::new(choreography.video(), segments);
        debug_assert!(segments.is_ok(), "{segments:?}");
        segments.unwrap_or_else(|_| DanceSegments::none(choreography.video()))
    }

    /// The motion energy around each sample of `choreography`, in sample order, or `None`
    /// where it is unknown or the reference dancer is not visible.
    #[must_use]
    pub fn motion_energies(self, choreography: &Choreography) -> Vec<Option<MotionEnergy>> {
        let samples = choreography.samples();
        let visible: Vec<Option<&Pose>> = samples
            .iter()
            .map(|sample| sample.pose().filter(|pose| self.is_visible(pose)))
            .collect();

        // The speed between each sample and the one before it, both visible.
        let speeds: Vec<Option<f32>> = (0..samples.len())
            .map(|index| {
                let previous = visible.get(index.checked_sub(1)?).copied()??;
                let current = visible[index]?;
                let elapsed = samples[index]
                    .timestamp()
                    .offset()
                    .saturating_sub(samples[index - 1].timestamp().offset());
                self.speed(previous, current, elapsed)
            })
            .collect();

        // Prefix sums of the known speeds, to average any window in constant time.
        let mut sums = Vec::with_capacity(speeds.len() + 1);
        let mut counts = Vec::with_capacity(speeds.len() + 1);
        sums.push(0.0_f64);
        counts.push(0_usize);
        for speed in &speeds {
            sums.push(sums[sums.len() - 1] + speed.map_or(0.0, f64::from));
            counts.push(counts[counts.len() - 1] + usize::from(speed.is_some()));
        }

        let half_window = self.motion_window / 2;
        samples
            .iter()
            .enumerate()
            .map(|(index, sample)| {
                visible[index]?;
                let centre = sample.timestamp().offset();
                let from = centre.saturating_sub(half_window);
                let to = centre.saturating_add(half_window);
                let low = samples.partition_point(|s| s.timestamp().offset() < from);
                let high = samples.partition_point(|s| s.timestamp().offset() <= to);
                let count = counts[high] - counts[low];
                if count == 0 {
                    return None;
                }
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "sample counts of real videos are far below 2^52"
                )]
                let mean = (sums[high] - sums[low]) / count as f64;
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "a mean of f32 speeds fits an f32"
                )]
                MotionEnergy::new(mean as f32).ok()
            })
            .collect()
    }

    /// Whether each sample of `choreography` is dancing, in sample order.
    fn dancing_samples(self, choreography: &Choreography) -> Vec<bool> {
        self.motion_energies(choreography)
            .into_iter()
            .map(|energy| energy.is_some_and(|energy| energy >= self.motion_threshold))
            .collect()
    }

    /// Whether `pose` shows enough reliable keypoints for the reference dancer to be visible.
    fn is_visible(self, pose: &Pose) -> bool {
        pose.keypoints()
            .filter(|(_, keypoint)| keypoint.is_reliable(self.threshold))
            .count()
            >= self.min_reliable_keypoints
    }

    /// The body size of `pose`: the diagonal of the box spanned by its reliable keypoints.
    fn body_size(self, pose: &Pose) -> f32 {
        let mut reliable = Landmark::ALL
            .iter()
            .filter_map(|&landmark| pose.reliable_position(landmark, self.threshold));
        let Some(first) = reliable.next() else {
            return 0.0;
        };
        let (mut left, mut right, mut top, mut bottom) =
            (first.x(), first.x(), first.y(), first.y());
        for position in reliable {
            left = left.min(position.x());
            right = right.max(position.x());
            top = top.min(position.y());
            bottom = bottom.max(position.y());
        }
        (right - left).hypot(bottom - top)
    }

    /// How fast the keypoints reliable in both poses moved from `previous` to `current`, in
    /// body sizes per second, or `None` when it cannot be measured.
    fn speed(self, previous: &Pose, current: &Pose, elapsed: Duration) -> Option<f32> {
        let body_size = self.body_size(previous) / 2.0 + self.body_size(current) / 2.0;
        let seconds = elapsed.as_secs_f32();
        let (mut travelled, mut count) = (0.0_f32, 0_u8);
        for landmark in Landmark::ALL {
            let (Some(from), Some(to)) = (
                previous.reliable_position(landmark, self.threshold),
                current.reliable_position(landmark, self.threshold),
            ) else {
                continue;
            };
            travelled += (to.x() - from.x()).hypot(to.y() - from.y());
            count += 1;
        }
        let speed = travelled / f32::from(count) / body_size / seconds;
        // Zero counts, body sizes or intervals, and absurd coordinates, give no finite speed.
        (count > 0 && body_size > 0.0 && seconds > 0.0 && speed.is_finite()).then_some(speed)
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::TAU;

    use body::Keypoint;

    use super::*;
    use crate::test_support::{pose_at, pose_with_confidence, rate, threshold, video_of_secs};
    use crate::{FrameRate, VideoInfo};

    /// The sampling rate of the test choreographies.
    const FPS: f64 = 10.0;

    /// What the reference dancer does in a stretch of a test video, one second at a time.
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Act {
        /// Swaying from side to side and waving the arms.
        Dance,
        /// Standing still in front of the camera.
        Still,
        /// Not in the frame: a title card or a cut to something else.
        Away,
    }

    /// A dancer swaying `amplitude` either side of the centre, one sway per second, with arms
    /// waving in time.
    fn dancing_pose(seconds: f64, amplitude: f32) -> Pose {
        #[expect(clippy::cast_possible_truncation, reason = "test times are small")]
        let phase = (seconds as f32) * TAU;
        let sway = amplitude * phase.sin();
        let lift = 0.15 * phase.cos();
        let standing = pose_at(0.5 + sway, 1.0);
        Pose::from_fn(|landmark| {
            let keypoint = standing.keypoint(landmark);
            let arm = matches!(
                landmark,
                Landmark::LeftWrist
                    | Landmark::RightWrist
                    | Landmark::LeftElbow
                    | Landmark::RightElbow
            );
            let y = keypoint.position().y() - if arm { lift.abs() } else { 0.0 };
            Keypoint::from_raw(keypoint.position().x(), y, keypoint.confidence().value()).unwrap()
        })
    }

    /// A choreography at 10 fps following `script`, where each act lasts the given seconds.
    fn choreography(script: &[(Act, u64)]) -> Choreography {
        let total: u64 = script.iter().map(|&(_, seconds)| seconds).sum();
        let mut samples = Vec::new();
        let mut index = 0_u64;
        for &(act, seconds) in script {
            for _ in 0..seconds * 10 {
                let timestamp = rate(FPS).timestamp_of(index);
                #[expect(clippy::cast_precision_loss, reason = "test indexes are small")]
                let time = index as f64 / FPS;
                let pose = match act {
                    Act::Dance => Some(dancing_pose(time, 0.1)),
                    Act::Still => Some(pose_at(0.5, 1.0)),
                    Act::Away => None,
                };
                samples.push(PoseSample::new(timestamp, pose));
                index += 1;
            }
        }
        // Keep at least one pose, as a choreography needs one, without disturbing the script.
        if samples.iter().all(PoseSample::is_gap) {
            samples[0] = PoseSample::found(Timestamp::ZERO, pose_at(0.5, 1.0));
        }
        Choreography::new(video_of_secs(total), rate(FPS), samples).unwrap()
    }

    fn detector() -> DanceSegmentDetector {
        DanceSegmentDetector::new(threshold())
    }

    fn secs(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    /// The segments as (start, end) seconds.
    fn spans(segments: &DanceSegments) -> Vec<(f64, f64)> {
        segments
            .as_slice()
            .iter()
            .map(|segment| (segment.start().as_secs_f64(), segment.end().as_secs_f64()))
            .collect()
    }

    /// Asserts that a detected boundary lies within half a motion window of where it should.
    #[track_caller]
    fn assert_near(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 0.5,
            "expected about {expected} s, got {actual} s"
        );
    }

    #[test]
    fn finds_the_dance_after_a_still_intro() {
        let segments = detector().detect(&choreography(&[(Act::Still, 10), (Act::Dance, 30)]));
        let spans = spans(&segments);
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert_near(spans[0].0, 10.0);
        assert!((spans[0].1 - 40.0).abs() < 1e-9);
    }

    #[test]
    fn finds_the_dance_between_a_title_card_and_an_outro() {
        let segments = detector().detect(&choreography(&[
            (Act::Away, 5),
            (Act::Still, 3),
            (Act::Dance, 30),
            (Act::Still, 4),
            (Act::Away, 5),
        ]));
        let spans = spans(&segments);
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert_near(spans[0].0, 8.0);
        assert_near(spans[0].1, 38.0);
    }

    #[test]
    fn finds_nothing_when_nobody_dances() {
        let still = detector().detect(&choreography(&[(Act::Still, 60)]));
        assert!(still.is_empty());
        assert_eq!(still.video_duration(), Duration::from_secs(60));
        assert!(
            detector()
                .detect(&choreography(&[(Act::Away, 60)]))
                .is_empty()
        );
        assert!(
            detector()
                .detect(&choreography(&[(Act::Away, 20), (Act::Still, 20)]))
                .is_empty()
        );
    }

    #[test]
    fn finds_a_dance_from_the_first_frame() {
        let segments = detector().detect(&choreography(&[(Act::Dance, 20), (Act::Still, 10)]));
        let spans = spans(&segments);
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert!(spans[0].0.abs() < 1e-9, "{spans:?}");
        assert_near(spans[0].1, 20.0);
    }

    #[test]
    fn finds_a_dance_until_the_end_of_the_video() {
        let segments = detector().detect(&choreography(&[(Act::Dance, 20)]));
        assert_eq!(spans(&segments), vec![(0.0, 20.0)]);
        assert_eq!(segments.total_duration(), Duration::from_secs(20));
    }

    #[test]
    fn ends_a_dance_at_the_end_of_the_video_when_the_last_sample_is_on_it() {
        let samples: Vec<_> = (0..=100_u32)
            .map(|index| {
                PoseSample::found(
                    rate(FPS).timestamp_of(index.into()),
                    dancing_pose(f64::from(index) / FPS, 0.1),
                )
            })
            .collect();
        let choreography = Choreography::new(video_of_secs(10), rate(FPS), samples).unwrap();
        assert_eq!(spans(&detector().detect(&choreography)), vec![(0.0, 10.0)]);
    }

    #[test]
    fn fills_in_short_pauses_and_lost_frames() {
        let segments = detector().detect(&choreography(&[
            (Act::Dance, 15),
            (Act::Away, 1),
            (Act::Dance, 15),
            (Act::Still, 2),
            (Act::Dance, 15),
        ]));
        assert_eq!(spans(&segments), vec![(0.0, 48.0)]);
    }

    #[test]
    fn keeps_a_frozen_pose_that_belongs_to_the_choreography() {
        let segments = detector().detect(&choreography(&[
            (Act::Dance, 10),
            (Act::Still, 3),
            (Act::Dance, 10),
        ]));
        assert_eq!(spans(&segments), vec![(0.0, 23.0)]);
    }

    #[test]
    fn splits_the_dance_at_a_long_pause() {
        let segments = detector().detect(&choreography(&[
            (Act::Dance, 20),
            (Act::Still, 10),
            (Act::Dance, 20),
        ]));
        let spans = spans(&segments);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert_near(spans[0].1, 20.0);
        assert_near(spans[1].0, 30.0);
        assert!((spans[1].1 - 50.0).abs() < 1e-9);
    }

    #[test]
    fn ignores_a_short_burst_of_motion_in_the_intro() {
        let segments = detector().detect(&choreography(&[
            (Act::Still, 10),
            (Act::Dance, 1),
            (Act::Still, 10),
            (Act::Dance, 20),
        ]));
        let spans = spans(&segments);
        assert_eq!(spans.len(), 1, "{spans:?}");
        assert_near(spans[0].0, 21.0);
    }

    #[test]
    fn ignores_a_dancer_with_too_few_reliable_keypoints() {
        let faint: Vec<_> = (0..200_u32)
            .map(|index| {
                let pose = dancing_pose(f64::from(index) / FPS, 0.1);
                let faded = Pose::from_fn(|landmark| {
                    let keypoint = pose.keypoint(landmark);
                    let confidence = if landmark.index() < 9 { 0.9 } else { 0.2 };
                    Keypoint::new(keypoint.position(), Confidence::new(confidence).unwrap())
                });
                PoseSample::found(rate(FPS).timestamp_of(index.into()), faded)
            })
            .collect();
        let choreography = Choreography::new(video_of_secs(20), rate(FPS), faint).unwrap();
        assert!(detector().detect(&choreography).is_empty());
        let lenient = detector().with_min_reliable_keypoints(9).unwrap();
        assert_eq!(spans(&lenient.detect(&choreography)), vec![(0.0, 20.0)]);
    }

    #[test]
    fn does_not_depend_on_the_distance_from_the_camera() {
        let at_size = |height: f32| {
            let samples: Vec<_> = (0..200_u32)
                .map(|index| {
                    let pose = dancing_pose(f64::from(index) / FPS, 0.1);
                    let scaled = Pose::from_fn(|landmark| {
                        let keypoint = pose.keypoint(landmark);
                        let position = keypoint.position();
                        Keypoint::from_raw(
                            position.x() * height,
                            position.y() * height,
                            keypoint.confidence().value(),
                        )
                        .unwrap()
                    });
                    PoseSample::found(rate(FPS).timestamp_of(index.into()), scaled)
                })
                .collect();
            let choreography = Choreography::new(video_of_secs(20), rate(FPS), samples).unwrap();
            detector().motion_energies(&choreography)
        };
        let (near, far) = (at_size(1.0), at_size(0.2));
        for (near, far) in near.iter().zip(&far) {
            let (near, far) = (near.unwrap(), far.unwrap());
            assert!(
                (near.body_sizes_per_second() - far.body_sizes_per_second()).abs() < 1e-3,
                "{near:?} vs {far:?}"
            );
        }
    }

    #[test]
    fn measures_no_motion_for_a_still_dancer_and_some_for_a_dancing_one() {
        let energies =
            detector().motion_energies(&choreography(&[(Act::Still, 5), (Act::Dance, 5)]));
        assert_eq!(energies.len(), 100);
        assert_eq!(energies[20], Some(MotionEnergy::ZERO));
        let dancing = energies[80].unwrap().body_sizes_per_second();
        assert!(
            dancing > DanceSegmentDetector::DEFAULT_MOTION_THRESHOLD,
            "dancing at only {dancing}"
        );
    }

    #[test]
    fn knows_no_motion_where_the_dancer_is_not_visible() {
        let energies =
            detector().motion_energies(&choreography(&[(Act::Away, 3), (Act::Dance, 3)]));
        assert!(energies[..30].iter().all(Option::is_none));
        assert!(energies[30..].iter().all(Option::is_some));
    }

    #[test]
    fn knows_no_motion_for_a_lone_visible_sample() {
        let choreography = Choreography::new(
            video_of_secs(10),
            rate(FPS),
            vec![
                PoseSample::gap(Timestamp::ZERO),
                PoseSample::found(Timestamp::from_millis(5000), pose_at(0.5, 1.0)),
                PoseSample::gap(Timestamp::from_millis(9000)),
            ],
        )
        .unwrap();
        assert_eq!(
            detector().motion_energies(&choreography),
            vec![None, None, None]
        );
        assert!(detector().detect(&choreography).is_empty());
    }

    #[test]
    fn a_single_pose_choreography_has_no_dance() {
        let choreography = Choreography::new(
            video_of_secs(0),
            rate(FPS),
            vec![PoseSample::found(Timestamp::ZERO, pose_at(0.5, 1.0))],
        )
        .unwrap();
        assert!(detector().detect(&choreography).is_empty());
    }

    #[test]
    fn measures_no_motion_for_a_dancer_whose_keypoints_span_no_area() {
        let point = Pose::from_fn(|_| Keypoint::from_raw(0.5, 0.5, 0.9).unwrap());
        let choreography = Choreography::new(
            video_of_secs(1),
            rate(FPS),
            vec![
                PoseSample::found(Timestamp::ZERO, point.clone()),
                PoseSample::found(Timestamp::from_millis(100), point),
            ],
        )
        .unwrap();
        assert_eq!(detector().motion_energies(&choreography), vec![None, None]);
    }

    #[test]
    fn ignores_keypoints_reliable_in_only_one_of_two_samples() {
        let still = pose_at(0.5, 1.0);
        let jumped = Pose::from_fn(|landmark| {
            let keypoint = still.keypoint(landmark);
            if landmark == Landmark::Nose {
                Keypoint::from_raw(5.0, 5.0, 0.1).unwrap()
            } else {
                keypoint
            }
        });
        let choreography = Choreography::new(
            video_of_secs(1),
            rate(FPS),
            vec![
                PoseSample::found(Timestamp::ZERO, still),
                PoseSample::found(Timestamp::from_millis(100), jumped),
            ],
        )
        .unwrap();
        assert_eq!(
            detector().motion_energies(&choreography),
            vec![Some(MotionEnergy::ZERO); 2]
        );
    }

    #[test]
    fn measures_motion_in_body_sizes_per_second() {
        // Wrist to wrist and eyes to ankles: the body size is the diagonal of that box.
        let body_size = 0.32_f32.hypot(0.97);
        let choreography = Choreography::new(
            video_of_secs(1),
            rate(FPS),
            vec![
                PoseSample::found(Timestamp::ZERO, pose_at(0.5, 1.0)),
                PoseSample::found(Timestamp::from_millis(500), pose_at(0.6, 1.0)),
            ],
        )
        .unwrap();
        let energies = detector().motion_energies(&choreography);
        let expected = 0.1 / body_size / 0.5;
        for energy in energies {
            let measured = energy.unwrap().body_sizes_per_second();
            assert!(
                (measured - expected).abs() < 1e-4,
                "{measured} vs {expected}"
            );
        }
    }

    #[test]
    fn a_wider_motion_window_smooths_over_a_longer_freeze() {
        let script = [(Act::Dance, 10), (Act::Still, 2), (Act::Dance, 10)];
        let strict = detector().with_max_pause(Duration::ZERO);
        assert_eq!(strict.detect(&choreography(&script)).len(), 2);
        let wide = strict.with_motion_window(secs(4.0)).unwrap();
        assert_eq!(
            spans(&wide.detect(&choreography(&script))),
            vec![(0.0, 22.0)]
        );
    }

    #[test]
    fn honours_the_minimum_segment_length_exactly() {
        let script = [(Act::Still, 10), (Act::Dance, 5), (Act::Away, 10)];
        let segments = detector().detect(&choreography(&script));
        let length = segments.as_slice()[0].duration();
        assert_eq!(
            detector()
                .with_min_segment(length)
                .detect(&choreography(&script))
                .len(),
            1
        );
        assert!(
            detector()
                .with_min_segment(length + Duration::from_nanos(1))
                .detect(&choreography(&script))
                .is_empty()
        );
    }

    #[test]
    fn a_zero_motion_threshold_counts_any_visible_dancer_as_dancing() {
        let zero = detector().with_motion_threshold(MotionEnergy::ZERO);
        assert_eq!(
            spans(&zero.detect(&choreography(&[(Act::Away, 5), (Act::Still, 10)]))),
            vec![(5.0, 15.0)]
        );
    }

    #[test]
    fn a_huge_motion_threshold_finds_no_dance() {
        let huge = detector().with_motion_threshold(MotionEnergy::new(1000.0).unwrap());
        assert!(huge.detect(&choreography(&[(Act::Dance, 30)])).is_empty());
    }

    #[test]
    fn works_at_any_sampling_rate() {
        let at = |fps: f64, count: u32| {
            let sampling = FrameRate::new(fps).unwrap();
            let samples: Vec<_> = (0..count)
                .map(|index| {
                    let time = f64::from(index) / fps;
                    let pose = if time < 5.0 {
                        pose_at(0.5, 1.0)
                    } else {
                        dancing_pose(time, 0.1)
                    };
                    PoseSample::found(sampling.timestamp_of(index.into()), pose)
                })
                .collect();
            let choreography = Choreography::new(
                VideoInfo::new(Duration::from_secs(20), rate(25.0)),
                sampling,
                samples,
            )
            .unwrap();
            spans(&detector().detect(&choreography))
        };
        for (fps, count) in [(5.0, 100), (10.0, 200), (30.0, 600)] {
            let spans = at(fps, count);
            assert_eq!(spans.len(), 1, "{fps} fps: {spans:?}");
            assert_near(spans[0].0, 5.0);
            assert!((spans[0].1 - 20.0).abs() < 1e-6, "{fps} fps: {spans:?}");
        }
    }

    #[test]
    fn has_sensible_defaults() {
        let detector = detector();
        assert_eq!(detector.threshold(), threshold());
        assert_eq!(detector.min_reliable_keypoints(), 10);
        assert_eq!(detector.motion_window(), Duration::from_secs(1));
        assert_eq!(detector.motion_threshold(), MotionEnergy::new(0.2).unwrap());
        assert_eq!(detector.max_pause(), Duration::from_secs(3));
        assert_eq!(detector.min_segment(), Duration::from_secs(3));
    }

    #[test]
    fn changes_each_setting() {
        let detector = detector()
            .with_min_reliable_keypoints(17)
            .unwrap()
            .with_motion_window(secs(2.0))
            .unwrap()
            .with_motion_threshold(MotionEnergy::new(0.5).unwrap())
            .with_max_pause(secs(1.0))
            .with_min_segment(secs(10.0));
        assert_eq!(detector.min_reliable_keypoints(), 17);
        assert_eq!(detector.motion_window(), secs(2.0));
        assert_eq!(detector.motion_threshold(), MotionEnergy::new(0.5).unwrap());
        assert_eq!(detector.max_pause(), secs(1.0));
        assert_eq!(detector.min_segment(), secs(10.0));
        assert!(
            DanceSegmentDetector::new(threshold())
                .with_min_reliable_keypoints(1)
                .is_ok()
        );
    }

    #[test]
    fn rejects_invalid_settings() {
        assert_eq!(
            detector().with_min_reliable_keypoints(0),
            Err(DanceDetectionError::InvalidMinReliableKeypoints(0))
        );
        assert_eq!(
            detector().with_min_reliable_keypoints(18),
            Err(DanceDetectionError::InvalidMinReliableKeypoints(18))
        );
        assert_eq!(
            detector().with_motion_window(Duration::ZERO),
            Err(DanceDetectionError::ZeroMotionWindow)
        );
    }

    #[test]
    fn builds_a_motion_energy() {
        let energy = MotionEnergy::new(0.3).unwrap();
        assert!((energy.body_sizes_per_second() - 0.3).abs() < f32::EPSILON);
        assert_eq!(MotionEnergy::new(0.0), Ok(MotionEnergy::ZERO));
        assert_eq!(MotionEnergy::new(-0.0), Ok(MotionEnergy::ZERO));
        assert!(
            MotionEnergy::new(-0.0)
                .unwrap()
                .body_sizes_per_second()
                .is_sign_positive()
        );
        assert!(MotionEnergy::new(f32::MAX).is_ok());
        assert!(MotionEnergy::ZERO < energy);
    }

    #[test]
    fn rejects_an_invalid_motion_energy() {
        for value in [-0.01, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                matches!(
                    MotionEnergy::new(value),
                    Err(DanceDetectionError::InvalidMotionEnergy(_))
                ),
                "{value} should be rejected"
            );
        }
    }

    #[test]
    fn treats_low_confidence_poses_as_not_visible() {
        let samples: Vec<_> = (0..100)
            .map(|index| {
                PoseSample::found(
                    rate(FPS).timestamp_of(index),
                    pose_with_confidence(0.5, 1.0, 0.49),
                )
            })
            .collect();
        let choreography = Choreography::new(video_of_secs(10), rate(FPS), samples).unwrap();
        assert!(
            detector()
                .motion_energies(&choreography)
                .iter()
                .all(Option::is_none)
        );
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            DanceDetectionError::InvalidMotionEnergy(-1.0).to_string(),
            "a motion energy must be finite and not negative, got -1"
        );
        assert_eq!(
            DanceDetectionError::InvalidMinReliableKeypoints(18).to_string(),
            "the minimum reliable keypoints must lie between 1 and 17, got 18"
        );
        assert_eq!(
            DanceDetectionError::ZeroMotionWindow.to_string(),
            "the motion window must not be zero"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &DanceDetectionError::ZeroMotionWindow;
        assert!(error.source().is_none());
    }
}
