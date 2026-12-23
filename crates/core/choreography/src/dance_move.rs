//! Moves, the scoring units that dance segments are split into.

use core::fmt;
use core::time::Duration;

use crate::{DanceSegment, DanceSegments, Timestamp};

/// How long the moves are when a dance segment is split at a fixed pace.
///
/// It lies between [`MoveLength::MIN`] and [`MoveLength::MAX`], both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MoveLength(Duration);

impl MoveLength {
    /// The shortest move length: one sample at the default sampling rate of 10 fps.
    pub const MIN: Self = Self(Duration::from_millis(100));
    /// The longest move length.
    pub const MAX: Self = Self(Duration::from_secs(5));
    /// The default move length: two beats at 120 beats per minute.
    pub const DEFAULT: Self = Self(Duration::from_secs(1));

    /// A move length of `duration`.
    ///
    /// # Errors
    ///
    /// Returns [`MoveLengthError`] when `duration` is shorter than [`MoveLength::MIN`] or
    /// longer than [`MoveLength::MAX`].
    pub fn new(duration: Duration) -> Result<Self, MoveLengthError> {
        if (Self::MIN.0..=Self::MAX.0).contains(&duration) {
            Ok(Self(duration))
        } else {
            Err(MoveLengthError(duration))
        }
    }

    /// The length as a duration.
    #[must_use]
    pub const fn duration(self) -> Duration {
        self.0
    }
}

impl Default for MoveLength {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A move length was outside the allowed range. Holds the rejected duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveLengthError(pub Duration);

impl fmt::Display for MoveLengthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a move length must lie between {:?} and {:?}, got {:?}",
            MoveLength::MIN.0,
            MoveLength::MAX.0,
            self.0
        )
    }
}

impl std::error::Error for MoveLengthError {}

/// A short scoring unit inside a dance segment. It includes its start and excludes its end.
///
/// Moves are only made by splitting a dance segment, so a move always lies inside the one
/// dance segment it belongs to and never lasts zero time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Move {
    segment: DanceSegment,
    start: Timestamp,
    end: Timestamp,
}

impl Move {
    /// The dance segment the move belongs to.
    #[must_use]
    pub const fn segment(self) -> DanceSegment {
        self.segment
    }

    /// Where the move begins on the video timeline. It belongs to the move.
    #[must_use]
    pub const fn start(self) -> Timestamp {
        self.start
    }

    /// Where the move ends on the video timeline. It does not belong to the move.
    #[must_use]
    pub const fn end(self) -> Timestamp {
        self.end
    }

    /// How long the move lasts. Never zero.
    #[must_use]
    pub fn duration(self) -> Duration {
        // Never saturates: a move starts before it ends.
        self.end.offset().saturating_sub(self.start.offset())
    }

    /// Whether `timestamp` falls inside the move: at or after its start, and before its end.
    #[must_use]
    pub fn contains(self, timestamp: Timestamp) -> bool {
        self.start <= timestamp && timestamp < self.end
    }
}

impl DanceSegment {
    /// The moves of this segment, in timeline order, when it is split at a fixed `length`.
    ///
    /// The segment is cut into consecutive moves of `length` from its start. A remainder of at
    /// least half of `length` becomes a shorter last move, while a shorter remainder is added
    /// to the last move. A segment shorter than `length` is a single move. The moves cover the
    /// whole segment without overlapping, and there is always at least one.
    #[must_use]
    pub fn moves(self, length: MoveLength) -> Vec<Move> {
        let length = length.duration();
        let mut moves = Vec::new();
        let mut start = self.start();
        loop {
            let remaining = self.end().offset().saturating_sub(start.offset());
            // When what would be left after a full move is less than half a move, it is added
            // to this move, which becomes the last.
            let end = if remaining < length + length / 2 {
                self.end()
            } else {
                Timestamp::from_offset(start.offset() + length)
            };
            moves.push(Move {
                segment: self,
                start,
                end,
            });
            if end == self.end() {
                return moves;
            }
            start = end;
        }
    }
}

impl DanceSegments {
    /// The moves of every dance segment, in timeline order, when each segment is split at a
    /// fixed `length`. See [`DanceSegment::moves`]. Empty when nothing is danced.
    #[must_use]
    pub fn moves(&self, length: MoveLength) -> Vec<Move> {
        self.as_slice()
            .iter()
            .flat_map(|segment| segment.moves(length))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::video_of_secs;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn segment(start_ms: u64, end_ms: u64) -> DanceSegment {
        DanceSegment::new(at(start_ms), at(end_ms)).unwrap()
    }

    fn length_ms(millis: u64) -> MoveLength {
        MoveLength::new(Duration::from_millis(millis)).unwrap()
    }

    fn bounds(moves: &[Move]) -> Vec<(u64, u64)> {
        moves
            .iter()
            .map(|dance_move| {
                (
                    u64::try_from(dance_move.start().offset().as_millis()).unwrap(),
                    u64::try_from(dance_move.end().offset().as_millis()).unwrap(),
                )
            })
            .collect()
    }

    #[test]
    fn accepts_a_typical_move_length() {
        assert_eq!(
            MoveLength::new(Duration::from_millis(500)).map(MoveLength::duration),
            Ok(Duration::from_millis(500))
        );
    }

    #[test]
    fn accepts_move_lengths_at_both_limits() {
        assert_eq!(
            MoveLength::new(Duration::from_millis(100)),
            Ok(MoveLength::MIN)
        );
        assert_eq!(MoveLength::new(Duration::from_secs(5)), Ok(MoveLength::MAX));
    }

    #[test]
    fn rejects_move_lengths_outside_the_limits() {
        for duration in [
            Duration::ZERO,
            Duration::from_millis(99),
            Duration::from_millis(5_001),
            Duration::MAX,
        ] {
            assert_eq!(MoveLength::new(duration), Err(MoveLengthError(duration)));
        }
    }

    #[test]
    fn defaults_to_one_second_moves() {
        assert_eq!(MoveLength::default().duration(), Duration::from_secs(1));
        assert!(MoveLength::MIN <= MoveLength::DEFAULT && MoveLength::DEFAULT <= MoveLength::MAX);
    }

    #[test]
    fn reports_the_rejected_move_length() {
        assert_eq!(
            MoveLengthError(Duration::ZERO).to_string(),
            "a move length must lie between 100ms and 5s, got 0ns"
        );
    }

    #[test]
    fn splits_a_segment_into_moves_of_the_move_length() {
        let moves = segment(2_000, 5_000).moves(MoveLength::DEFAULT);
        assert_eq!(
            bounds(&moves),
            vec![(2_000, 3_000), (3_000, 4_000), (4_000, 5_000)]
        );
        assert!(
            moves
                .iter()
                .all(|dance_move| dance_move.segment() == segment(2_000, 5_000))
        );
        assert!(
            moves
                .iter()
                .all(|dance_move| dance_move.duration() == Duration::from_secs(1))
        );
    }

    #[test]
    fn keeps_a_remainder_of_half_a_move_as_a_shorter_last_move() {
        let moves = segment(0, 2_500).moves(MoveLength::DEFAULT);
        assert_eq!(
            bounds(&moves),
            vec![(0, 1_000), (1_000, 2_000), (2_000, 2_500)]
        );
    }

    #[test]
    fn adds_a_remainder_under_half_a_move_to_the_last_move() {
        let moves = segment(0, 2_499).moves(MoveLength::DEFAULT);
        assert_eq!(bounds(&moves), vec![(0, 1_000), (1_000, 2_499)]);
    }

    #[test]
    fn makes_a_segment_shorter_than_a_move_a_single_move() {
        let moves = segment(1_000, 1_001).moves(MoveLength::DEFAULT);
        assert_eq!(bounds(&moves), vec![(1_000, 1_001)]);
        assert_eq!(moves[0].duration(), Duration::from_millis(1));
    }

    #[test]
    fn makes_a_segment_of_exactly_one_move_length_a_single_move() {
        let moves = segment(0, 1_000).moves(MoveLength::DEFAULT);
        assert_eq!(bounds(&moves), vec![(0, 1_000)]);
    }

    #[test]
    fn makes_a_segment_under_one_and_a_half_move_lengths_a_single_move() {
        let moves = segment(0, 1_499).moves(MoveLength::DEFAULT);
        assert_eq!(bounds(&moves), vec![(0, 1_499)]);
    }

    #[test]
    fn ends_the_last_move_exactly_at_the_end_of_its_segment() {
        let moves = segment(300, 7_650).moves(length_ms(700));
        let last = moves.last().unwrap();
        assert_eq!(last.end(), at(7_650));
        assert!(last.segment().contains(last.start()));
    }

    #[test]
    fn covers_the_segment_with_contiguous_moves() {
        let whole = segment(123, 9_876);
        let moves = whole.moves(length_ms(333));
        assert_eq!(moves.first().unwrap().start(), whole.start());
        assert_eq!(moves.last().unwrap().end(), whole.end());
        for pair in moves.windows(2) {
            assert_eq!(pair[0].end(), pair[1].start());
        }
        let total: Duration = moves.iter().map(|dance_move| dance_move.duration()).sum();
        assert_eq!(total, whole.duration());
    }

    #[test]
    fn splits_every_segment_and_keeps_each_move_in_its_own_segment() {
        let first = segment(1_000, 3_000);
        let second = segment(5_000, 6_400);
        let segments = DanceSegments::new(video_of_secs(10), vec![first, second]).unwrap();
        let moves = segments.moves(MoveLength::DEFAULT);
        assert_eq!(
            bounds(&moves),
            vec![(1_000, 2_000), (2_000, 3_000), (5_000, 6_400)]
        );
        assert_eq!(moves[1].segment(), first);
        assert_eq!(moves[2].segment(), second);
    }

    #[test]
    fn has_no_moves_when_nothing_is_danced() {
        let segments = DanceSegments::none(video_of_secs(10));
        assert_eq!(segments.moves(MoveLength::DEFAULT), Vec::new());
    }

    #[test]
    fn a_move_includes_its_start_and_excludes_its_end() {
        let dance_move = segment(1_000, 2_000).moves(MoveLength::DEFAULT)[0];
        assert!(dance_move.contains(at(1_000)));
        assert!(dance_move.contains(at(1_999)));
        assert!(!dance_move.contains(at(2_000)));
        assert!(!dance_move.contains(at(999)));
    }
}
