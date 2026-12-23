//! The playback clock: from the monotonic instant of a camera frame to the timestamp of the
//! reference video playing at that instant.

use choreography::Timestamp;

use crate::MonotonicInstant;

/// Tells the timestamp of the reference video that was playing at a monotonic instant.
///
/// The UI owns playback. It reports the playback position when the video starts ([`play`]),
/// seeks ([`seek`]) or pauses ([`pause`]), and regularly while it plays ([`resync`]). Each
/// report pairs a timestamp with the monotonic instant it reached the app, read from the same
/// monotonic clock that stamps camera frames. Between reports the video is assumed to advance
/// in real time.
///
/// Timestamps are known only inside the current **playback span**, from the last play or seek
/// to the next pause, seek or stop: a camera frame taken before a seek, after a pause, or
/// before playback started has no timestamp and is never scored (see `docs/domain.md`).
///
/// [`play`]: Self::play
/// [`seek`]: Self::seek
/// [`pause`]: Self::pause
/// [`resync`]: Self::resync
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PlaybackClock {
    span: Option<PlaybackSpan>,
}

/// One stretch of uninterrupted playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PlaybackSpan {
    /// The last reported playback position...
    anchor_timestamp: Timestamp,
    /// ...and the instant it was reported at.
    anchor_instant: MonotonicInstant,
    /// When the span started: the play or seek that opened it.
    since: MonotonicInstant,
    /// When the span ended: the pause that closed it, if any.
    until: Option<MonotonicInstant>,
}

impl PlaybackClock {
    /// A clock before playback has ever started: no instant has a timestamp.
    #[must_use]
    pub const fn new() -> Self {
        Self { span: None }
    }

    /// The video started or resumed playing from `at`, as reported at `now`. This opens a new
    /// playback span: instants before `now` no longer have a timestamp.
    pub const fn play(&mut self, at: Timestamp, now: MonotonicInstant) {
        self.span = Some(PlaybackSpan {
            anchor_timestamp: at,
            anchor_instant: now,
            since: now,
            until: None,
        });
    }

    /// The video jumped to `at`, as reported at `now`. While playing, this opens a new
    /// playback span, like [`play`](Self::play). While paused or stopped it changes nothing:
    /// the next play opens the span.
    pub const fn seek(&mut self, at: Timestamp, now: MonotonicInstant) {
        if self.is_playing() {
            self.play(at, now);
        }
    }

    /// The video is still playing and is at `at`, as reported at `now`. This corrects the
    /// drift between the video and the monotonic clock without opening a new span. While
    /// paused or stopped it changes nothing.
    pub const fn resync(&mut self, at: Timestamp, now: MonotonicInstant) {
        if let Some(span) = &mut self.span
            && span.until.is_none()
        {
            span.anchor_timestamp = at;
            span.anchor_instant = now;
        }
    }

    /// The video paused at `at`, as reported at `now`. The playback span ends at `now`:
    /// instants before it keep their timestamp, later ones have none. While paused or
    /// stopped it changes nothing.
    pub const fn pause(&mut self, at: Timestamp, now: MonotonicInstant) {
        if let Some(span) = &mut self.span
            && span.until.is_none()
        {
            span.anchor_timestamp = at;
            span.anchor_instant = now;
            span.until = Some(now);
        }
    }

    /// Playback stopped: no instant has a timestamp any more.
    pub const fn stop(&mut self) {
        self.span = None;
    }

    /// Whether the video is playing: a span is open and has not ended.
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        matches!(self.span, Some(PlaybackSpan { until: None, .. }))
    }

    /// The timestamp of the video at `instant`, or `None` when `instant` falls outside the
    /// current playback span.
    ///
    /// Inside the span, the timestamp is the last reported position moved by the time from
    /// its report to `instant`, forwards or backwards. A timestamp moved back before the start
    /// of the video, which only a drift correction can cause, is the start of the video.
    #[must_use]
    pub fn timestamp_at(&self, instant: MonotonicInstant) -> Option<Timestamp> {
        let span = self.span?;
        if instant < span.since || span.until.is_some_and(|until| instant >= until) {
            return None;
        }
        let anchor = span.anchor_timestamp.offset();
        let offset = match instant.checked_duration_since(span.anchor_instant) {
            Some(ahead) => anchor.checked_add(ahead)?,
            None => anchor.saturating_sub(span.anchor_instant.checked_duration_since(instant)?),
        };
        Some(Timestamp::from_offset(offset))
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;

    fn at(millis: u64) -> MonotonicInstant {
        MonotonicInstant::from_millis(millis)
    }

    fn ts(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    /// A clock that started playing the video from 10 s at instant 100 s.
    fn playing() -> PlaybackClock {
        let mut clock = PlaybackClock::new();
        clock.play(ts(10_000), at(100_000));
        clock
    }

    #[test]
    fn maps_an_instant_while_playing_to_the_video_position() {
        let clock = playing();
        assert!(clock.is_playing());
        assert_eq!(clock.timestamp_at(at(100_000)), Some(ts(10_000)));
        assert_eq!(clock.timestamp_at(at(100_040)), Some(ts(10_040)));
        assert_eq!(clock.timestamp_at(at(160_000)), Some(ts(70_000)));
    }

    #[test]
    fn knows_no_timestamp_before_playback_ever_started() {
        let clock = PlaybackClock::new();
        assert!(!clock.is_playing());
        assert_eq!(clock.timestamp_at(at(0)), None);
        assert_eq!(clock.timestamp_at(at(100_000)), None);
        assert_eq!(PlaybackClock::default(), clock);
    }

    #[test]
    fn knows_no_timestamp_for_a_frame_taken_before_playback_started() {
        let clock = playing();
        assert_eq!(clock.timestamp_at(at(99_999)), None);
        assert_eq!(clock.timestamp_at(at(0)), None);
    }

    #[test]
    fn corrects_drift_on_resync_without_losing_earlier_frames() {
        let mut clock = playing();
        // At 101 s the video reports 10.98 s instead of the predicted 11 s: it runs 20 ms late.
        clock.resync(ts(10_980), at(101_000));
        assert!(clock.is_playing());
        assert_eq!(clock.timestamp_at(at(101_500)), Some(ts(11_480)));
        // A frame taken before the resync, still in the span, is moved back from the new report.
        assert_eq!(clock.timestamp_at(at(100_500)), Some(ts(10_480)));
        // The span still starts at the play.
        assert_eq!(clock.timestamp_at(at(99_999)), None);
    }

    #[test]
    fn clamps_to_the_start_of_the_video_when_a_resync_moves_back_before_it() {
        let mut clock = PlaybackClock::new();
        clock.play(ts(0), at(1_000));
        // The video reports only 10 ms after 100 ms of real time: it started late.
        clock.resync(ts(10), at(1_100));
        assert_eq!(clock.timestamp_at(at(1_000)), Some(Timestamp::ZERO));
        assert_eq!(clock.timestamp_at(at(1_095)), Some(ts(5)));
    }

    #[test]
    fn opens_a_new_span_on_a_seek_while_playing() {
        let mut clock = playing();
        clock.seek(ts(60_000), at(105_000));
        assert!(clock.is_playing());
        assert_eq!(clock.timestamp_at(at(105_000)), Some(ts(60_000)));
        assert_eq!(clock.timestamp_at(at(106_000)), Some(ts(61_000)));
        // A frame taken before the seek belongs to the old position and is never scored.
        assert_eq!(clock.timestamp_at(at(104_999)), None);
    }

    #[test]
    fn seeks_back_to_the_start() {
        let mut clock = playing();
        clock.seek(Timestamp::ZERO, at(130_000));
        assert_eq!(clock.timestamp_at(at(130_250)), Some(ts(250)));
    }

    #[test]
    fn keeps_frames_taken_before_a_pause_and_drops_later_ones() {
        let mut clock = playing();
        clock.pause(ts(12_000), at(102_000));
        assert!(!clock.is_playing());
        assert_eq!(clock.timestamp_at(at(101_990)), Some(ts(11_990)));
        // The pause instant itself is outside the span.
        assert_eq!(clock.timestamp_at(at(102_000)), None);
        assert_eq!(clock.timestamp_at(at(150_000)), None);
    }

    #[test]
    fn resumes_with_a_new_span_after_a_pause() {
        let mut clock = playing();
        clock.pause(ts(12_000), at(102_000));
        clock.play(ts(12_000), at(110_000));
        assert!(clock.is_playing());
        assert_eq!(clock.timestamp_at(at(110_500)), Some(ts(12_500)));
        // Frames from the paused stretch and from the old span have no timestamp.
        assert_eq!(clock.timestamp_at(at(105_000)), None);
        assert_eq!(clock.timestamp_at(at(101_000)), None);
    }

    #[test]
    fn ignores_a_resync_or_a_seek_while_paused() {
        let mut clock = playing();
        clock.pause(ts(12_000), at(102_000));
        let paused = clock;
        clock.resync(ts(50_000), at(103_000));
        clock.seek(ts(50_000), at(104_000));
        assert_eq!(clock, paused);
        assert!(!clock.is_playing());
    }

    #[test]
    fn ignores_a_second_pause() {
        let mut clock = playing();
        clock.pause(ts(12_000), at(102_000));
        let paused = clock;
        clock.pause(ts(13_000), at(103_000));
        assert_eq!(clock, paused);
    }

    #[test]
    fn ignores_reports_before_playback_ever_started() {
        let mut clock = PlaybackClock::new();
        clock.resync(ts(1_000), at(1_000));
        clock.seek(ts(1_000), at(1_000));
        clock.pause(ts(1_000), at(1_000));
        assert_eq!(clock, PlaybackClock::new());
    }

    #[test]
    fn forgets_every_timestamp_when_stopped() {
        let mut clock = playing();
        clock.stop();
        assert!(!clock.is_playing());
        assert_eq!(clock.timestamp_at(at(100_500)), None);
        assert_eq!(clock, PlaybackClock::new());
    }

    #[test]
    fn has_an_empty_span_when_paused_at_the_instant_it_started() {
        let mut clock = playing();
        clock.pause(ts(10_000), at(100_000));
        assert_eq!(clock.timestamp_at(at(100_000)), None);
    }

    #[test]
    fn knows_no_timestamp_that_does_not_fit_in_a_duration() {
        let mut clock = PlaybackClock::new();
        clock.play(
            Timestamp::from_offset(Duration::MAX),
            MonotonicInstant::START,
        );
        assert_eq!(
            clock.timestamp_at(MonotonicInstant::START),
            Some(Timestamp::from_offset(Duration::MAX))
        );
        assert_eq!(clock.timestamp_at(at(1)), None);
    }
}
