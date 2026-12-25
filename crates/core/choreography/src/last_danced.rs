//! When a reference video was last danced, by the wall clock.

use core::fmt;

/// Why a number of seconds is not a valid [`LastDanced`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastDancedError {
    /// The time lies after [`LastDanced::LATEST`], the end of the year 9999.
    TooLate(u64),
}

impl fmt::Display for LastDancedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLate(secs) => write!(
                f,
                "{secs} s after 1970 lies after the end of the year 9999: no date a round started"
            ),
        }
    }
}

impl std::error::Error for LastDancedError {}

/// When a reference video was **last danced**: when the last round of it started, by the wall
/// clock, in whole seconds since 1970-01-01 00:00 UTC.
///
/// The domain never reads the clock: the app reads it and passes it in. It is kept with the
/// cast, so that the choreography library lists the videos the class dances most first. It is
/// a date per video only: it says nothing about who danced. Invariant, established on
/// construction: it lies between the epoch and [`LATEST`](Self::LATEST), so that every date can
/// be shown, in milliseconds too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LastDanced(u64);

impl LastDanced {
    /// The latest date: 9999-12-31 23:59:59 UTC.
    pub const LATEST: Self = Self(253_402_300_799);

    /// The time `secs` whole seconds after 1970-01-01 00:00 UTC.
    ///
    /// # Errors
    ///
    /// Returns [`LastDancedError::TooLate`] after [`LATEST`](Self::LATEST).
    pub const fn from_unix_secs(secs: u64) -> Result<Self, LastDancedError> {
        if secs > Self::LATEST.0 {
            return Err(LastDancedError::TooLate(secs));
        }
        Ok(Self(secs))
    }

    /// The time `secs` whole seconds after 1970-01-01 00:00 UTC, or [`LATEST`](Self::LATEST)
    /// for a later one: for a clock set too far ahead, which must not stop a round.
    #[must_use]
    pub const fn saturating_from_unix_secs(secs: u64) -> Self {
        if secs > Self::LATEST.0 {
            Self::LATEST
        } else {
            Self(secs)
        }
    }

    /// The whole seconds since 1970-01-01 00:00 UTC.
    #[must_use]
    pub const fn unix_secs(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_seconds_since_the_epoch() {
        assert_eq!(
            LastDanced::from_unix_secs(1_798_000_000).map(LastDanced::unix_secs),
            Ok(1_798_000_000)
        );
    }

    #[test]
    fn accepts_the_epoch_and_the_end_of_the_year_9999() {
        assert_eq!(
            LastDanced::from_unix_secs(0).map(LastDanced::unix_secs),
            Ok(0)
        );
        assert_eq!(
            LastDanced::from_unix_secs(253_402_300_799),
            Ok(LastDanced::LATEST)
        );
    }

    #[test]
    fn refuses_a_time_after_the_year_9999() {
        assert_eq!(
            LastDanced::from_unix_secs(253_402_300_800),
            Err(LastDancedError::TooLate(253_402_300_800))
        );
        assert_eq!(
            LastDanced::from_unix_secs(u64::MAX),
            Err(LastDancedError::TooLate(u64::MAX))
        );
        assert!(
            LastDancedError::TooLate(u64::MAX)
                .to_string()
                .contains("9999")
        );
    }

    #[test]
    fn saturates_a_clock_set_too_far_ahead_at_the_latest_date() {
        assert_eq!(
            LastDanced::saturating_from_unix_secs(u64::MAX),
            LastDanced::LATEST
        );
        assert_eq!(
            LastDanced::saturating_from_unix_secs(1_798_000_000).unix_secs(),
            1_798_000_000
        );
        assert_eq!(LastDanced::saturating_from_unix_secs(0).unix_secs(), 0);
    }

    #[test]
    fn orders_earlier_dates_first() {
        let epoch = LastDanced::saturating_from_unix_secs(0);
        let later = LastDanced::saturating_from_unix_secs(1);
        assert!(epoch < later && later < LastDanced::LATEST);
    }

    #[test]
    fn lets_every_date_be_shown_in_milliseconds_exactly_by_the_ui() {
        // JavaScript numbers hold integers exactly up to 2^53 - 1.
        let latest_millis = LastDanced::LATEST.unix_secs() * 1000;
        assert!(latest_millis < (1_u64 << 53));
    }
}
