//! The settings of a round: its countdown and how it judges.

use core::fmt;
use core::time::Duration;

use choreography::MoveLength;
use scoring::{MoveJudge, PoseComparison, ReferenceMirroring};

/// How long the countdown before playback lasts.
///
/// It lies between zero (no countdown) and [`CountdownDuration::MAX`], both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountdownDuration(Duration);

impl CountdownDuration {
    /// No countdown: playback starts at once.
    pub const NONE: Self = Self(Duration::ZERO);
    /// The longest countdown.
    pub const MAX: Self = Self(Duration::from_secs(10));
    /// The default countdown: three seconds.
    pub const DEFAULT: Self = Self(Duration::from_secs(3));

    /// A countdown of `duration`.
    ///
    /// # Errors
    ///
    /// Returns [`CountdownDurationError`] when `duration` is longer than
    /// [`CountdownDuration::MAX`].
    pub fn new(duration: Duration) -> Result<Self, CountdownDurationError> {
        if duration <= Self::MAX.0 {
            Ok(Self(duration))
        } else {
            Err(CountdownDurationError(duration))
        }
    }

    /// The countdown as a duration.
    #[must_use]
    pub const fn duration(self) -> Duration {
        self.0
    }

    /// The whole seconds left once `elapsed` has passed since the countdown began, rounded up:
    /// 3, 2 and 1 for a three-second countdown, then 0 when it is over.
    #[must_use]
    pub fn seconds_left(self, elapsed: Duration) -> u32 {
        let remaining = self.0.saturating_sub(elapsed);
        let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
        // At most the seconds of `MAX`, so it always fits.
        u32::try_from(seconds).unwrap_or(u32::MAX)
    }
}

impl Default for CountdownDuration {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A countdown duration was longer than [`CountdownDuration::MAX`]. Holds the rejected
/// duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CountdownDurationError(pub Duration);

impl fmt::Display for CountdownDurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a countdown must last at most {:?}, got {:?}",
            CountdownDuration::MAX.0,
            self.0
        )
    }
}

impl std::error::Error for CountdownDurationError {}

/// How a round runs and judges: the countdown duration, the move length, the move judge (lag
/// tolerance and judgement thresholds), how poses are compared, and the reference mirroring.
#[derive(Debug, Clone, PartialEq)]
pub struct RoundSettings {
    countdown: CountdownDuration,
    move_length: MoveLength,
    judge: MoveJudge,
    comparison: PoseComparison,
    mirroring: ReferenceMirroring,
}

impl RoundSettings {
    /// Settings that compare poses with `comparison`, with the default countdown, move length,
    /// move judge and reference mirroring. A round of a cast takes the cast's reference
    /// mirroring instead.
    #[must_use]
    pub fn new(comparison: PoseComparison) -> Self {
        Self {
            countdown: CountdownDuration::default(),
            move_length: MoveLength::default(),
            judge: MoveJudge::default(),
            comparison,
            mirroring: ReferenceMirroring::default(),
        }
    }

    /// The same settings with another countdown duration.
    #[must_use]
    pub fn with_countdown(self, countdown: CountdownDuration) -> Self {
        Self { countdown, ..self }
    }

    /// The same settings with another move length.
    #[must_use]
    pub fn with_move_length(self, move_length: MoveLength) -> Self {
        Self {
            move_length,
            ..self
        }
    }

    /// The same settings with another move judge.
    #[must_use]
    pub fn with_judge(self, judge: MoveJudge) -> Self {
        Self { judge, ..self }
    }

    /// The same settings with another reference mirroring.
    #[must_use]
    pub fn with_mirroring(self, mirroring: ReferenceMirroring) -> Self {
        Self { mirroring, ..self }
    }

    /// How long the countdown before playback lasts.
    #[must_use]
    pub const fn countdown(&self) -> CountdownDuration {
        self.countdown
    }

    /// How long the moves of the dance segments are.
    #[must_use]
    pub const fn move_length(&self) -> MoveLength {
        self.move_length
    }

    /// How moves are judged: the lag tolerance and the judgement thresholds.
    #[must_use]
    pub const fn judge(&self) -> MoveJudge {
        self.judge
    }

    /// How a player's pose is compared with a reference pose.
    #[must_use]
    pub const fn comparison(&self) -> &PoseComparison {
        &self.comparison
    }

    /// Whether players copy the reference as it is or like a mirror.
    #[must_use]
    pub const fn mirroring(&self) -> ReferenceMirroring {
        self.mirroring
    }
}

#[cfg(test)]
mod tests {
    use body::Confidence;
    use scoring::{JudgementThresholds, LagTolerance};

    use super::*;

    fn secs(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn comparison() -> PoseComparison {
        PoseComparison::new(Confidence::new(0.5).unwrap())
    }

    #[test]
    fn accepts_a_typical_countdown() {
        let countdown = CountdownDuration::new(secs(5)).unwrap();
        assert_eq!(countdown.duration(), secs(5));
    }

    #[test]
    fn accepts_no_countdown_and_the_longest() {
        assert_eq!(
            CountdownDuration::new(Duration::ZERO),
            Ok(CountdownDuration::NONE)
        );
        assert_eq!(CountdownDuration::new(secs(10)), Ok(CountdownDuration::MAX));
    }

    #[test]
    fn rejects_a_countdown_over_the_maximum() {
        for duration in [Duration::from_millis(10_001), Duration::MAX] {
            assert_eq!(
                CountdownDuration::new(duration),
                Err(CountdownDurationError(duration))
            );
        }
    }

    #[test]
    fn defaults_to_a_three_second_countdown() {
        assert_eq!(CountdownDuration::default().duration(), secs(3));
    }

    #[test]
    fn counts_the_whole_seconds_left_rounding_up() {
        let countdown = CountdownDuration::DEFAULT;
        assert_eq!(countdown.seconds_left(Duration::ZERO), 3);
        assert_eq!(countdown.seconds_left(Duration::from_millis(1)), 3);
        assert_eq!(countdown.seconds_left(secs(1)), 2);
        assert_eq!(countdown.seconds_left(Duration::from_millis(2_999)), 1);
    }

    #[test]
    fn has_no_second_left_once_over() {
        assert_eq!(CountdownDuration::DEFAULT.seconds_left(secs(3)), 0);
        assert_eq!(CountdownDuration::DEFAULT.seconds_left(Duration::MAX), 0);
        assert_eq!(CountdownDuration::NONE.seconds_left(Duration::ZERO), 0);
    }

    #[test]
    fn reports_the_rejected_countdown() {
        assert_eq!(
            CountdownDurationError(secs(11)).to_string(),
            "a countdown must last at most 10s, got 11s"
        );
    }

    #[test]
    fn starts_from_default_settings_around_the_comparison() {
        let settings = RoundSettings::new(comparison());
        assert_eq!(settings.countdown(), CountdownDuration::DEFAULT);
        assert_eq!(settings.move_length(), MoveLength::DEFAULT);
        assert_eq!(settings.judge(), MoveJudge::default());
        assert_eq!(settings.comparison(), &comparison());
        assert_eq!(settings.mirroring(), ReferenceMirroring::Mirrored);
    }

    #[test]
    fn replaces_one_setting_at_a_time() {
        let judge = MoveJudge::new(LagTolerance::NONE, JudgementThresholds::default());
        let move_length = MoveLength::new(Duration::from_millis(500)).unwrap();
        let settings = RoundSettings::new(comparison())
            .with_countdown(CountdownDuration::NONE)
            .with_move_length(move_length)
            .with_judge(judge)
            .with_mirroring(ReferenceMirroring::AsIs);
        assert_eq!(settings.countdown(), CountdownDuration::NONE);
        assert_eq!(settings.move_length(), move_length);
        assert_eq!(settings.judge(), judge);
        assert_eq!(settings.comparison(), &comparison());
        assert_eq!(settings.mirroring(), ReferenceMirroring::AsIs);
    }
}
