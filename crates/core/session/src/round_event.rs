//! What a round tells the UI.

use choreography::Move;
use scoring::{Judgement, Scorecard};

use crate::{BestMoments, Player, Scorecards};

/// What a round tells the UI, in the order it happened.
///
/// A round returns its events from the method that caused them, instead of pushing them into
/// an event sink port: the round stays a plain value without I/O, tests read the events
/// directly, and the caller forwards them to the UI however it likes.
#[derive(Debug, Clone, PartialEq)]
pub enum RoundEvent {
    /// The countdown reached a new whole second: `seconds_left` seconds until playback starts.
    CountdownTick {
        /// The whole seconds left, rounded up. Never zero.
        seconds_left: u32,
    },
    /// The countdown is over and the round is playing: the UI starts the reference video
    /// from its beginning.
    CountdownFinished,
    /// A move was judged for one player. Every player of the round gets a move outcome on the
    /// same move, one event each ([`RoundEvent::MoveJudged`] or [`RoundEvent::MoveUnseen`]),
    /// from player 1 on.
    MoveJudged {
        /// The judged move.
        dance_move: Move,
        /// The judged player.
        player: Player,
        /// The judgement of the player on it.
        judgement: Judgement,
        /// The player's scorecard with the move recorded: score, streak and best streak.
        scorecard: Scorecard,
    },
    /// The camera saw no pose of one player during the whole move window of a move: the move
    /// is not judged for them. It comes in player order with the [`RoundEvent::MoveJudged`] of
    /// the other players on the same move.
    MoveUnseen {
        /// The unseen move.
        dance_move: Move,
        /// The player nobody danced for.
        player: Player,
        /// The player's scorecard with the unseen move recorded: no points, the streak as it
        /// was.
        scorecard: Scorecard,
    },
    /// A seek jumped over or into a move before it was fully played: the move is not judged,
    /// for any player.
    MoveSkipped {
        /// The skipped move.
        dance_move: Move,
    },
    /// The round is paused.
    Paused,
    /// The round is playing again after a pause.
    Resumed,
    /// Every move was judged or skipped: the round is over and these are its results.
    Finished {
        /// The final scorecard of every player.
        scorecards: Scorecards,
        /// The best moment of every player with a judged move, for the replay on the results.
        /// The round keeps no copy of them.
        best_moments: BestMoments,
    },
    /// The round was stopped before its end.
    Stopped {
        /// The scorecard of every player when the round was stopped.
        scorecards: Scorecards,
    },
}
