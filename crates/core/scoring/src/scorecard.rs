//! Scores, streaks and the scorecard that keeps them for a player.

use core::fmt;

use choreography::{Move, Timestamp};

use crate::{Judgement, MoveOutcome};

/// The points a player has accumulated in a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Score(u32);

impl Score {
    /// No points.
    pub const ZERO: Self = Self(0);

    /// The points.
    #[must_use]
    pub const fn points(self) -> u32 {
        self.0
    }

    /// The score once the points of `judgement` are added. It saturates instead of
    /// overflowing.
    #[must_use]
    pub const fn plus(self, judgement: Judgement) -> Self {
        Self(self.0.saturating_add(judgement.points()))
    }
}

/// The number of consecutive moves judged GOOD or better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Streak(u32);

impl Streak {
    /// No move in a row.
    pub const ZERO: Self = Self(0);

    /// How many moves in a row were judged GOOD or better.
    #[must_use]
    pub const fn moves(self) -> u32 {
        self.0
    }

    /// The streak after a move judged `judgement`: one longer when it is GOOD or better, and
    /// broken otherwise. It saturates instead of overflowing.
    #[must_use]
    pub const fn after(self, judgement: Judgement) -> Self {
        if judgement.extends_streak() {
            Self(self.0.saturating_add(1))
        } else {
            Self::ZERO
        }
    }
}

/// A player's score, current streak and best streak in a round, and how many of its moves were
/// judged and how many unseen.
///
/// Moves are recorded in timeline order, each at most once: a move must start at or after the
/// end of the last recorded one. An unseen move is recorded without points, and leaves the
/// streak as it is; a skipped move is simply not recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Scorecard {
    score: Score,
    streak: Streak,
    best_streak: Streak,
    judged_moves: u32,
    unseen_moves: u32,
    judged_until: Option<Timestamp>,
}

impl Scorecard {
    /// The scorecard at the start of a round: no points and no streak.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            score: Score::ZERO,
            streak: Streak::ZERO,
            best_streak: Streak::ZERO,
            judged_moves: 0,
            unseen_moves: 0,
            judged_until: None,
        }
    }

    /// The points accumulated so far.
    #[must_use]
    pub const fn score(&self) -> Score {
        self.score
    }

    /// The current streak.
    #[must_use]
    pub const fn streak(&self) -> Streak {
        self.streak
    }

    /// The longest streak so far.
    #[must_use]
    pub const fn best_streak(&self) -> Streak {
        self.best_streak
    }

    /// How many moves were judged: the moves the camera saw the player in.
    #[must_use]
    pub const fn judged_moves(&self) -> u32 {
        self.judged_moves
    }

    /// How many moves were unseen: the moves the camera did not see the player in at all.
    #[must_use]
    pub const fn unseen_moves(&self) -> u32 {
        self.unseen_moves
    }

    /// Whether the player is absent: no move was judged, and at least one was unseen.
    #[must_use]
    pub const fn is_absent(&self) -> bool {
        self.judged_moves == 0 && self.unseen_moves > 0
    }

    /// The end of the last recorded move, if any.
    #[must_use]
    pub const fn judged_until(&self) -> Option<Timestamp> {
        self.judged_until
    }

    /// The scorecard once `dance_move`, judged `judgement`, is recorded.
    ///
    /// # Errors
    ///
    /// Returns [`MoveAlreadyJudged`] when `dance_move` starts before the end of the last
    /// recorded move: it was already judged, or comes before one that was.
    pub fn record(self, dance_move: Move, judgement: Judgement) -> Result<Self, MoveAlreadyJudged> {
        self.check_order(dance_move)?;
        let streak = self.streak.after(judgement);
        Ok(Self {
            score: self.score.plus(judgement),
            streak,
            best_streak: self.best_streak.max(streak),
            judged_moves: self.judged_moves.saturating_add(1),
            unseen_moves: self.unseen_moves,
            judged_until: Some(dance_move.end()),
        })
    }

    /// The scorecard once `dance_move`, unseen, is recorded: no points, the streak as it is.
    ///
    /// # Errors
    ///
    /// Returns [`MoveAlreadyJudged`] when `dance_move` starts before the end of the last
    /// recorded move.
    pub fn record_unseen(self, dance_move: Move) -> Result<Self, MoveAlreadyJudged> {
        self.check_order(dance_move)?;
        Ok(Self {
            unseen_moves: self.unseen_moves.saturating_add(1),
            judged_until: Some(dance_move.end()),
            ..self
        })
    }

    /// The scorecard once `dance_move`, which ended as `outcome`, is recorded.
    ///
    /// # Errors
    ///
    /// Returns [`MoveAlreadyJudged`] when `dance_move` starts before the end of the last
    /// recorded move.
    pub fn record_outcome(
        self,
        dance_move: Move,
        outcome: MoveOutcome,
    ) -> Result<Self, MoveAlreadyJudged> {
        match outcome {
            MoveOutcome::Judged(judgement) => self.record(dance_move, judgement),
            MoveOutcome::Unseen => self.record_unseen(dance_move),
        }
    }

    /// Rejects `dance_move` when it starts before the end of the last recorded move.
    fn check_order(&self, dance_move: Move) -> Result<(), MoveAlreadyJudged> {
        if let Some(judged_until) = self.judged_until
            && dance_move.start() < judged_until
        {
            return Err(MoveAlreadyJudged {
                dance_move,
                judged_until,
            });
        }
        Ok(())
    }
}

/// A move was recorded on a scorecard that had already recorded it, or a later move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveAlreadyJudged {
    /// The rejected move.
    pub dance_move: Move,
    /// The end of the last recorded move.
    pub judged_until: Timestamp,
}

impl fmt::Display for MoveAlreadyJudged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the move starting at {:?} was already judged: moves are judged once, in timeline \
             order, and judging has reached {:?}",
            self.dance_move.start().offset(),
            self.judged_until.offset()
        )
    }
}

impl std::error::Error for MoveAlreadyJudged {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{at, moves};

    fn record_all(judgements: &[Judgement]) -> Scorecard {
        let count = u64::try_from(judgements.len()).unwrap();
        moves(0, count * 1_000, 1_000)
            .into_iter()
            .zip(judgements)
            .try_fold(Scorecard::new(), |card, (dance_move, &judgement)| {
                card.record(dance_move, judgement)
            })
            .unwrap()
    }

    #[test]
    fn adds_the_points_of_a_judgement_to_the_score() {
        assert_eq!(Score::ZERO.plus(Judgement::Perfect).points(), 100);
        assert_eq!(
            Score::ZERO
                .plus(Judgement::Good)
                .plus(Judgement::Ok)
                .points(),
            110
        );
        assert_eq!(Score::ZERO.plus(Judgement::Miss), Score::ZERO);
    }

    #[test]
    fn saturates_the_score_instead_of_overflowing() {
        let full = Score(u32::MAX - 1);
        assert_eq!(full.plus(Judgement::Perfect).points(), u32::MAX);
    }

    #[test]
    fn extends_the_streak_on_good_or_better() {
        let streak = Streak::ZERO
            .after(Judgement::Perfect)
            .after(Judgement::Good);
        assert_eq!(streak.moves(), 2);
    }

    #[test]
    fn breaks_the_streak_on_ok_or_miss() {
        let streak = Streak::ZERO.after(Judgement::Perfect);
        assert_eq!(streak.after(Judgement::Ok), Streak::ZERO);
        assert_eq!(streak.after(Judgement::Miss), Streak::ZERO);
        assert_eq!(Streak::ZERO.after(Judgement::Miss), Streak::ZERO);
    }

    #[test]
    fn saturates_the_streak_instead_of_overflowing() {
        assert_eq!(Streak(u32::MAX).after(Judgement::Good).moves(), u32::MAX);
    }

    #[test]
    fn starts_a_round_with_nothing() {
        let card = Scorecard::new();
        assert_eq!(card, Scorecard::default());
        assert_eq!(card.score(), Score::ZERO);
        assert_eq!(card.streak(), Streak::ZERO);
        assert_eq!(card.best_streak(), Streak::ZERO);
        assert_eq!(card.judged_until(), None);
        assert_eq!(card.judged_moves(), 0);
        assert_eq!(card.unseen_moves(), 0);
        assert!(!card.is_absent());
    }

    #[test]
    fn counts_judged_and_unseen_moves() {
        let split = moves(0, 3_000, 1_000);
        let card = Scorecard::new()
            .record(split[0], Judgement::Miss)
            .and_then(|card| card.record_unseen(split[1]))
            .and_then(|card| card.record(split[2], Judgement::Good))
            .unwrap();
        assert_eq!(card.judged_moves(), 2);
        assert_eq!(card.unseen_moves(), 1);
        assert!(!card.is_absent());
    }

    #[test]
    fn records_an_unseen_move_without_points_and_keeping_the_streak() {
        let split = moves(0, 3_000, 1_000);
        let card = Scorecard::new()
            .record(split[0], Judgement::Perfect)
            .and_then(|card| card.record_unseen(split[1]))
            .unwrap();
        assert_eq!(card.score().points(), 100);
        assert_eq!(card.streak().moves(), 1);
        assert_eq!(card.judged_until(), Some(at(2_000)));
        // The player comes back: the streak goes on.
        let back = card.record(split[2], Judgement::Good).unwrap();
        assert_eq!(back.streak().moves(), 2);
        assert_eq!(back.best_streak().moves(), 2);
    }

    #[test]
    fn is_absent_with_unseen_moves_only() {
        let split = moves(0, 2_000, 1_000);
        let card = Scorecard::new()
            .record_unseen(split[0])
            .and_then(|card| card.record_unseen(split[1]))
            .unwrap();
        assert!(card.is_absent());
        assert_eq!(card.score(), Score::ZERO);
        assert!(
            !card
                .record(moves(2_000, 3_000, 1_000)[0], Judgement::Miss)
                .unwrap()
                .is_absent()
        );
    }

    #[test]
    fn rejects_an_unseen_move_already_recorded() {
        let dance_move = moves(0, 1_000, 1_000)[0];
        let card = Scorecard::new().record_unseen(dance_move).unwrap();
        assert_eq!(
            card.record_unseen(dance_move),
            Err(MoveAlreadyJudged {
                dance_move,
                judged_until: at(1_000),
            })
        );
        assert!(card.record(dance_move, Judgement::Good).is_err());
    }

    #[test]
    fn records_either_outcome() {
        let split = moves(0, 2_000, 1_000);
        let card = Scorecard::new()
            .record_outcome(split[0], MoveOutcome::Judged(Judgement::Ok))
            .and_then(|card| card.record_outcome(split[1], MoveOutcome::Unseen))
            .unwrap();
        assert_eq!(card.score().points(), 40);
        assert_eq!((card.judged_moves(), card.unseen_moves()), (1, 1));
    }

    #[test]
    fn records_a_judged_move() {
        let dance_move = moves(0, 1_000, 1_000)[0];
        let card = Scorecard::new()
            .record(dance_move, Judgement::Good)
            .unwrap();
        assert_eq!(card.score().points(), 70);
        assert_eq!(card.streak().moves(), 1);
        assert_eq!(card.best_streak().moves(), 1);
        assert_eq!(card.judged_until(), Some(at(1_000)));
    }

    #[test]
    fn keeps_the_best_streak_after_it_breaks() {
        use Judgement::{Good, Miss, Ok, Perfect};
        let card = record_all(&[Perfect, Good, Perfect, Ok, Good, Miss]);
        assert_eq!(card.score().points(), 100 + 70 + 100 + 40 + 70);
        assert_eq!(card.streak(), Streak::ZERO);
        assert_eq!(card.best_streak().moves(), 3);
    }

    #[test]
    fn keeps_a_streak_across_dance_segments() {
        let first = moves(0, 1_000, 1_000)[0];
        let second = moves(5_000, 6_000, 1_000)[0];
        let card = Scorecard::new()
            .record(first, Judgement::Perfect)
            .and_then(|card| card.record(second, Judgement::Perfect))
            .unwrap();
        assert_eq!(card.streak().moves(), 2);
    }

    #[test]
    fn rejects_a_move_judged_twice() {
        let dance_move = moves(0, 1_000, 1_000)[0];
        let card = Scorecard::new()
            .record(dance_move, Judgement::Good)
            .unwrap();
        assert_eq!(
            card.record(dance_move, Judgement::Perfect),
            Err(MoveAlreadyJudged {
                dance_move,
                judged_until: at(1_000),
            })
        );
    }

    #[test]
    fn rejects_an_earlier_move_after_a_later_one() {
        let split = moves(0, 2_000, 1_000);
        let card = Scorecard::new().record(split[1], Judgement::Good).unwrap();
        assert!(card.record(split[0], Judgement::Good).is_err());
    }

    #[test]
    fn accepts_the_move_that_starts_where_the_last_one_ended() {
        let split = moves(0, 2_000, 1_000);
        let card = Scorecard::new().record(split[0], Judgement::Miss).unwrap();
        assert_eq!(split[1].start(), card.judged_until().unwrap());
        assert!(card.record(split[1], Judgement::Miss).is_ok());
    }

    #[test]
    fn reports_the_rejected_move() {
        let error = MoveAlreadyJudged {
            dance_move: moves(0, 1_000, 1_000)[0],
            judged_until: at(1_000),
        };
        assert_eq!(
            error.to_string(),
            "the move starting at 0ns was already judged: moves are judged once, in timeline \
             order, and judging has reached 1s"
        );
    }
}
