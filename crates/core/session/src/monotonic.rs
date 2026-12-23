//! Monotonic instants and the monotonic clock port.

use core::time::Duration;

/// A point on a clock that never goes backwards, measured from that clock's start.
///
/// It is not the time of day. Camera frames and the playback reports of the UI are stamped on
/// the same monotonic clock, so that they can be compared (see `docs/domain.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MonotonicInstant(Duration);

impl MonotonicInstant {
    /// The start of the clock.
    pub const START: Self = Self(Duration::ZERO);

    /// The instant `elapsed` after the start of the clock.
    #[must_use]
    pub const fn from_elapsed(elapsed: Duration) -> Self {
        Self(elapsed)
    }

    /// The instant `millis` milliseconds after the start of the clock.
    #[must_use]
    pub const fn from_millis(millis: u64) -> Self {
        Self(Duration::from_millis(millis))
    }

    /// The time from the start of the clock to this instant.
    #[must_use]
    pub const fn elapsed(self) -> Duration {
        self.0
    }

    /// The time from `earlier` to this instant, or `None` when `earlier` comes after it.
    #[must_use]
    pub const fn checked_duration_since(self, earlier: Self) -> Option<Duration> {
        self.0.checked_sub(earlier.0)
    }
}

/// Port: tells the current monotonic instant.
///
/// Core crates never read the clock themselves: an adapter implements this port, and tests
/// use a clock they move by hand.
pub trait MonotonicClock {
    /// The current instant. Two calls never go backwards.
    fn now(&self) -> MonotonicInstant;
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use super::*;

    /// A clock that moves only when told to.
    struct ManualClock(Cell<MonotonicInstant>);

    impl MonotonicClock for ManualClock {
        fn now(&self) -> MonotonicInstant {
            self.0.get()
        }
    }

    #[test]
    fn measures_the_time_since_an_earlier_instant() {
        let earlier = MonotonicInstant::from_millis(1_000);
        let later = MonotonicInstant::from_millis(1_250);
        assert_eq!(
            later.checked_duration_since(earlier),
            Some(Duration::from_millis(250))
        );
    }

    #[test]
    fn measures_zero_since_the_same_instant() {
        let instant = MonotonicInstant::from_millis(42);
        assert_eq!(
            instant.checked_duration_since(instant),
            Some(Duration::ZERO)
        );
    }

    #[test]
    fn has_no_duration_since_a_later_instant() {
        let earlier = MonotonicInstant::from_millis(1_000);
        let later = MonotonicInstant::from_millis(1_001);
        assert_eq!(earlier.checked_duration_since(later), None);
    }

    #[test]
    fn starts_at_zero_and_orders_instants_by_time() {
        assert_eq!(MonotonicInstant::START.elapsed(), Duration::ZERO);
        assert_eq!(MonotonicInstant::default(), MonotonicInstant::START);
        assert!(MonotonicInstant::from_millis(1) > MonotonicInstant::START);
        assert_eq!(
            MonotonicInstant::from_elapsed(Duration::from_millis(7)),
            MonotonicInstant::from_millis(7)
        );
    }

    #[test]
    fn handles_the_largest_instant() {
        let last = MonotonicInstant::from_elapsed(Duration::MAX);
        assert_eq!(
            last.checked_duration_since(MonotonicInstant::START),
            Some(Duration::MAX)
        );
        assert_eq!(MonotonicInstant::START.checked_duration_since(last), None);
    }

    #[test]
    fn can_be_read_through_the_port() {
        let clock = ManualClock(Cell::new(MonotonicInstant::from_millis(5)));
        let port: &dyn MonotonicClock = &clock;
        assert_eq!(port.now(), MonotonicInstant::from_millis(5));
        clock.0.set(MonotonicInstant::from_millis(9));
        assert_eq!(port.now(), MonotonicInstant::from_millis(9));
    }
}
