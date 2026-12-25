//! Dance segments, the parts of a choreography that are scored, and the dance trim that the
//! teacher sets by hand.

use core::fmt;
use core::time::Duration;

use crate::{Timestamp, VideoInfo};

/// A time interval of the choreography in which the reference dancer is visible and dancing.
///
/// It starts before it ends, includes its start and excludes its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DanceSegment {
    start: Timestamp,
    end: Timestamp,
}

impl DanceSegment {
    /// The dance segment from `start`, included, to `end`, excluded.
    ///
    /// # Errors
    ///
    /// Returns [`DanceSegmentError::Empty`] unless `start` comes before `end`.
    pub fn new(start: Timestamp, end: Timestamp) -> Result<Self, DanceSegmentError> {
        if start < end {
            Ok(Self { start, end })
        } else {
            Err(DanceSegmentError::Empty { start, end })
        }
    }

    /// Where the segment begins on the video timeline. It belongs to the segment.
    #[must_use]
    pub const fn start(self) -> Timestamp {
        self.start
    }

    /// Where the segment ends on the video timeline. It does not belong to the segment.
    #[must_use]
    pub const fn end(self) -> Timestamp {
        self.end
    }

    /// How long the segment lasts. Never zero.
    #[must_use]
    pub fn duration(self) -> Duration {
        // Never saturates: a segment starts before it ends.
        self.end.offset().saturating_sub(self.start.offset())
    }

    /// Whether `timestamp` falls inside the segment: at or after its start, and before its end.
    #[must_use]
    pub fn contains(self, timestamp: Timestamp) -> bool {
        self.start <= timestamp && timestamp < self.end
    }
}

/// Why dance segments are not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DanceSegmentError {
    /// A segment did not start before it ended.
    Empty {
        /// Where the segment should have started.
        start: Timestamp,
        /// Where the segment should have ended, at or before its start.
        end: Timestamp,
    },
    /// A segment did not start after the one before it ended.
    Overlapping {
        /// The earlier segment.
        previous: DanceSegment,
        /// The segment that starts at or before the end of the earlier one.
        next: DanceSegment,
    },
    /// A segment ended after the end of the video.
    BeyondVideo {
        /// The segment that runs past the end of the video.
        segment: DanceSegment,
        /// The length of the video.
        duration: Duration,
    },
}

impl fmt::Display for DanceSegmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty { start, end } => write!(
                f,
                "a dance segment must start before it ends, but it runs from {:?} to {:?}",
                start.offset(),
                end.offset()
            ),
            Self::Overlapping { previous, next } => write!(
                f,
                "dance segments must not overlap or touch, but the one from {:?} starts \
                 before the one ending at {:?} is over",
                next.start.offset(),
                previous.end.offset()
            ),
            Self::BeyondVideo { segment, duration } => write!(
                f,
                "a dance segment ending at {:?} runs past the end of the video at {duration:?}",
                segment.end.offset()
            ),
        }
    }
}

impl std::error::Error for DanceSegmentError {}

/// The dance segments of a choreography, in timeline order.
///
/// Invariants, checked on construction:
/// - each segment starts after the previous one ends, so segments neither overlap nor touch;
/// - every segment ends within the video.
///
/// It may hold no segment at all: then nothing in the video is danced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DanceSegments {
    video_duration: Duration,
    segments: Vec<DanceSegment>,
}

impl DanceSegments {
    /// The dance segments `segments` of `video`.
    ///
    /// # Errors
    ///
    /// Returns [`DanceSegmentError::Overlapping`] when a segment does not start after the
    /// previous one ends, and [`DanceSegmentError::BeyondVideo`] when a segment ends after the
    /// end of the video.
    pub fn new(video: VideoInfo, segments: Vec<DanceSegment>) -> Result<Self, DanceSegmentError> {
        let video_duration = video.duration();
        for pair in segments.windows(2) {
            if pair[1].start <= pair[0].end {
                return Err(DanceSegmentError::Overlapping {
                    previous: pair[0],
                    next: pair[1],
                });
            }
        }
        if let Some(&segment) = segments
            .iter()
            .find(|segment| segment.end.offset() > video_duration)
        {
            return Err(DanceSegmentError::BeyondVideo {
                segment,
                duration: video_duration,
            });
        }
        Ok(Self {
            video_duration,
            segments,
        })
    }

    /// No dance segment at all in `video`.
    #[must_use]
    pub const fn none(video: VideoInfo) -> Self {
        Self {
            video_duration: video.duration(),
            segments: Vec::new(),
        }
    }

    /// The segments, in timeline order.
    #[must_use]
    pub fn as_slice(&self) -> &[DanceSegment] {
        &self.segments
    }

    /// How many segments there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Whether nothing in the video is danced.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// The length of the video the segments belong to.
    #[must_use]
    pub const fn video_duration(&self) -> Duration {
        self.video_duration
    }

    /// Whether `timestamp` falls inside a dance segment.
    #[must_use]
    pub fn contains(&self, timestamp: Timestamp) -> bool {
        self.segment_at(timestamp).is_some()
    }

    /// The dance segment that `timestamp` falls inside, if any.
    #[must_use]
    pub fn segment_at(&self, timestamp: Timestamp) -> Option<DanceSegment> {
        let after = self
            .segments
            .partition_point(|segment| segment.start <= timestamp);
        let candidate = *self.segments.get(after.checked_sub(1)?)?;
        candidate.contains(timestamp).then_some(candidate)
    }

    /// How long is danced in total.
    #[must_use]
    pub fn total_duration(&self) -> Duration {
        self.segments.iter().map(|segment| segment.duration()).sum()
    }

    /// The dance segments danced in `self` or in `other`, taken together: segments that
    /// overlap or touch become one. `None` when `other` belongs to a video of another length.
    #[must_use]
    pub fn union(&self, other: &Self) -> Option<Self> {
        if self.video_duration != other.video_duration {
            return None;
        }
        let mut all: Vec<DanceSegment> = self
            .segments
            .iter()
            .chain(&other.segments)
            .copied()
            .collect();
        all.sort_by_key(|segment| segment.start);
        let mut segments: Vec<DanceSegment> = Vec::with_capacity(all.len());
        for segment in all {
            match segments.last_mut() {
                Some(last) if segment.start <= last.end => last.end = last.end.max(segment.end),
                _ => segments.push(segment),
            }
        }
        Some(Self {
            video_duration: self.video_duration,
            segments,
        })
    }

    /// The dance segments inside the teacher's `trim`, as detected: a dancer's own dancing
    /// there.
    ///
    /// Segments that end at or before the trim's start, or begin at or after its end, are
    /// dropped, and a segment that lies partly outside the trim is cut at its bound. The
    /// remaining segments keep their detected starts and ends otherwise: a dancer who enters
    /// after the trim's start still begins then, and one who leaves before its end still stops
    /// then. When no segment remains, there is none: the dancer does not dance inside the trim.
    /// Without a trim, the segments stay as they are.
    ///
    /// # Errors
    ///
    /// Returns [`DanceTrimError::BeyondVideo`] when the trim starts at or after the end of the
    /// video, or ends after it.
    pub fn inside(&self, trim: DanceTrim) -> Result<Self, DanceTrimError> {
        let (start, end) = self.trim_bounds(trim)?;
        let segments = self
            .segments
            .iter()
            .filter(|segment| segment.end > start && segment.start < end)
            .map(|segment| DanceSegment {
                start: segment.start.max(start),
                end: segment.end.min(end),
            })
            .collect();
        Ok(Self {
            video_duration: self.video_duration,
            segments,
        })
    }

    /// The dance segments once the teacher's `trim` overrides the start and end of dancing:
    /// those [`inside`](Self::inside) it, the first one beginning exactly at the trim's start,
    /// even when it was detected later, and the last one ending exactly at its end; or, when
    /// none is inside, the whole trim as one segment, from its start, or the start of the
    /// video, to its end, or the end of the video. The teacher's trim then says where dancing
    /// is, over detection. A trim without a start or an end leaves that side as detected, and
    /// without a trim, nothing detected stays nothing.
    ///
    /// # Errors
    ///
    /// Returns [`DanceTrimError::BeyondVideo`] when the trim starts at or after the end of the
    /// video, or ends after it.
    pub fn trimmed(&self, trim: DanceTrim) -> Result<Self, DanceTrimError> {
        let inside = self.inside(trim)?;
        if trim == DanceTrim::NONE {
            return Ok(inside);
        }
        let segments = if inside.is_empty() {
            let (start, end) = self.trim_bounds(trim)?;
            vec![DanceSegment { start, end }]
        } else {
            inside.segments
        };
        Ok(self.stretched_to(trim, segments))
    }

    /// Where `trim` starts and ends in the video: its start, or the start of the video, and its
    /// end, or the end of the video.
    fn trim_bounds(&self, trim: DanceTrim) -> Result<(Timestamp, Timestamp), DanceTrimError> {
        let video_end = Timestamp::from_offset(self.video_duration);
        let start = trim.start.unwrap_or(Timestamp::ZERO);
        let end = trim.end.unwrap_or(video_end);
        if start >= video_end || end > video_end {
            return Err(DanceTrimError::BeyondVideo {
                trim,
                duration: self.video_duration,
            });
        }
        Ok((start, end))
    }

    /// `segments`, in timeline order and inside `trim`, the first one beginning at the trim's
    /// start and the last one ending at its end, when the trim has them.
    fn stretched_to(&self, trim: DanceTrim, mut segments: Vec<DanceSegment>) -> Self {
        if let (Some(trim_start), Some(first)) = (trim.start, segments.first_mut()) {
            first.start = trim_start;
        }
        if let (Some(trim_end), Some(last)) = (trim.end, segments.last_mut()) {
            last.end = trim_end;
        }
        Self {
            video_duration: self.video_duration,
            segments,
        }
    }
}

/// The start and end of dancing as the teacher sets them by hand. Both are optional.
///
/// Its start, or the start of the video when it has none, comes before its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DanceTrim {
    start: Option<Timestamp>,
    end: Option<Timestamp>,
}

impl DanceTrim {
    /// No trim: dance segment detection decides alone.
    pub const NONE: Self = Self {
        start: None,
        end: None,
    };

    /// A trim from `start` to `end`, either of which may be left to dance segment detection.
    ///
    /// # Errors
    ///
    /// Returns [`DanceTrimError::EndNotAfterStart`] when `end` is given and does not come after
    /// `start`, or after the start of the video when `start` is not given.
    pub fn new(start: Option<Timestamp>, end: Option<Timestamp>) -> Result<Self, DanceTrimError> {
        if let Some(end) = end {
            let start = start.unwrap_or(Timestamp::ZERO);
            if end <= start {
                return Err(DanceTrimError::EndNotAfterStart { start, end });
            }
        }
        Ok(Self { start, end })
    }

    /// Where the teacher says dancing begins, if they said so.
    #[must_use]
    pub const fn start(self) -> Option<Timestamp> {
        self.start
    }

    /// Where the teacher says dancing ends, if they said so.
    #[must_use]
    pub const fn end(self) -> Option<Timestamp> {
        self.end
    }
}

/// Why a dance trim cannot be made or applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DanceTrimError {
    /// The end did not come after the start.
    EndNotAfterStart {
        /// The start of the trim, or the start of the video when the trim has none.
        start: Timestamp,
        /// The end of the trim.
        end: Timestamp,
    },
    /// The trim started at or after the end of the video, or ended after it.
    BeyondVideo {
        /// The trim that does not fit the video.
        trim: DanceTrim,
        /// The length of the video.
        duration: Duration,
    },
}

impl fmt::Display for DanceTrimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EndNotAfterStart { start, end } => write!(
                f,
                "dancing must end after it starts, but it would run from {:?} to {:?}",
                start.offset(),
                end.offset()
            ),
            Self::BeyondVideo { trim, duration } => {
                write!(f, "the dance trim (")?;
                match trim.start {
                    Some(start) => write!(f, "from {:?}", start.offset())?,
                    None => write!(f, "from the start")?,
                }
                match trim.end {
                    Some(end) => write!(f, " to {:?}", end.offset())?,
                    None => write!(f, " to the end")?,
                }
                write!(f, ") does not fit a video of {duration:?}")
            }
        }
    }
}

impl std::error::Error for DanceTrimError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::video_of_secs;

    fn secs(seconds: u64) -> Timestamp {
        Timestamp::from_offset(Duration::from_secs(seconds))
    }

    fn segment(start: u64, end: u64) -> DanceSegment {
        DanceSegment::new(secs(start), secs(end)).unwrap()
    }

    fn segments(video_secs: u64, spans: &[(u64, u64)]) -> DanceSegments {
        DanceSegments::new(
            video_of_secs(video_secs),
            spans
                .iter()
                .map(|&(start, end)| segment(start, end))
                .collect(),
        )
        .unwrap()
    }

    fn spans(segments: &DanceSegments) -> Vec<(u64, u64)> {
        segments
            .as_slice()
            .iter()
            .map(|segment| {
                (
                    segment.start().offset().as_secs(),
                    segment.end().offset().as_secs(),
                )
            })
            .collect()
    }

    fn trim(start: Option<u64>, end: Option<u64>) -> DanceTrim {
        DanceTrim::new(start.map(secs), end.map(secs)).unwrap()
    }

    #[test]
    fn takes_the_segments_of_two_dancers_together() {
        let first = segments(60, &[(5, 20), (30, 40)]);
        let second = segments(60, &[(10, 25), (45, 50)]);
        let union = first.union(&second).unwrap();
        assert_eq!(spans(&union), [(5, 25), (30, 40), (45, 50)]);
        assert_eq!(union.video_duration(), Duration::from_secs(60));
        assert_eq!(second.union(&first), Some(union), "in either order");
    }

    #[test]
    fn segments_that_touch_or_lie_inside_others_become_one() {
        let first = segments(60, &[(5, 20)]);
        let touching = segments(60, &[(8, 12), (20, 30)]);
        assert_eq!(spans(&first.union(&touching).unwrap()), [(5, 30)]);
        assert_eq!(
            first.union(&first),
            Some(first.clone()),
            "the same segments"
        );
    }

    #[test]
    fn the_union_with_no_segment_changes_nothing() {
        let first = segments(60, &[(5, 20)]);
        let none = DanceSegments::none(video_of_secs(60));
        assert_eq!(first.union(&none), Some(first.clone()));
        assert_eq!(none.union(&first), Some(first));
        assert!(none.union(&none).unwrap().is_empty());
    }

    #[test]
    fn refuses_to_take_together_segments_of_another_video() {
        let first = segments(60, &[(5, 20)]);
        let other = segments(90, &[(5, 20)]);
        assert_eq!(first.union(&other), None);
    }

    #[test]
    fn a_segment_knows_its_bounds_and_duration() {
        let segment = segment(5, 65);
        assert_eq!(segment.start(), secs(5));
        assert_eq!(segment.end(), secs(65));
        assert_eq!(segment.duration(), Duration::from_secs(60));
    }

    #[test]
    fn a_segment_includes_its_start_and_excludes_its_end() {
        let segment = segment(5, 10);
        assert!(segment.contains(secs(5)));
        assert!(segment.contains(Timestamp::from_millis(9999)));
        assert!(!segment.contains(secs(10)));
        assert!(!segment.contains(Timestamp::from_millis(4999)));
    }

    #[test]
    fn a_segment_may_last_a_single_nanosecond() {
        let start = secs(1);
        let end = Timestamp::from_offset(Duration::from_nanos(1_000_000_001));
        let segment = DanceSegment::new(start, end).unwrap();
        assert_eq!(segment.duration(), Duration::from_nanos(1));
        assert!(segment.contains(start));
    }

    #[test]
    fn rejects_a_segment_that_does_not_start_before_it_ends() {
        for (start, end) in [(5, 5), (6, 5)] {
            assert_eq!(
                DanceSegment::new(secs(start), secs(end)),
                Err(DanceSegmentError::Empty {
                    start: secs(start),
                    end: secs(end)
                })
            );
        }
    }

    #[test]
    fn keeps_separate_segments_in_order() {
        let segments = segments(60, &[(5, 20), (25, 60)]);
        assert_eq!(spans(&segments), vec![(5, 20), (25, 60)]);
        assert_eq!(segments.len(), 2);
        assert!(!segments.is_empty());
        assert_eq!(segments.video_duration(), Duration::from_secs(60));
        assert_eq!(segments.total_duration(), Duration::from_secs(50));
    }

    #[test]
    fn may_hold_no_segment() {
        let none = DanceSegments::none(video_of_secs(60));
        assert!(none.is_empty());
        assert_eq!(none.len(), 0);
        assert_eq!(none.total_duration(), Duration::ZERO);
        assert!(!none.contains(secs(30)));
        assert_eq!(
            DanceSegments::new(video_of_secs(60), Vec::new()).unwrap(),
            none
        );
    }

    #[test]
    fn rejects_overlapping_or_touching_segments() {
        for (first, second) in [((0, 10), (5, 20)), ((0, 10), (10, 20)), ((10, 20), (0, 5))] {
            let result = DanceSegments::new(
                video_of_secs(60),
                vec![segment(first.0, first.1), segment(second.0, second.1)],
            );
            assert_eq!(
                result,
                Err(DanceSegmentError::Overlapping {
                    previous: segment(first.0, first.1),
                    next: segment(second.0, second.1)
                })
            );
        }
    }

    #[test]
    fn accepts_a_segment_ending_exactly_at_the_end_of_the_video() {
        assert_eq!(spans(&segments(60, &[(0, 60)])), vec![(0, 60)]);
    }

    #[test]
    fn rejects_a_segment_past_the_end_of_the_video() {
        assert_eq!(
            DanceSegments::new(video_of_secs(60), vec![segment(50, 61)]),
            Err(DanceSegmentError::BeyondVideo {
                segment: segment(50, 61),
                duration: Duration::from_secs(60)
            })
        );
    }

    #[test]
    fn finds_the_segment_a_timestamp_falls_inside() {
        let segments = segments(60, &[(5, 20), (25, 40)]);
        assert_eq!(segments.segment_at(secs(5)), Some(segment(5, 20)));
        assert_eq!(segments.segment_at(secs(30)), Some(segment(25, 40)));
        assert!(segments.contains(secs(39)));
    }

    #[test]
    fn finds_no_segment_before_between_or_after_them() {
        let segments = segments(60, &[(5, 20), (25, 40)]);
        for outside in [0, 4, 20, 22, 40, 60] {
            assert_eq!(segments.segment_at(secs(outside)), None, "at {outside} s");
            assert!(!segments.contains(secs(outside)));
        }
    }

    #[test]
    fn trimming_moves_the_start_and_end_of_dancing() {
        let detected = segments(120, &[(10, 50), (60, 100)]);
        let trimmed = detected.trimmed(trim(Some(5), Some(110))).unwrap();
        assert_eq!(spans(&trimmed), vec![(5, 50), (60, 110)]);
        let trimmed = detected.trimmed(trim(Some(20), Some(80))).unwrap();
        assert_eq!(spans(&trimmed), vec![(20, 50), (60, 80)]);
    }

    #[test]
    fn trimming_drops_segments_outside_the_trim() {
        let detected = segments(120, &[(0, 8), (10, 50), (60, 100), (110, 120)]);
        let trimmed = detected.trimmed(trim(Some(8), Some(110))).unwrap();
        assert_eq!(spans(&trimmed), vec![(8, 50), (60, 110)]);
    }

    #[test]
    fn trimming_only_one_side_keeps_the_other_as_detected() {
        let detected = segments(120, &[(10, 50), (60, 100)]);
        assert_eq!(
            spans(&detected.trimmed(trim(Some(30), None)).unwrap()),
            vec![(30, 50), (60, 100)]
        );
        assert_eq!(
            spans(&detected.trimmed(trim(None, Some(55))).unwrap()),
            vec![(10, 55)]
        );
    }

    #[test]
    fn trimming_with_nothing_detected_makes_the_trim_one_segment() {
        let nothing = DanceSegments::none(video_of_secs(120));
        assert_eq!(
            spans(&nothing.trimmed(trim(Some(10), Some(100))).unwrap()),
            vec![(10, 100)]
        );
        assert_eq!(
            spans(&nothing.trimmed(trim(Some(10), None)).unwrap()),
            vec![(10, 120)]
        );
        assert_eq!(
            spans(&nothing.trimmed(trim(None, Some(100))).unwrap()),
            vec![(0, 100)]
        );
    }

    #[test]
    fn trimming_away_every_detected_segment_makes_the_trim_one_segment() {
        let detected = segments(120, &[(10, 20)]);
        assert_eq!(
            spans(&detected.trimmed(trim(Some(30), Some(90))).unwrap()),
            vec![(30, 90)]
        );
    }

    #[test]
    fn keeps_only_the_segments_inside_the_trim_as_detected() {
        let detected = segments(120, &[(0, 8), (10, 50), (60, 100), (110, 120)]);
        assert_eq!(
            spans(&detected.inside(trim(Some(8), Some(110))).unwrap()),
            vec![(10, 50), (60, 100)]
        );
        assert_eq!(
            spans(&detected.inside(trim(Some(70), None)).unwrap()),
            vec![(70, 100), (110, 120)]
        );
    }

    #[test]
    fn finds_nothing_inside_a_trim_where_nothing_is_danced() {
        let detected = segments(120, &[(10, 20), (90, 100)]);
        assert!(
            detected
                .inside(trim(Some(30), Some(90)))
                .unwrap()
                .is_empty()
        );
        let nothing = DanceSegments::none(video_of_secs(120));
        assert!(
            nothing
                .inside(trim(Some(10), Some(100)))
                .unwrap()
                .is_empty()
        );
        assert!(nothing.inside(DanceTrim::NONE).unwrap().is_empty());
    }

    #[test]
    fn a_segment_touching_the_trim_from_outside_is_not_inside_it() {
        let detected = segments(120, &[(10, 30), (60, 80)]);
        // The first ends where the trim starts, the second starts where it ends.
        assert!(
            detected
                .inside(trim(Some(30), Some(60)))
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            spans(&detected.trimmed(trim(Some(30), Some(60))).unwrap()),
            vec![(30, 60)],
            "trimmed falls back to the whole trim"
        );
    }

    #[test]
    fn a_segment_partly_inside_the_trim_is_inside_it() {
        let detected = segments(120, &[(10, 31), (59, 80)]);
        assert_eq!(
            spans(&detected.inside(trim(Some(30), Some(60))).unwrap()),
            vec![(30, 31), (59, 60)]
        );
        let across = segments(120, &[(10, 80)]);
        assert_eq!(
            spans(&across.inside(trim(Some(30), Some(60))).unwrap()),
            vec![(30, 60)],
            "a segment across the whole trim is cut at both bounds"
        );
    }

    #[test]
    fn a_dancer_entering_late_or_leaving_early_dances_inside_the_trim_only_as_detected() {
        // Enters 20 s after the trim's start and leaves 10 s before its end.
        let detected = segments(120, &[(40, 60), (70, 100)]);
        assert_eq!(
            spans(&detected.inside(trim(Some(20), Some(110))).unwrap()),
            vec![(40, 60), (70, 100)]
        );
        // The dance trim alone stretches them to its bounds.
        assert_eq!(
            spans(&detected.trimmed(trim(Some(20), Some(110))).unwrap()),
            vec![(20, 60), (70, 110)]
        );
    }

    #[test]
    fn a_segment_touching_the_trim_from_inside_keeps_its_bounds() {
        let detected = segments(120, &[(30, 40), (50, 60)]);
        assert_eq!(
            spans(&detected.inside(trim(Some(30), Some(60))).unwrap()),
            vec![(30, 40), (50, 60)]
        );
        let exact = segments(120, &[(30, 60)]);
        assert_eq!(exact.inside(trim(Some(30), Some(60))).unwrap(), exact);
    }

    #[test]
    fn no_trim_leaves_the_segments_inside_it_unchanged() {
        let detected = segments(120, &[(10, 50), (60, 100)]);
        assert_eq!(detected.inside(DanceTrim::NONE).unwrap(), detected);
    }

    #[test]
    fn refuses_to_look_inside_a_trim_that_does_not_fit_the_video() {
        let nothing = DanceSegments::none(video_of_secs(120));
        let bad = trim(Some(120), None);
        assert_eq!(
            nothing.inside(bad),
            Err(DanceTrimError::BeyondVideo {
                trim: bad,
                duration: Duration::from_secs(120)
            })
        );
    }

    #[test]
    fn no_trim_leaves_the_segments_unchanged() {
        let detected = segments(120, &[(10, 50), (60, 100)]);
        assert_eq!(detected.trimmed(DanceTrim::NONE).unwrap(), detected);
        assert_eq!(DanceTrim::default(), DanceTrim::NONE);
        let nothing = DanceSegments::none(video_of_secs(120));
        assert_eq!(nothing.trimmed(DanceTrim::NONE).unwrap(), nothing);
    }

    #[test]
    fn trimming_may_span_the_whole_video() {
        let detected = segments(120, &[(10, 50)]);
        assert_eq!(
            spans(&detected.trimmed(trim(Some(0), Some(120))).unwrap()),
            vec![(0, 120)]
        );
    }

    #[test]
    fn rejects_a_trim_that_does_not_fit_the_video() {
        let detected = segments(120, &[(10, 50)]);
        for bad in [
            trim(Some(120), None),
            trim(Some(130), None),
            trim(None, Some(121)),
        ] {
            assert_eq!(
                detected.trimmed(bad),
                Err(DanceTrimError::BeyondVideo {
                    trim: bad,
                    duration: Duration::from_secs(120)
                })
            );
        }
    }

    #[test]
    fn a_trim_knows_its_bounds() {
        let trim = trim(Some(5), Some(65));
        assert_eq!(trim.start(), Some(secs(5)));
        assert_eq!(trim.end(), Some(secs(65)));
        assert_eq!(DanceTrim::NONE.start(), None);
        assert_eq!(DanceTrim::NONE.end(), None);
    }

    #[test]
    fn rejects_a_trim_that_does_not_end_after_it_starts() {
        assert_eq!(
            DanceTrim::new(Some(secs(10)), Some(secs(10))),
            Err(DanceTrimError::EndNotAfterStart {
                start: secs(10),
                end: secs(10)
            })
        );
        assert_eq!(
            DanceTrim::new(Some(secs(10)), Some(secs(5))),
            Err(DanceTrimError::EndNotAfterStart {
                start: secs(10),
                end: secs(5)
            })
        );
        assert_eq!(
            DanceTrim::new(None, Some(Timestamp::ZERO)),
            Err(DanceTrimError::EndNotAfterStart {
                start: Timestamp::ZERO,
                end: Timestamp::ZERO
            })
        );
    }

    #[test]
    fn accepts_a_trim_with_only_a_start_anywhere() {
        assert!(DanceTrim::new(Some(Timestamp::ZERO), None).is_ok());
        assert!(DanceTrim::new(Some(secs(10_000)), None).is_ok());
    }

    #[test]
    fn explains_each_segment_failure() {
        assert_eq!(
            DanceSegmentError::Empty {
                start: secs(6),
                end: secs(5)
            }
            .to_string(),
            "a dance segment must start before it ends, but it runs from 6s to 5s"
        );
        assert_eq!(
            DanceSegmentError::Overlapping {
                previous: segment(0, 10),
                next: segment(5, 20)
            }
            .to_string(),
            "dance segments must not overlap or touch, but the one from 5s starts before the \
             one ending at 10s is over"
        );
        assert_eq!(
            DanceSegmentError::BeyondVideo {
                segment: segment(50, 61),
                duration: Duration::from_secs(60)
            }
            .to_string(),
            "a dance segment ending at 61s runs past the end of the video at 60s"
        );
    }

    #[test]
    fn explains_each_trim_failure() {
        assert_eq!(
            DanceTrimError::EndNotAfterStart {
                start: secs(10),
                end: secs(5)
            }
            .to_string(),
            "dancing must end after it starts, but it would run from 10s to 5s"
        );
        let duration = Duration::from_secs(120);
        assert_eq!(
            DanceTrimError::BeyondVideo {
                trim: trim(Some(130), None),
                duration
            }
            .to_string(),
            "the dance trim (from 130s to the end) does not fit a video of 120s"
        );
        assert_eq!(
            DanceTrimError::BeyondVideo {
                trim: trim(None, Some(121)),
                duration
            }
            .to_string(),
            "the dance trim (from the start to 121s) does not fit a video of 120s"
        );
    }

    #[test]
    fn errors_are_standard_errors_without_a_source() {
        let segment_error: &dyn std::error::Error = &DanceSegmentError::Empty {
            start: secs(1),
            end: secs(1),
        };
        assert!(segment_error.source().is_none());
        let trim_error: &dyn std::error::Error = &DanceTrimError::EndNotAfterStart {
            start: secs(1),
            end: secs(1),
        };
        assert!(trim_error.source().is_none());
    }
}
