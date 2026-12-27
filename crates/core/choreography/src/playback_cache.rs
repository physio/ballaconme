//! The playback cache policy: which cached videos to keep, which to delete.
//!
//! The playback cache keeps the downloaded reference videos on this computer, so that dancing a
//! video again needs no download. This module decides, without touching any file or reading the
//! clock, which cached videos have expired and which are evicted to stay under the size limit:
//! the media adapter lists the cache, passes the time in and deletes what it is told.

use core::fmt;
use core::num::NonZeroU64;
use core::time::Duration;

use crate::VideoSourceId;

/// A time on the wall clock as the playback cache dates its videos: whole seconds since
/// 1970-01-01 00:00 UTC. The domain never reads the clock: the app reads it and passes it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CacheTime(u64);

impl CacheTime {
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

    /// How long after `earlier` this time lies, or zero when it lies before it (a clock set
    /// back).
    #[must_use]
    pub const fn since(self, earlier: Self) -> Duration {
        Duration::from_secs(self.0.saturating_sub(earlier.0))
    }
}

/// Why cache limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheLimitsError {
    /// Cached videos would expire at once: they must be kept at least one second.
    NoKeepTime,
    /// The cache could hold nothing: its size limit must be at least one byte.
    NoSpace,
}

impl fmt::Display for CacheLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoKeepTime => write!(f, "cached videos must be kept at least one second"),
            Self::NoSpace => write!(f, "the playback cache must hold at least one byte"),
        }
    }
}

impl std::error::Error for CacheLimitsError {}

/// The **cache limits** of the playback cache: how long a cached video is kept after it was
/// last used, and how many bytes all cached videos may take together.
///
/// Invariant, established on construction: both are positive, whole seconds for the keep time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheLimits {
    keep_for: Duration,
    max_bytes: NonZeroU64,
}

impl CacheLimits {
    /// How long a cached video is kept after it was last used by default: 7 days.
    pub const KEEP_FOR: Duration = Duration::from_hours(7 * 24);
    /// How many bytes the cached videos may take together by default: 5 GB.
    pub const MAX_BYTES: u64 = 5_000_000_000;

    /// Limits keeping a cached video `keep_for` (in whole seconds, any fraction dropped) after
    /// it was last used, and all of them under `max_bytes` together.
    ///
    /// # Errors
    ///
    /// Returns [`CacheLimitsError::NoKeepTime`] for a keep time under one second, and
    /// [`CacheLimitsError::NoSpace`] for a size limit of zero.
    pub fn new(keep_for: Duration, max_bytes: u64) -> Result<Self, CacheLimitsError> {
        let keep_for = Duration::from_secs(keep_for.as_secs());
        if keep_for.is_zero() {
            return Err(CacheLimitsError::NoKeepTime);
        }
        let max_bytes = NonZeroU64::new(max_bytes).ok_or(CacheLimitsError::NoSpace)?;
        Ok(Self {
            keep_for,
            max_bytes,
        })
    }

    /// How long a cached video is kept after it was last used.
    #[must_use]
    pub const fn keep_for(self) -> Duration {
        self.keep_for
    }

    /// How many bytes the cached videos may take together.
    #[must_use]
    pub const fn max_bytes(self) -> u64 {
        self.max_bytes.get()
    }

    /// Whether a video last used at `last_used` has expired at `now`: it was last used the keep
    /// time ago or longer. A video last used after `now` (the clock was set back) counts as used
    /// `now`, so that it never lasts longer than the keep time after the clock is right again.
    #[must_use]
    pub fn has_expired(self, last_used: CacheTime, now: CacheTime) -> bool {
        now.since(last_used) >= self.keep_for
    }

    /// The **cache clean-up** of `videos` at `now`. Videos in use are never deleted. Of the
    /// others:
    ///
    /// 1. those that have expired go;
    /// 2. a video larger than the size limit on its own goes, since keeping it would mean
    ///    deleting every other one: it was kept only while it was in use;
    /// 3. while the videos left (those in use included) take more than the size limit, the
    ///    least recently used goes first, ties going to the video source id, so that the
    ///    order never depends on how the cache lists them.
    ///
    /// A video last used after `now` (the clock was set back) is dated `now` again.
    #[must_use]
    pub fn clean_up(self, videos: &[CacheEntry], now: CacheTime) -> CacheCleanUp {
        let mut clean_up = CacheCleanUp::default();
        let mut kept: Vec<&CacheEntry> = Vec::with_capacity(videos.len());
        for video in videos {
            let deletable = !video.in_use;
            if deletable && self.has_expired(video.last_used, now) {
                clean_up.expired.push(video.source.clone());
            } else if deletable && video.bytes > self.max_bytes() {
                clean_up.evicted.push(video.source.clone());
            } else {
                kept.push(video);
            }
        }
        let mut total = total_bytes(kept.iter().copied());
        let mut evictable: Vec<&CacheEntry> =
            kept.iter().copied().filter(|video| !video.in_use).collect();
        evictable.sort_by(|a, b| {
            a.last_used_at(now)
                .cmp(&b.last_used_at(now))
                .then_with(|| a.source.cmp(&b.source))
        });
        let mut evictable = evictable.into_iter();
        while total > self.max_bytes() {
            let Some(video) = evictable.next() else {
                break;
            };
            total = total.saturating_sub(video.bytes);
            clean_up.evicted.push(video.source.clone());
        }
        clean_up.redated = kept
            .iter()
            .filter(|video| video.last_used > now && !clean_up.evicted.contains(&video.source))
            .map(|video| video.source.clone())
            .collect();
        clean_up
    }
}

impl Default for CacheLimits {
    /// Seven days and 5 GB.
    fn default() -> Self {
        Self {
            keep_for: Self::KEEP_FOR,
            max_bytes: NonZeroU64::new(Self::MAX_BYTES).unwrap_or(NonZeroU64::MIN),
        }
    }
}

/// A **cached video** as the playback cache policy sees it: the reference video it is a copy of,
/// how many bytes it takes, when it was **last used** (prepared or danced), and whether it is in
/// use now (prepared, or played), which keeps it from being deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheEntry {
    source: VideoSourceId,
    bytes: u64,
    last_used: CacheTime,
    in_use: bool,
}

impl CacheEntry {
    /// The copy of the video of `source`, taking `bytes`, last used at `last_used`, not in use.
    #[must_use]
    pub const fn new(source: VideoSourceId, bytes: u64, last_used: CacheTime) -> Self {
        Self {
            source,
            bytes,
            last_used,
            in_use: false,
        }
    }

    /// The same video, in use or not.
    #[must_use]
    pub fn in_use(self, in_use: bool) -> Self {
        Self { in_use, ..self }
    }

    /// The reference video it is a copy of.
    #[must_use]
    pub const fn source(&self) -> &VideoSourceId {
        &self.source
    }

    /// How many bytes it takes.
    #[must_use]
    pub const fn bytes(&self) -> u64 {
        self.bytes
    }

    /// When it was last prepared or danced.
    #[must_use]
    pub const fn last_used(&self) -> CacheTime {
        self.last_used
    }

    /// Whether it is in use now.
    #[must_use]
    pub const fn is_in_use(&self) -> bool {
        self.in_use
    }

    /// When it was last used, as seen at `now`: never after `now`.
    fn last_used_at(&self, now: CacheTime) -> CacheTime {
        self.last_used.min(now)
    }
}

/// How many bytes `videos` take together, saturating at the largest count.
#[must_use]
pub fn total_bytes<'a>(videos: impl IntoIterator<Item = &'a CacheEntry>) -> u64 {
    videos
        .into_iter()
        .fold(0, |total, video| total.saturating_add(video.bytes))
}

/// What a cache clean-up does: the cached videos it deletes, because they expired or to make
/// room, and those it dates again because they were last used after now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CacheCleanUp {
    expired: Vec<VideoSourceId>,
    evicted: Vec<VideoSourceId>,
    redated: Vec<VideoSourceId>,
}

impl CacheCleanUp {
    /// The videos last used the keep time ago or longer, in the order they were listed.
    #[must_use]
    pub fn expired(&self) -> &[VideoSourceId] {
        &self.expired
    }

    /// The videos evicted to stay under the size limit, in the order they go: those larger than
    /// the limit on their own first, then the least recently used.
    #[must_use]
    pub fn evicted(&self) -> &[VideoSourceId] {
        &self.evicted
    }

    /// Every video deleted: the expired ones, then the evicted ones.
    pub fn deleted(&self) -> impl Iterator<Item = &VideoSourceId> {
        self.expired.iter().chain(&self.evicted)
    }

    /// The videos kept but last used after now (the clock was set back), to date now.
    #[must_use]
    pub fn redated(&self) -> &[VideoSourceId] {
        &self.redated
    }

    /// Whether it changes nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.expired.is_empty() && self.evicted.is_empty() && self.redated.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::VideoUrl;

    const DAY: u64 = 24 * 60 * 60;
    const GB: u64 = 1_000_000_000;
    /// 2026-12-23 12:00 UTC.
    const NOW: u64 = 1_798_027_200;

    fn source(video_id: &str) -> VideoSourceId {
        VideoSourceId::from_url(
            &VideoUrl::parse(&format!("https://www.youtube.com/watch?v={video_id}")).unwrap(),
        )
    }

    fn now() -> CacheTime {
        CacheTime::from_unix_secs(NOW)
    }

    /// A video of `bytes`, last used `days_ago` days before now.
    fn video(video_id: &str, bytes: u64, days_ago: u64) -> CacheEntry {
        CacheEntry::new(
            source(video_id),
            bytes,
            CacheTime::from_unix_secs(NOW - days_ago * DAY),
        )
    }

    fn ids(sources: &[VideoSourceId]) -> Vec<&str> {
        sources.iter().map(VideoSourceId::as_str).collect()
    }

    #[test]
    fn keeps_videos_seven_days_within_five_gigabytes_by_default() {
        let limits = CacheLimits::default();
        assert_eq!(limits.keep_for(), Duration::from_secs(7 * DAY));
        assert_eq!(limits.max_bytes(), 5 * GB);
        assert_eq!(
            CacheLimits::new(CacheLimits::KEEP_FOR, CacheLimits::MAX_BYTES),
            Ok(limits)
        );
    }

    #[test]
    fn refuses_limits_that_keep_nothing() {
        assert_eq!(
            CacheLimits::new(Duration::ZERO, GB),
            Err(CacheLimitsError::NoKeepTime)
        );
        assert_eq!(
            CacheLimits::new(Duration::from_millis(999), GB),
            Err(CacheLimitsError::NoKeepTime)
        );
        assert_eq!(
            CacheLimits::new(Duration::from_secs(1), 0),
            Err(CacheLimitsError::NoSpace)
        );
        assert_eq!(
            CacheLimitsError::NoKeepTime.to_string(),
            "cached videos must be kept at least one second"
        );
        assert_eq!(
            CacheLimitsError::NoSpace.to_string(),
            "the playback cache must hold at least one byte"
        );
    }

    #[test]
    fn keeps_whole_seconds_of_the_keep_time() {
        let limits = CacheLimits::new(Duration::from_millis(1500), 1).unwrap();
        assert_eq!(limits.keep_for(), Duration::from_secs(1));
        assert_eq!(limits.max_bytes(), 1);
    }

    #[test]
    fn keeps_recent_videos_under_the_size_limit() {
        let videos = [video("aaaaaaaaaaa", GB, 0), video("bbbbbbbbbbb", 2 * GB, 6)];
        let clean_up = CacheLimits::default().clean_up(&videos, now());
        assert!(clean_up.is_empty(), "{clean_up:?}");
    }

    #[test]
    fn deletes_a_video_exactly_seven_days_after_it_was_last_used() {
        let limits = CacheLimits::default();
        let used = CacheTime::from_unix_secs(NOW - 7 * DAY);
        assert!(limits.has_expired(used, now()));
        assert!(!limits.has_expired(CacheTime::from_unix_secs(NOW - 7 * DAY + 1), now()));
        let videos = [
            video("aaaaaaaaaaa", GB, 7),
            CacheEntry::new(
                source("bbbbbbbbbbb"),
                GB,
                CacheTime::from_unix_secs(NOW - 7 * DAY + 1),
            ),
            video("ccccccccccc", GB, 30),
        ];
        let clean_up = limits.clean_up(&videos, now());
        assert_eq!(
            ids(clean_up.expired()),
            ["youtube:aaaaaaaaaaa", "youtube:ccccccccccc"]
        );
        assert_eq!(clean_up.evicted(), []);
    }

    #[test]
    fn evicts_the_least_recently_used_videos_first_past_the_size_limit() {
        let videos = [
            video("aaaaaaaaaaa", 2 * GB, 1),
            video("bbbbbbbbbbb", 2 * GB, 3),
            video("ccccccccccc", 2 * GB, 0),
            video("ddddddddddd", 2 * GB, 2),
        ];
        let clean_up = CacheLimits::default().clean_up(&videos, now());
        // 8 GB: the two least recently used go, leaving 4 GB.
        assert_eq!(
            ids(clean_up.evicted()),
            ["youtube:bbbbbbbbbbb", "youtube:ddddddddddd"]
        );
        assert_eq!(clean_up.expired(), []);
    }

    #[test]
    fn keeps_videos_that_fill_the_cache_exactly() {
        let videos = [
            video("aaaaaaaaaaa", 3 * GB, 1),
            video("bbbbbbbbbbb", 2 * GB, 2),
        ];
        assert!(CacheLimits::default().clean_up(&videos, now()).is_empty());
    }

    #[test]
    fn breaks_ties_in_the_eviction_order_by_video_source_id() {
        let videos = [
            video("ccccccccccc", 3 * GB, 1),
            video("aaaaaaaaaaa", 3 * GB, 1),
            video("bbbbbbbbbbb", 3 * GB, 1),
        ];
        let clean_up = CacheLimits::default().clean_up(&videos, now());
        assert_eq!(
            ids(clean_up.evicted()),
            ["youtube:aaaaaaaaaaa", "youtube:bbbbbbbbbbb"]
        );
    }

    #[test]
    fn never_deletes_a_video_in_use() {
        let videos = [
            video("aaaaaaaaaaa", 4 * GB, 30).in_use(true),
            video("bbbbbbbbbbb", 4 * GB, 0),
            video("ccccccccccc", 9 * GB, 0).in_use(true),
        ];
        let clean_up = CacheLimits::default().clean_up(&videos, now());
        assert_eq!(clean_up.expired(), []);
        // The videos in use take 13 GB: the one that may go goes.
        assert_eq!(ids(clean_up.evicted()), ["youtube:bbbbbbbbbbb"]);
    }

    #[test]
    fn keeps_a_video_larger_than_the_limit_only_while_it_is_in_use() {
        let big = video("aaaaaaaaaaa", 6 * GB, 0);
        let other = video("bbbbbbbbbbb", GB, 3);
        let limits = CacheLimits::default();

        let in_use = limits.clean_up(&[big.clone().in_use(true), other.clone()], now());
        assert_eq!(ids(in_use.evicted()), ["youtube:bbbbbbbbbbb"]);

        let done = limits.clean_up(&[big, other], now());
        // Only the big one goes: the other fits on its own.
        assert_eq!(ids(done.evicted()), ["youtube:aaaaaaaaaaa"]);
    }

    #[test]
    fn deletes_nothing_in_an_empty_cache() {
        let clean_up = CacheLimits::default().clean_up(&[], now());
        assert!(clean_up.is_empty());
        assert_eq!(clean_up.deleted().count(), 0);
        assert_eq!(total_bytes(&[]), 0);
    }

    #[test]
    fn keeps_videos_of_zero_bytes_until_they_expire() {
        let videos = [video("aaaaaaaaaaa", 0, 1), video("bbbbbbbbbbb", 0, 8)];
        let clean_up = CacheLimits::default().clean_up(&videos, now());
        assert_eq!(ids(clean_up.expired()), ["youtube:bbbbbbbbbbb"]);
        assert_eq!(clean_up.evicted(), []);
    }

    #[test]
    fn dates_again_a_video_last_used_after_now_when_the_clock_went_back() {
        let future = CacheEntry::new(
            source("aaaaaaaaaaa"),
            GB,
            CacheTime::from_unix_secs(NOW + 365 * DAY),
        );
        let limits = CacheLimits::default();
        assert!(!limits.has_expired(future.last_used(), now()));
        let clean_up = limits.clean_up(&[future, video("bbbbbbbbbbb", GB, 1)], now());
        assert_eq!(clean_up.expired(), []);
        assert_eq!(clean_up.evicted(), []);
        assert_eq!(ids(clean_up.redated()), ["youtube:aaaaaaaaaaa"]);
    }

    #[test]
    fn evicts_a_video_dated_after_now_as_if_it_were_used_now() {
        let videos = [
            CacheEntry::new(
                source("aaaaaaaaaaa"),
                3 * GB,
                CacheTime::from_unix_secs(NOW + DAY),
            ),
            video("bbbbbbbbbbb", 3 * GB, 0),
        ];
        let clean_up = CacheLimits::default().clean_up(&videos, now());
        // Both count as used now: the tie goes to the video source id.
        assert_eq!(ids(clean_up.evicted()), ["youtube:aaaaaaaaaaa"]);
        assert_eq!(clean_up.redated(), [], "an evicted video is not dated");
    }

    #[test]
    fn lists_every_deleted_video_expired_first() {
        let videos = [video("aaaaaaaaaaa", 6 * GB, 1), video("bbbbbbbbbbb", GB, 9)];
        let clean_up = CacheLimits::default().clean_up(&videos, now());
        let deleted: Vec<&str> = clean_up.deleted().map(VideoSourceId::as_str).collect();
        assert_eq!(deleted, ["youtube:bbbbbbbbbbb", "youtube:aaaaaaaaaaa"]);
    }

    #[test]
    fn adds_up_sizes_without_overflowing() {
        let videos = [
            video("aaaaaaaaaaa", u64::MAX, 0),
            video("bbbbbbbbbbb", 1, 0),
        ];
        assert_eq!(total_bytes(&videos), u64::MAX);
    }

    #[test]
    fn measures_time_since_without_going_negative() {
        let earlier = CacheTime::from_unix_secs(10);
        let later = CacheTime::from_unix_secs(70);
        assert_eq!(later.since(earlier), Duration::from_secs(60));
        assert_eq!(earlier.since(later), Duration::ZERO);
        assert_eq!(later.unix_secs(), 70);
    }

    #[test]
    fn describes_a_cached_video() {
        let entry = video("aaaaaaaaaaa", 42, 0);
        assert_eq!(entry.source().as_str(), "youtube:aaaaaaaaaaa");
        assert_eq!(entry.bytes(), 42);
        assert_eq!(entry.last_used(), now());
        assert!(!entry.is_in_use());
        assert!(entry.in_use(true).is_in_use());
    }
}
