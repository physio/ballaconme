//! How late a player's pose may come and still match the reference.

use core::fmt;
use core::time::Duration;

use choreography::Timestamp;

/// The time window during which a player's pose may still match the reference, because
/// imitating always comes slightly late.
///
/// A reference pose at timestamp `r` may be matched by a player pose at any timestamp from `r`
/// to `r` + the lag tolerance, both included. It lasts at most [`LagTolerance::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LagTolerance(Duration);

impl LagTolerance {
    /// No tolerance: only a player pose taken at the same timestamp matches.
    pub const NONE: Self = Self(Duration::ZERO);
    /// The longest lag tolerance.
    pub const MAX: Self = Self(Duration::from_secs(2));
    /// The default lag tolerance, a first estimate to be tuned with real players.
    pub const DEFAULT: Self = Self(Duration::from_millis(500));

    /// A lag tolerance of `duration`.
    ///
    /// # Errors
    ///
    /// Returns [`LagToleranceError`] when `duration` is longer than [`LagTolerance::MAX`].
    pub fn new(duration: Duration) -> Result<Self, LagToleranceError> {
        if duration <= Self::MAX.0 {
            Ok(Self(duration))
        } else {
            Err(LagToleranceError(duration))
        }
    }

    /// The tolerance as a duration.
    #[must_use]
    pub const fn duration(self) -> Duration {
        self.0
    }

    /// The last timestamp at which a player pose may still match a reference pose at
    /// `reference`.
    #[must_use]
    pub fn window_end(self, reference: Timestamp) -> Timestamp {
        Timestamp::from_offset(reference.offset().saturating_add(self.0))
    }

    /// Whether a player pose at `player` may match a reference pose at `reference`: not before
    /// it, and at most the lag tolerance after it.
    #[must_use]
    pub fn admits(self, reference: Timestamp, player: Timestamp) -> bool {
        reference <= player && player <= self.window_end(reference)
    }
}

impl Default for LagTolerance {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A lag tolerance was longer than [`LagTolerance::MAX`]. Holds the rejected duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LagToleranceError(pub Duration);

impl fmt::Display for LagToleranceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a lag tolerance must be at most {:?}, got {:?}",
            LagTolerance::MAX.0,
            self.0
        )
    }
}

impl std::error::Error for LagToleranceError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    #[test]
    fn accepts_a_typical_lag_tolerance() {
        let lag = LagTolerance::new(Duration::from_millis(400)).unwrap();
        assert_eq!(lag.duration(), Duration::from_millis(400));
    }

    #[test]
    fn accepts_no_tolerance_and_the_maximum() {
        assert_eq!(LagTolerance::new(Duration::ZERO), Ok(LagTolerance::NONE));
        assert_eq!(
            LagTolerance::new(Duration::from_secs(2)),
            Ok(LagTolerance::MAX)
        );
    }

    #[test]
    fn rejects_a_lag_tolerance_over_the_maximum() {
        for duration in [Duration::from_millis(2_001), Duration::MAX] {
            assert_eq!(
                LagTolerance::new(duration),
                Err(LagToleranceError(duration))
            );
        }
    }

    #[test]
    fn defaults_to_half_a_second() {
        assert_eq!(
            LagTolerance::default().duration(),
            Duration::from_millis(500)
        );
    }

    #[test]
    fn admits_a_player_pose_on_time_and_at_both_window_bounds() {
        let lag = LagTolerance::DEFAULT;
        assert!(lag.admits(at(1_000), at(1_000)));
        assert!(lag.admits(at(1_000), at(1_250)));
        assert!(lag.admits(at(1_000), at(1_500)));
    }

    #[test]
    fn rejects_a_player_pose_just_outside_the_window() {
        let lag = LagTolerance::DEFAULT;
        assert!(!lag.admits(at(1_000), at(999)));
        assert!(!lag.admits(at(1_000), at(1_501)));
    }

    #[test]
    fn admits_only_the_same_timestamp_without_tolerance() {
        assert!(LagTolerance::NONE.admits(at(1_000), at(1_000)));
        assert!(!LagTolerance::NONE.admits(at(1_000), at(1_001)));
    }

    #[test]
    fn ends_the_window_the_lag_tolerance_after_the_reference() {
        assert_eq!(LagTolerance::DEFAULT.window_end(at(1_000)), at(1_500));
        assert_eq!(
            LagTolerance::NONE.window_end(Timestamp::ZERO),
            Timestamp::ZERO
        );
    }

    #[test]
    fn saturates_the_window_end_at_the_end_of_time() {
        let last = Timestamp::from_offset(Duration::MAX);
        assert_eq!(LagTolerance::MAX.window_end(last), last);
        assert!(LagTolerance::MAX.admits(last, last));
    }

    #[test]
    fn reports_the_rejected_lag_tolerance() {
        assert_eq!(
            LagToleranceError(Duration::from_secs(3)).to_string(),
            "a lag tolerance must be at most 2s, got 3s"
        );
    }
}
