//! The rate limits, in memory only: per access key, and per address for failed
//! authentications. Nothing here is ever written; an address is forgotten within two minutes
//! of its last failure, and at most an hour after it was first seen.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Mutex, MutexGuard};

use crate::calendar::UnixTime;
use crate::ports::KeyId;

/// What an access key does that the rate limits count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    /// A `PUT` of an analysis.
    Upload,
    /// A `GET` of an analysis.
    Download,
    /// A `GET` of a page of the community library.
    ListPage,
}

impl Action {
    /// The windows of this action: at most `.1` actions in any `.0` seconds.
    const fn windows(self) -> &'static [(u64, usize)] {
        match self {
            Self::Upload => &[(HOUR, 20), (DAY, 100)],
            Self::Download => &[(HOUR, 300)],
            Self::ListPage => &[(HOUR, 600)],
        }
    }
}

const MINUTE: u64 = 60;
const HOUR: u64 = 3600;
const DAY: u64 = 86_400;

/// Failed authentications from one address within a minute that block it.
pub const FAILURES_TO_BLOCK: usize = 10;

/// The most addresses held at once. Beyond it a new address is not counted, so that
/// forged addresses cannot fill the memory.
const MAX_ADDRESSES: usize = 10_000;

/// Refused by a rate limit: try again after this many seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryAfter(pub u64);

/// The rate limits per access key: a sliding window of the instants of each action.
#[derive(Debug, Default)]
pub struct KeyLimits {
    actions: Mutex<HashMap<(KeyId, Action), VecDeque<u64>>>,
}

impl KeyLimits {
    /// Counts `action` of key `key` at `now`, or refuses it when a window is full.
    ///
    /// # Errors
    ///
    /// Returns when the action is allowed again, when a window is full; the refused action
    /// is not counted.
    pub fn allow(&self, key: KeyId, action: Action, now: UnixTime) -> Result<(), RetryAfter> {
        let now = now.secs();
        let windows = action.windows();
        let longest = windows.iter().map(|(secs, _)| *secs).max().unwrap_or(0);
        let mut actions = lock(&self.actions);
        let instants = actions.entry((key, action)).or_default();
        while instants
            .front()
            .is_some_and(|instant| instant + longest <= now)
        {
            instants.pop_front();
        }
        for (secs, most) in windows {
            let in_window = instants
                .iter()
                .rev()
                .take_while(|instant| *instant + secs > now);
            let count = in_window.clone().count();
            if count >= *most {
                let oldest = in_window.last().copied().unwrap_or(now);
                return Err(RetryAfter((oldest + secs).saturating_sub(now).max(1)));
            }
        }
        instants.push_back(now);
        Ok(())
    }
}

/// The failed authentications of one address.
#[derive(Debug, Default)]
struct Failures {
    /// The instants of the failures of the last minute.
    instants: VecDeque<u64>,
    /// Until when the address is refused.
    blocked_until: Option<u64>,
    /// When the address was first held, to forget it within an hour whatever happens.
    first_seen: u64,
}

/// The failed authentications per address: ten within a minute block the address for a
/// minute.
#[derive(Debug, Default)]
pub struct FailedAuthentications {
    addresses: Mutex<HashMap<IpAddr, Failures>>,
}

impl FailedAuthentications {
    /// Whether `address` is blocked at `now`.
    ///
    /// # Errors
    ///
    /// Returns when it may try again, when it is blocked.
    pub fn check(&self, address: IpAddr, now: UnixTime) -> Result<(), RetryAfter> {
        let now = now.secs();
        match lock(&self.addresses)
            .get(&address)
            .and_then(|failures| failures.blocked_until)
        {
            Some(until) if until > now => Err(RetryAfter(until - now)),
            _ => Ok(()),
        }
    }

    /// Counts a failed authentication from `address` at `now`.
    pub fn record(&self, address: IpAddr, now: UnixTime) {
        let now = now.secs();
        let mut addresses = lock(&self.addresses);
        if addresses.len() >= MAX_ADDRESSES && !addresses.contains_key(&address) {
            forget_old(&mut addresses, now);
            if addresses.len() >= MAX_ADDRESSES {
                return;
            }
        }
        let failures = addresses.entry(address).or_insert_with(|| Failures {
            first_seen: now,
            ..Failures::default()
        });
        while failures
            .instants
            .front()
            .is_some_and(|instant| instant + MINUTE <= now)
        {
            failures.instants.pop_front();
        }
        failures.instants.push_back(now);
        if failures.instants.len() >= FAILURES_TO_BLOCK {
            failures.blocked_until = Some(now + MINUTE);
            failures.instants.clear();
        }
    }

    /// Forgets the addresses that are not blocked and failed more than a minute ago, and
    /// every address held for an hour.
    pub fn forget_old(&self, now: UnixTime) {
        forget_old(&mut lock(&self.addresses), now.secs());
    }

    /// How many addresses are held.
    #[must_use]
    pub fn held(&self) -> usize {
        lock(&self.addresses).len()
    }
}

fn forget_old(addresses: &mut HashMap<IpAddr, Failures>, now: u64) {
    addresses.retain(|_, failures| {
        let recent = failures
            .instants
            .back()
            .is_some_and(|instant| instant + MINUTE > now);
        let blocked = failures.blocked_until.is_some_and(|until| until > now);
        (recent || blocked) && failures.first_seen + HOUR > now
    });
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 1_798_538_400;

    fn at(secs: u64) -> UnixTime {
        UnixTime::from_secs(START + secs)
    }

    fn address(last: u8) -> IpAddr {
        IpAddr::from([192, 0, 2, last])
    }

    #[test]
    fn allows_twenty_uploads_an_hour_then_refuses_until_the_first_leaves_the_window() {
        let limits = KeyLimits::default();
        for second in 0..20 {
            limits.allow(KeyId(1), Action::Upload, at(second)).unwrap();
        }
        assert_eq!(
            limits.allow(KeyId(1), Action::Upload, at(100)),
            Err(RetryAfter(HOUR - 100))
        );
        limits.allow(KeyId(1), Action::Upload, at(HOUR)).unwrap();
    }

    #[test]
    fn allows_a_hundred_uploads_a_day() {
        let limits = KeyLimits::default();
        for hour in 0..5 {
            for second in 0..20 {
                limits
                    .allow(KeyId(1), Action::Upload, at(hour * HOUR + second))
                    .unwrap();
            }
        }
        let refused = limits.allow(KeyId(1), Action::Upload, at(5 * HOUR));
        assert_eq!(refused, Err(RetryAfter(DAY - 5 * HOUR)));
        limits.allow(KeyId(1), Action::Upload, at(DAY)).unwrap();
    }

    #[test]
    fn counts_each_key_and_each_action_apart() {
        let limits = KeyLimits::default();
        for _ in 0..20 {
            limits.allow(KeyId(1), Action::Upload, at(0)).unwrap();
        }
        assert!(limits.allow(KeyId(1), Action::Upload, at(0)).is_err());
        limits.allow(KeyId(2), Action::Upload, at(0)).unwrap();
        limits.allow(KeyId(1), Action::Download, at(0)).unwrap();
        limits.allow(KeyId(1), Action::ListPage, at(0)).unwrap();
    }

    #[test]
    fn allows_three_hundred_downloads_and_six_hundred_pages_an_hour() {
        let limits = KeyLimits::default();
        for _ in 0..300 {
            limits.allow(KeyId(1), Action::Download, at(0)).unwrap();
        }
        assert!(limits.allow(KeyId(1), Action::Download, at(1)).is_err());
        for _ in 0..600 {
            limits.allow(KeyId(1), Action::ListPage, at(0)).unwrap();
        }
        assert!(limits.allow(KeyId(1), Action::ListPage, at(1)).is_err());
    }

    #[test]
    fn a_refused_action_is_not_counted() {
        let limits = KeyLimits::default();
        for _ in 0..20 {
            limits.allow(KeyId(1), Action::Upload, at(0)).unwrap();
        }
        for second in 1..50 {
            assert!(limits.allow(KeyId(1), Action::Upload, at(second)).is_err());
        }
        limits.allow(KeyId(1), Action::Upload, at(HOUR)).unwrap();
    }

    #[test]
    fn blocks_an_address_for_a_minute_after_ten_failures() {
        let failures = FailedAuthentications::default();
        for second in 0..9 {
            failures.record(address(1), at(second));
            assert_eq!(failures.check(address(1), at(second)), Ok(()));
        }
        failures.record(address(1), at(9));
        assert_eq!(failures.check(address(1), at(9)), Err(RetryAfter(60)));
        assert_eq!(failures.check(address(1), at(68)), Err(RetryAfter(1)));
        assert_eq!(failures.check(address(1), at(69)), Ok(()));
        assert_eq!(failures.check(address(2), at(9)), Ok(()));
    }

    #[test]
    fn failures_more_than_a_minute_apart_do_not_block() {
        let failures = FailedAuthentications::default();
        for minute in 0..20 {
            failures.record(address(1), at(minute * 7));
        }
        assert_eq!(failures.check(address(1), at(140)), Ok(()));
    }

    #[test]
    fn forgets_an_address_a_minute_after_its_last_failure() {
        let failures = FailedAuthentications::default();
        failures.record(address(1), at(0));
        failures.forget_old(at(59));
        assert_eq!(failures.held(), 1);
        failures.forget_old(at(60));
        assert_eq!(failures.held(), 0);
    }

    #[test]
    fn forgets_a_blocked_address_once_its_block_ends() {
        let failures = FailedAuthentications::default();
        for _ in 0..10 {
            failures.record(address(1), at(0));
        }
        failures.forget_old(at(59));
        assert_eq!(failures.held(), 1);
        failures.forget_old(at(60));
        assert_eq!(failures.held(), 0);
    }

    #[test]
    fn never_holds_an_address_for_an_hour() {
        let failures = FailedAuthentications::default();
        for second in (0..HOUR).step_by(30) {
            failures.record(address(1), at(second));
            failures.forget_old(at(second));
            assert_eq!(failures.held(), 1);
        }
        // Still failing every 30 s, but held since an hour ago: forgotten.
        failures.forget_old(at(HOUR));
        assert_eq!(failures.held(), 0);
    }

    #[test]
    fn holds_at_most_ten_thousand_addresses() {
        let failures = FailedAuthentications::default();
        for index in 0..=u32::try_from(MAX_ADDRESSES).unwrap() {
            failures.record(IpAddr::from(index.to_be_bytes()), at(0));
        }
        assert_eq!(failures.held(), MAX_ADDRESSES);
        failures.record(IpAddr::from([255, 255, 255, 255]), at(61));
        assert_eq!(failures.held(), 1);
    }
}
