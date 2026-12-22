//! Positions on the video timeline and frame rates.

use core::fmt;
use core::time::Duration;

/// A position on the timeline of a reference video, measured from its start.
///
/// It is never negative. It says where something happens in the video, not when it happened
/// on the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Timestamp(Duration);

impl Timestamp {
    /// The start of the video.
    pub const ZERO: Self = Self(Duration::ZERO);

    /// The position at `offset` from the start of the video.
    #[must_use]
    pub const fn from_offset(offset: Duration) -> Self {
        Self(offset)
    }

    /// The position at `millis` milliseconds from the start of the video.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self(Duration::from_millis(millis))
    }

    /// The position at `seconds` from the start of the video.
    ///
    /// # Errors
    ///
    /// Returns [`TimelineError::InvalidTimestamp`] when `seconds` is NaN, infinite, negative
    /// or too large to represent.
    pub fn from_secs_f64(seconds: f64) -> Result<Self, TimelineError> {
        Duration::try_from_secs_f64(seconds)
            .map(Self)
            .map_err(|_| TimelineError::InvalidTimestamp(seconds))
    }

    /// The distance from the start of the video.
    #[must_use]
    pub const fn offset(self) -> Duration {
        self.0
    }

    /// The distance from the start of the video, in seconds.
    #[must_use]
    pub const fn as_secs_f64(self) -> f64 {
        self.0.as_secs_f64()
    }
}

/// How many frames per second a video has, or how often frames are sampled from it.
///
/// It is always finite and positive.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct FrameRate(f64);

impl FrameRate {
    /// A frame rate of `frames_per_second`.
    ///
    /// # Errors
    ///
    /// Returns [`TimelineError::InvalidFrameRate`] when the value is NaN, infinite, zero or
    /// negative.
    pub fn new(frames_per_second: f64) -> Result<Self, TimelineError> {
        if frames_per_second.is_finite() && frames_per_second > 0.0 {
            Ok(Self(frames_per_second))
        } else {
            Err(TimelineError::InvalidFrameRate(frames_per_second))
        }
    }

    /// A frame rate given as a fraction, as video containers report it (for example
    /// 30000/1001 for 29.97 fps).
    ///
    /// # Errors
    ///
    /// Returns [`TimelineError::InvalidFrameRate`] when either part is zero.
    pub fn from_ratio(numerator: u32, denominator: u32) -> Result<Self, TimelineError> {
        if denominator == 0 {
            return Err(TimelineError::InvalidFrameRate(f64::NAN));
        }
        Self::new(f64::from(numerator) / f64::from(denominator))
    }

    /// The number of frames per second.
    #[must_use]
    pub const fn frames_per_second(self) -> f64 {
        self.0
    }

    /// The time between two consecutive frames. Absurdly low frame rates saturate at the
    /// largest representable duration.
    #[must_use]
    pub fn frame_interval(self) -> Duration {
        saturating_secs(1.0 / self.0)
    }

    /// The position of the frame with the given index, counting from 0 at the start of the
    /// video. Computed from the index rather than by adding intervals, so it does not drift.
    ///
    /// Indexes far beyond any real video saturate at the largest representable timestamp.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "frame indexes of real videos are far below 2^52"
    )]
    pub fn timestamp_of(self, frame_index: u64) -> Timestamp {
        Timestamp::from_offset(saturating_secs(frame_index as f64 / self.0))
    }
}

/// A non-negative number of seconds as a duration, saturating at [`Duration::MAX`].
fn saturating_secs(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

/// Why a timeline value could not be constructed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TimelineError {
    /// A timestamp was NaN, infinite, negative or too large. Holds the rejected seconds.
    InvalidTimestamp(f64),
    /// A frame rate was NaN, infinite, zero or negative. Holds the rejected value.
    InvalidFrameRate(f64),
}

impl fmt::Display for TimelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTimestamp(seconds) => write!(
                f,
                "a timestamp must be a finite, non-negative number of seconds, got {seconds}"
            ),
            Self::InvalidFrameRate(value) => {
                write!(f, "a frame rate must be finite and positive, got {value}")
            }
        }
    }
}

impl std::error::Error for TimelineError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_timestamp_from_seconds() {
        let timestamp = Timestamp::from_secs_f64(1.5).unwrap();
        assert_eq!(timestamp, Timestamp::from_millis(1500));
        assert_eq!(timestamp.offset(), Duration::from_millis(1500));
        assert!((timestamp.as_secs_f64() - 1.5).abs() < f64::EPSILON);
    }

    #[test]
    fn starts_the_timeline_at_zero() {
        assert_eq!(Timestamp::from_secs_f64(0.0).unwrap(), Timestamp::ZERO);
        assert_eq!(Timestamp::default(), Timestamp::ZERO);
        assert_eq!(
            Timestamp::from_offset(Duration::ZERO),
            Timestamp::from_millis(0)
        );
    }

    #[test]
    fn orders_timestamps_along_the_timeline() {
        assert!(Timestamp::from_millis(100) < Timestamp::from_millis(101));
        assert!(Timestamp::ZERO < Timestamp::from_offset(Duration::from_nanos(1)));
    }

    #[test]
    fn rejects_invalid_seconds() {
        for seconds in [
            -0.001,
            -1.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MAX,
        ] {
            assert!(
                matches!(
                    Timestamp::from_secs_f64(seconds),
                    Err(TimelineError::InvalidTimestamp(_))
                ),
                "{seconds} should be rejected"
            );
        }
    }

    #[test]
    fn builds_a_typical_frame_rate() {
        let rate = FrameRate::new(25.0).unwrap();
        assert!((rate.frames_per_second() - 25.0).abs() < f64::EPSILON);
        assert_eq!(rate.frame_interval(), Duration::from_millis(40));
    }

    #[test]
    fn builds_a_frame_rate_from_a_container_ratio() {
        let rate = FrameRate::from_ratio(30_000, 1001).unwrap();
        assert!((rate.frames_per_second() - 29.970_029_970_029_97).abs() < 1e-9);
    }

    #[test]
    fn rejects_a_ratio_with_a_zero_part() {
        assert!(FrameRate::from_ratio(0, 1).is_err());
        assert!(FrameRate::from_ratio(30, 0).is_err());
        assert!(FrameRate::from_ratio(0, 0).is_err());
    }

    #[test]
    fn rejects_invalid_frame_rates() {
        for value in [0.0, -0.0, -25.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                matches!(
                    FrameRate::new(value),
                    Err(TimelineError::InvalidFrameRate(_))
                ),
                "{value} should be rejected"
            );
        }
    }

    #[test]
    fn accepts_very_low_and_very_high_frame_rates() {
        assert!(FrameRate::new(f64::MIN_POSITIVE).is_ok());
        assert!(FrameRate::new(f64::MAX).is_ok());
    }

    #[test]
    fn places_frames_on_the_timeline_by_index() {
        let rate = FrameRate::new(20.0).unwrap();
        assert_eq!(rate.timestamp_of(0), Timestamp::ZERO);
        assert_eq!(rate.timestamp_of(1), Timestamp::from_millis(50));
        assert_eq!(rate.timestamp_of(200), Timestamp::from_millis(10_000));
    }

    #[test]
    fn does_not_drift_over_a_long_video() {
        let rate = FrameRate::from_ratio(30_000, 1001).unwrap();
        // At 29.97 fps, frame 30 000 sits exactly at 1001 s.
        let timestamp = rate.timestamp_of(30_000);
        assert!((timestamp.as_secs_f64() - 1001.0).abs() < 1e-6);
    }

    #[test]
    fn saturates_for_absurd_frame_indexes() {
        let rate = FrameRate::new(f64::MIN_POSITIVE).unwrap();
        assert_eq!(rate.timestamp_of(u64::MAX).offset(), Duration::MAX);
    }

    #[test]
    fn saturates_the_interval_of_an_absurdly_low_frame_rate() {
        let rate = FrameRate::new(f64::MIN_POSITIVE).unwrap();
        assert_eq!(rate.frame_interval(), Duration::MAX);
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            TimelineError::InvalidTimestamp(-1.0).to_string(),
            "a timestamp must be a finite, non-negative number of seconds, got -1"
        );
        assert_eq!(
            TimelineError::InvalidFrameRate(0.0).to_string(),
            "a frame rate must be finite and positive, got 0"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &TimelineError::InvalidFrameRate(0.0);
        assert!(error.source().is_none());
    }
}
