//! The system monotonic clock, and the playback clock shared by the UI and the live pose
//! pipeline.

use core::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use choreography::Timestamp;
use session::{MonotonicClock, MonotonicInstant, PlaybackClock};

/// The operating system's monotonic clock, measured from when this value was created.
#[derive(Debug, Clone, Copy)]
pub struct SystemMonotonicClock {
    start: Instant,
}

impl SystemMonotonicClock {
    /// A clock that starts now.
    #[must_use]
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
        }
    }
}

impl Default for SystemMonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl MonotonicClock for SystemMonotonicClock {
    fn now(&self) -> MonotonicInstant {
        MonotonicInstant::from_elapsed(self.start.elapsed())
    }
}

/// The playback clock shared by whoever reports playback (the UI, through the desktop app) and
/// the live pose pipeline, together with the monotonic clock that stamps both the playback
/// reports and the camera frames.
///
/// Every report is stamped with the current monotonic instant when it is made, so that the
/// reports and the capture instants of camera frames are on the same clock. Cloning gives
/// another handle to the same clock.
#[derive(Clone)]
pub struct SharedPlaybackClock {
    clock: Arc<dyn MonotonicClock + Send + Sync>,
    playback: Arc<Mutex<PlaybackClock>>,
}

impl SharedPlaybackClock {
    /// A playback clock that has not started playing, on the monotonic `clock`.
    #[must_use]
    pub fn new(clock: Arc<dyn MonotonicClock + Send + Sync>) -> Self {
        Self {
            clock,
            playback: Arc::new(Mutex::new(PlaybackClock::new())),
        }
    }

    /// A playback clock that has not started playing, on the system monotonic clock.
    #[must_use]
    pub fn system() -> Self {
        Self::new(Arc::new(SystemMonotonicClock::new()))
    }

    /// The current monotonic instant.
    #[must_use]
    pub fn now(&self) -> MonotonicInstant {
        self.clock.now()
    }

    /// The video started or resumed playing from `at`. See [`PlaybackClock::play`].
    pub fn play(&self, at: Timestamp) {
        let now = self.now();
        self.lock().play(at, now);
    }

    /// The video jumped to `at`. See [`PlaybackClock::seek`].
    pub fn seek(&self, at: Timestamp) {
        let now = self.now();
        self.lock().seek(at, now);
    }

    /// The video is still playing and is at `at`. See [`PlaybackClock::resync`].
    pub fn resync(&self, at: Timestamp) {
        let now = self.now();
        self.lock().resync(at, now);
    }

    /// The video paused at `at`. See [`PlaybackClock::pause`].
    pub fn pause(&self, at: Timestamp) {
        let now = self.now();
        self.lock().pause(at, now);
    }

    /// Playback stopped. See [`PlaybackClock::stop`].
    pub fn stop(&self) {
        self.lock().stop();
    }

    /// The timestamp of the video at `instant`. See [`PlaybackClock::timestamp_at`].
    #[must_use]
    pub fn timestamp_at(&self, instant: MonotonicInstant) -> Option<Timestamp> {
        self.lock().timestamp_at(instant)
    }

    /// A copy of the playback clock as it is now.
    #[must_use]
    pub fn playback(&self) -> PlaybackClock {
        *self.lock()
    }

    /// The playback clock, even when a thread panicked while holding it: it is always
    /// consistent, because it is only changed by value.
    fn lock(&self) -> MutexGuard<'_, PlaybackClock> {
        self.playback.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for SharedPlaybackClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SharedPlaybackClock")
            .field("playback", &self.playback())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use core::time::Duration;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::thread;

    use super::*;

    /// A monotonic clock moved by hand, shareable between threads.
    #[derive(Debug, Default)]
    pub(crate) struct ManualClock(AtomicU64);

    impl ManualClock {
        /// Moves the clock to `millis` milliseconds after its start.
        pub(crate) fn set_millis(&self, millis: u64) {
            self.0.store(millis, Ordering::SeqCst);
        }
    }

    impl MonotonicClock for ManualClock {
        fn now(&self) -> MonotonicInstant {
            MonotonicInstant::from_millis(self.0.load(Ordering::SeqCst))
        }
    }

    fn manual() -> (Arc<ManualClock>, SharedPlaybackClock) {
        let clock = Arc::new(ManualClock::default());
        let shared = SharedPlaybackClock::new(Arc::clone(&clock) as _);
        (clock, shared)
    }

    #[test]
    fn the_system_clock_never_goes_backwards() {
        let clock = SystemMonotonicClock::default();
        let first = clock.now();
        thread::sleep(Duration::from_millis(2));
        let second = clock.now();
        assert!(second > first);
        assert!(second.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn stamps_reports_with_the_current_instant() {
        let (clock, shared) = manual();
        clock.set_millis(1_000);
        shared.play(Timestamp::from_millis(5_000));
        assert_eq!(
            shared.timestamp_at(MonotonicInstant::from_millis(1_040)),
            Some(Timestamp::from_millis(5_040))
        );
        assert_eq!(shared.now(), MonotonicInstant::from_millis(1_000));
    }

    #[test]
    fn shares_the_same_playback_between_clones() {
        let (clock, shared) = manual();
        let ui = shared.clone();
        clock.set_millis(2_000);
        ui.play(Timestamp::ZERO);
        clock.set_millis(3_000);
        ui.seek(Timestamp::from_millis(60_000));
        assert_eq!(
            shared.timestamp_at(MonotonicInstant::from_millis(3_500)),
            Some(Timestamp::from_millis(60_500))
        );
        assert_eq!(
            shared.timestamp_at(MonotonicInstant::from_millis(2_500)),
            None
        );
        assert!(shared.playback().is_playing());
    }

    #[test]
    fn follows_resync_pause_and_stop() {
        let (clock, shared) = manual();
        clock.set_millis(0);
        shared.play(Timestamp::ZERO);
        clock.set_millis(1_000);
        shared.resync(Timestamp::from_millis(990));
        assert_eq!(
            shared.timestamp_at(MonotonicInstant::from_millis(1_010)),
            Some(Timestamp::from_millis(1_000))
        );
        clock.set_millis(2_000);
        shared.pause(Timestamp::from_millis(1_990));
        assert!(!shared.playback().is_playing());
        assert_eq!(
            shared.timestamp_at(MonotonicInstant::from_millis(2_000)),
            None
        );
        shared.stop();
        assert_eq!(shared.playback(), PlaybackClock::new());
    }

    #[test]
    fn knows_no_timestamp_before_playing() {
        let shared = SharedPlaybackClock::system();
        assert_eq!(shared.timestamp_at(shared.now()), None);
        assert!(format!("{shared:?}").starts_with("SharedPlaybackClock"));
    }
}
