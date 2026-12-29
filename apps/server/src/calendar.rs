//! The server's time: an instant in whole seconds, and its day and month by the calendar (UTC).

use choreography::ShareDate;

/// An instant, in whole seconds since 1970-01-01 UTC, at most the end of the year 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnixTime(u64);

impl UnixTime {
    /// The last second of the year 9999: later instants are taken as this one.
    pub const MAX_SECS: u64 = 253_402_300_799;

    /// The instant `secs` seconds after 1970-01-01 UTC, at most [`MAX_SECS`](Self::MAX_SECS).
    #[must_use]
    pub const fn from_secs(secs: u64) -> Self {
        if secs > Self::MAX_SECS {
            Self(Self::MAX_SECS)
        } else {
            Self(secs)
        }
    }

    /// The seconds since 1970-01-01 UTC.
    #[must_use]
    pub const fn secs(self) -> u64 {
        self.0
    }

    /// The instant `secs` seconds later.
    #[must_use]
    pub const fn plus_secs(self, secs: u64) -> Self {
        Self::from_secs(self.0.saturating_add(secs))
    }

    /// The day of this instant, by the calendar (UTC).
    ///
    /// # Panics
    ///
    /// Never: every instant up to [`MAX_SECS`](Self::MAX_SECS) has a day between 1970 and 9999.
    #[must_use]
    pub fn day(self) -> ShareDate {
        let (year, month, day) = civil_from_days(self.0 / 86_400);
        ShareDate::new(year, month, day).expect("every instant has a day from 1970 to 9999")
    }

    /// The month of this instant, written `YYYY-MM`.
    #[must_use]
    pub fn month(self) -> String {
        let day = self.day();
        format!("{:04}-{:02}", day.year(), day.month())
    }
}

/// The year, month and day of the day `days` days after 1970-01-01 (Howard Hinnant's
/// `civil_from_days`, for days on or after the epoch).
fn civil_from_days(days: u64) -> (u16, u8, u8) {
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (
        u16::try_from(year).unwrap_or(u16::MAX),
        u8::try_from(month).unwrap_or(0),
        u8::try_from(day).unwrap_or(0),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_epoch_is_the_first_of_january_1970() {
        assert_eq!(UnixTime::from_secs(0).day().to_string(), "1970-01-01");
        assert_eq!(UnixTime::from_secs(86_399).day().to_string(), "1970-01-01");
        assert_eq!(UnixTime::from_secs(86_400).day().to_string(), "1970-01-02");
    }

    #[test]
    fn tells_the_day_and_the_month_of_an_instant() {
        // 2026-12-29T10:00:00Z.
        let instant = UnixTime::from_secs(1_798_538_400);
        assert_eq!(instant.day().to_string(), "2026-12-29");
        assert_eq!(instant.month(), "2026-12");
    }

    #[test]
    fn counts_leap_days() {
        // 2024-02-29T00:00:00Z, then a day later.
        assert_eq!(
            UnixTime::from_secs(1_709_164_800).day().to_string(),
            "2024-02-29"
        );
        assert_eq!(
            UnixTime::from_secs(1_709_164_800 + 86_400)
                .day()
                .to_string(),
            "2024-03-01"
        );
        // 2100 is not a leap year: 2100-02-28 is followed by 2100-03-01.
        assert_eq!(
            UnixTime::from_secs(4_107_456_000).day().to_string(),
            "2100-02-28"
        );
        assert_eq!(
            UnixTime::from_secs(4_107_456_000 + 86_400)
                .day()
                .to_string(),
            "2100-03-01"
        );
    }

    #[test]
    fn takes_instants_after_the_year_9999_as_its_last_second() {
        let last = UnixTime::from_secs(u64::MAX);
        assert_eq!(last.secs(), UnixTime::MAX_SECS);
        assert_eq!(last.day().to_string(), "9999-12-31");
        assert_eq!(last.plus_secs(10), last);
    }
}
