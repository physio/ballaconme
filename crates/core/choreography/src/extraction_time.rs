//! When the choreography extraction of a cast finished, by the wall clock.

/// When the choreography extraction of a cast finished: wall-clock time, in whole seconds since
/// 1970-01-01 00:00 UTC.
///
/// The domain never reads the clock: the app reads it and passes it in. It is kept with the
/// cast, so that the choreography library can show when each video was prepared and list the
/// most recent first. Casts stored before it was kept have none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExtractionTime(u64);

impl ExtractionTime {
    /// The time `secs` whole seconds after 1970-01-01 00:00 UTC.
    #[must_use]
    pub const fn from_unix_secs(secs: u64) -> Self {
        Self(secs)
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
            ExtractionTime::from_unix_secs(1_798_000_000).unix_secs(),
            1_798_000_000
        );
    }

    #[test]
    fn orders_earlier_times_first_from_the_epoch_to_the_last_second() {
        let epoch = ExtractionTime::from_unix_secs(0);
        let later = ExtractionTime::from_unix_secs(1);
        let last = ExtractionTime::from_unix_secs(u64::MAX);
        assert!(epoch < later && later < last);
        assert_eq!(last.unix_secs(), u64::MAX);
    }
}
