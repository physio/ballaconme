//! The round of 1 to 4 players: countdown, playing, paused, and its end.

use core::fmt;
use core::time::Duration;

use choreography::{Choreography, DanceSegments, Move, Timestamp};
use scoring::{PlayerPose, Scorecard};

use crate::{Player, PlayerCount, RoundEvent, RoundSettings, Scorecards};

/// Where a round is in its lifecycle.
///
/// ```text
/// Countdown ──countdown over──► Playing ◄──pause / resume──► Paused
/// Playing, Paused ──every move judged or skipped──► Finished
/// Countdown, Playing, Paused ──stop──► Stopped
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundPhase {
    /// Counting down before playback starts.
    Countdown,
    /// The reference video is playing: the round follows the playback time and takes the
    /// players' poses.
    Playing,
    /// The reference video is paused: the round ignores the playback time and the players'
    /// poses until it resumes.
    Paused,
    /// Every move was judged or skipped: the results are final.
    Finished,
    /// The round was stopped before its end.
    Stopped,
}

impl fmt::Display for RoundPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Countdown => "counting down",
            Self::Playing => "playing",
            Self::Paused => "paused",
            Self::Finished => "finished",
            Self::Stopped => "stopped",
        })
    }
}

/// A command given to a round, which only some round phases accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RoundCommand {
    /// Pause a playing round.
    Pause,
    /// Resume a paused round.
    Resume,
    /// Seek a playing or paused round.
    Seek,
    /// Tell a playing round that the reference video ended.
    EndPlayback,
    /// Stop a round before its end.
    Stop,
}

impl fmt::Display for RoundCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Seek => "seek",
            Self::EndPlayback => "end the playback of",
            Self::Stop => "stop",
        })
    }
}

/// A command was given to a round in a phase that does not accept it. The round is unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidTransition {
    /// The rejected command.
    pub command: RoundCommand,
    /// The phase of the round when the command was given.
    pub phase: RoundPhase,
}

impl fmt::Display for InvalidTransition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot {} a round that is {}", self.command, self.phase)
    }
}

impl std::error::Error for InvalidTransition {}

/// A round could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundError {
    /// Nothing in the reference video is danced, so there is nothing to judge.
    NoDanceSegment,
    /// The dance segments belong to another video than the choreography: their videos last
    /// differently.
    SegmentsOfAnotherVideo {
        /// How long the video of the dance segments lasts.
        segments: Duration,
        /// How long the video of the choreography lasts.
        choreography: Duration,
    },
}

impl fmt::Display for RoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDanceSegment => f.write_str(
                "nothing in the video is danced: set a dance trim to choose what to dance",
            ),
            Self::SegmentsOfAnotherVideo {
                segments,
                choreography,
            } => write!(
                f,
                "the dance segments belong to a video of {segments:?}, but the choreography's \
                 video lasts {choreography:?}"
            ),
        }
    }
}

impl std::error::Error for RoundError {}

/// The round of 1 to 4 players: a countdown, then the choreography played and judged move by
/// move, for every player, with pauses and seeks, until the results or a stop.
///
/// The round never reads a clock or a camera. The caller reports, as they happen:
/// - the time elapsed since the countdown began ([`Round::advance_countdown`]);
/// - the playback time of the reference video, owned by the UI ([`Round::playback_at`]);
/// - each player's poses, already timestamped on the playback timeline
///   ([`Round::add_player_pose`]).
///
/// These reports come from independent streams that may race with the teacher's commands, so
/// a report that does not fit the current round phase is ignored. Commands (pause, resume,
/// seek, end of playback, stop) are checked instead, and rejected with an
/// [`InvalidTransition`] in a phase that does not accept them.
///
/// Each move is judged once per player, after the playback passes the end of its lag-tolerance
/// window (or reaches the end of the video), from the poses buffered for that player: every
/// player has their own pose buffer and scorecard, and the players of a move are judged in
/// order, from player 1. Poses that can no longer match any move left are dropped, so each
/// buffer stays as short as a move plus the lag tolerance.
///
/// A seek, explicit or a playback time that goes backwards, first judges the moves fully
/// played before it, then skips the moves it jumps over or into, and drops the buffered poses.
/// Moves already judged stay judged and are never judged again. A forward jump of the playback
/// time without a seek counts as played.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    plan: Plan,
    scorecards: Scorecards,
    phase: Phase,
}

impl Round {
    /// A round of `players` dancing the dance `segments` of `choreography`, judged with
    /// `settings`. It starts counting down.
    ///
    /// # Errors
    ///
    /// Returns [`RoundError::NoDanceSegment`] when `segments` is empty, and
    /// [`RoundError::SegmentsOfAnotherVideo`] when `segments` belong to a video of another
    /// duration than the choreography's.
    pub fn new(
        choreography: Choreography,
        segments: &DanceSegments,
        settings: RoundSettings,
        players: PlayerCount,
    ) -> Result<Self, RoundError> {
        let video = choreography.video().duration();
        if segments.video_duration() != video {
            return Err(RoundError::SegmentsOfAnotherVideo {
                segments: segments.video_duration(),
                choreography: video,
            });
        }
        if segments.is_empty() {
            return Err(RoundError::NoDanceSegment);
        }
        let moves = segments.moves(settings.move_length());
        Ok(Self {
            plan: Plan {
                choreography,
                moves,
                settings,
            },
            scorecards: Scorecards::new(players),
            phase: Phase::Countdown { announced: None },
        })
    }

    /// Where the round is in its lifecycle.
    #[must_use]
    pub const fn phase(&self) -> RoundPhase {
        match self.phase {
            Phase::Countdown { .. } => RoundPhase::Countdown,
            Phase::Playing(_) => RoundPhase::Playing,
            Phase::Paused(_) => RoundPhase::Paused,
            Phase::Finished => RoundPhase::Finished,
            Phase::Stopped => RoundPhase::Stopped,
        }
    }

    /// How many players dance the round.
    #[must_use]
    pub const fn players(&self) -> PlayerCount {
        self.scorecards.players()
    }

    /// Every player's scorecard so far.
    #[must_use]
    pub const fn scorecards(&self) -> Scorecards {
        self.scorecards
    }

    /// The scorecard of `player` so far, or `None` when they do not dance the round.
    #[must_use]
    pub const fn scorecard(&self, player: Player) -> Option<Scorecard> {
        self.scorecards.get(player)
    }

    /// How the round runs and judges.
    #[must_use]
    pub const fn settings(&self) -> &RoundSettings {
        &self.plan.settings
    }

    /// The moves of the round, in timeline order. Never empty.
    #[must_use]
    pub fn moves(&self) -> &[Move] {
        &self.plan.moves
    }

    /// Reports that `elapsed` has passed since the countdown began.
    ///
    /// Announces each new whole second left, then starts playing once the countdown is over.
    /// The countdown never goes back: an earlier `elapsed` announces nothing. Ignored outside
    /// the countdown.
    pub fn advance_countdown(&mut self, elapsed: Duration) -> Vec<RoundEvent> {
        let Phase::Countdown { announced } = &mut self.phase else {
            return Vec::new();
        };
        let seconds_left = self.plan.settings.countdown().seconds_left(elapsed);
        if seconds_left == 0 {
            self.phase = Phase::Playing(Playback::from_the_start());
            return vec![RoundEvent::CountdownFinished];
        }
        if announced.is_some_and(|announced| seconds_left >= announced) {
            return Vec::new();
        }
        *announced = Some(seconds_left);
        vec![RoundEvent::CountdownTick { seconds_left }]
    }

    /// Reports that the UI is playing the reference video at `playback_time`.
    ///
    /// Judges every move whose lag-tolerance window the playback has passed, and finishes the
    /// round after the last one. A playback time earlier than the last one reported is handled
    /// as a seek. Ignored unless playing.
    pub fn playback_at(&mut self, playback_time: Timestamp) -> Vec<RoundEvent> {
        let mut events = Vec::new();
        let Phase::Playing(playback) = &mut self.phase else {
            return events;
        };
        if playback_time < playback.position {
            self.plan
                .seek(playback, playback_time, &mut self.scorecards, &mut events);
        } else {
            playback.position = playback_time;
            self.plan
                .judge_due(playback, &mut self.scorecards, &mut events);
        }
        self.finish_when_every_move_is_settled(&mut events);
        events
    }

    /// Adds a pose of `player`, timestamped on the playback timeline, in any order.
    ///
    /// The pose is kept for the moves left only when it can still match one of them: from the
    /// start of the next move to judge, to the end of the last move's lag-tolerance window.
    /// Ignored unless playing, since a paused video has nothing to imitate, and when `player`
    /// does not dance the round.
    pub fn add_player_pose(&mut self, player: Player, pose: PlayerPose) {
        if let Phase::Playing(playback) = &mut self.phase
            && self.scorecards.players().includes(player)
            && self.plan.may_match(playback.next_move, pose.timestamp())
        {
            playback.poses[usize::from(player.index())].push(pose);
        }
    }

    /// Pauses a playing round.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTransition`] unless the round is playing.
    pub fn pause(&mut self) -> Result<Vec<RoundEvent>, InvalidTransition> {
        match core::mem::replace(&mut self.phase, Phase::Stopped) {
            Phase::Playing(playback) => {
                self.phase = Phase::Paused(playback);
                Ok(vec![RoundEvent::Paused])
            }
            other => {
                self.phase = other;
                Err(self.invalid(RoundCommand::Pause))
            }
        }
    }

    /// Resumes a paused round, where it was paused.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTransition`] unless the round is paused.
    pub fn resume(&mut self) -> Result<Vec<RoundEvent>, InvalidTransition> {
        match core::mem::replace(&mut self.phase, Phase::Stopped) {
            Phase::Paused(playback) => {
                self.phase = Phase::Playing(playback);
                Ok(vec![RoundEvent::Resumed])
            }
            other => {
                self.phase = other;
                Err(self.invalid(RoundCommand::Resume))
            }
        }
    }

    /// Reports that the teacher moved the playback to `playback_time`, backwards or forwards.
    /// The round stays playing or paused.
    ///
    /// Moves fully played before the seek are judged at once. Moves not judged yet that start
    /// before `playback_time` are skipped: the seek jumped over or into them. Buffered poses
    /// are dropped. Moves already judged stay judged, even when played again. The round
    /// finishes when no move is left. A seek to the current playback time changes nothing.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTransition`] unless the round is playing or paused.
    pub fn seek(&mut self, playback_time: Timestamp) -> Result<Vec<RoundEvent>, InvalidTransition> {
        let mut events = Vec::new();
        let (Phase::Playing(playback) | Phase::Paused(playback)) = &mut self.phase else {
            return Err(self.invalid(RoundCommand::Seek));
        };
        self.plan
            .seek(playback, playback_time, &mut self.scorecards, &mut events);
        self.finish_when_every_move_is_settled(&mut events);
        Ok(events)
    }

    /// Reports that the reference video ended. No pose can come any more, so every move left
    /// is judged with the poses seen so far, and the round finishes.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTransition`] unless the round is playing.
    pub fn end_playback(&mut self) -> Result<Vec<RoundEvent>, InvalidTransition> {
        let mut events = Vec::new();
        let Phase::Playing(playback) = &mut self.phase else {
            return Err(self.invalid(RoundCommand::EndPlayback));
        };
        playback.position = playback.position.max(self.plan.video_end());
        self.plan
            .judge_while(playback, &mut self.scorecards, &mut events, |_| true);
        self.finish_when_every_move_is_settled(&mut events);
        Ok(events)
    }

    /// Stops the round before its end. Moves not judged yet stay unjudged.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidTransition`] when the round is already finished or stopped.
    pub fn stop(&mut self) -> Result<Vec<RoundEvent>, InvalidTransition> {
        if matches!(self.phase, Phase::Finished | Phase::Stopped) {
            return Err(self.invalid(RoundCommand::Stop));
        }
        self.phase = Phase::Stopped;
        Ok(vec![RoundEvent::Stopped {
            scorecards: self.scorecards,
        }])
    }

    /// How many player poses are buffered for the moves left, for every player together.
    #[cfg(test)]
    fn buffered_pose_count(&self) -> usize {
        match &self.phase {
            Phase::Playing(playback) | Phase::Paused(playback) => {
                playback.poses.iter().map(Vec::len).sum()
            }
            _ => 0,
        }
    }

    const fn invalid(&self, command: RoundCommand) -> InvalidTransition {
        InvalidTransition {
            command,
            phase: self.phase(),
        }
    }

    /// Finishes a playing or paused round once every move is judged or skipped.
    fn finish_when_every_move_is_settled(&mut self, events: &mut Vec<RoundEvent>) {
        if let Phase::Playing(playback) | Phase::Paused(playback) = &self.phase
            && playback.next_move >= self.plan.moves.len()
        {
            self.phase = Phase::Finished;
            events.push(RoundEvent::Finished {
                scorecards: self.scorecards,
            });
        }
    }
}

/// What a round plays and how it judges: fixed for the whole round.
#[derive(Debug, Clone, PartialEq)]
struct Plan {
    choreography: Choreography,
    moves: Vec<Move>,
    settings: RoundSettings,
}

impl Plan {
    /// The end of the reference video.
    fn video_end(&self) -> Timestamp {
        Timestamp::from_offset(self.choreography.video().duration())
    }

    /// Whether a player pose at `timestamp` may still match a reference pose of a move from
    /// `next_move` on.
    fn may_match(&self, next_move: usize, timestamp: Timestamp) -> bool {
        let (Some(next), Some(last)) = (self.moves.get(next_move), self.moves.last()) else {
            return false;
        };
        next.start() <= timestamp
            && timestamp <= self.settings.judge().lag_tolerance().window_end(last.end())
    }

    /// Judges every move whose lag-tolerance window the playback has passed, or every move
    /// left once the playback reaches the end of the video.
    fn judge_due(
        &self,
        playback: &mut Playback,
        scorecards: &mut Scorecards,
        events: &mut Vec<RoundEvent>,
    ) {
        let position = playback.position;
        let video_end = self.video_end();
        let judge = self.settings.judge();
        self.judge_while(playback, scorecards, events, |dance_move| {
            position > judge.judgeable_from(dance_move) || position >= video_end
        });
    }

    /// Moves the playback to `to`: judges the moves fully played, skips those the seek jumps
    /// over or into, and drops the buffered poses. Nothing changes when `to` is the current
    /// position.
    fn seek(
        &self,
        playback: &mut Playback,
        to: Timestamp,
        scorecards: &mut Scorecards,
        events: &mut Vec<RoundEvent>,
    ) {
        if to == playback.position {
            return;
        }
        let from = playback.position;
        self.judge_while(playback, scorecards, events, |dance_move| {
            dance_move.end() <= from
        });
        while let Some(&dance_move) = self.moves.get(playback.next_move)
            && dance_move.start() < to
        {
            events.push(RoundEvent::MoveSkipped { dance_move });
            playback.next_move += 1;
        }
        playback.clear_poses();
        playback.position = to;
    }

    /// Judges the moves from the next one on, in timeline order, as long as `due` holds, then
    /// drops the poses that can no longer match a move left.
    fn judge_while(
        &self,
        playback: &mut Playback,
        scorecards: &mut Scorecards,
        events: &mut Vec<RoundEvent>,
        due: impl Fn(Move) -> bool,
    ) {
        while let Some(&dance_move) = self.moves.get(playback.next_move)
            && due(dance_move)
        {
            self.judge(dance_move, &playback.poses, scorecards, events);
            playback.next_move += 1;
        }
        match self.moves.get(playback.next_move) {
            Some(next) => {
                for poses in &mut playback.poses {
                    poses.retain(|pose| next.start() <= pose.timestamp());
                }
            }
            None => playback.clear_poses(),
        }
    }

    /// Judges `dance_move` for every player, each from their own `poses`, and records it on
    /// their scorecard. A move without any reference pose is judged for nobody.
    fn judge(
        &self,
        dance_move: Move,
        poses: &PlayerPoses,
        scorecards: &mut Scorecards,
        events: &mut Vec<RoundEvent>,
    ) {
        let comparison = self.settings.comparison();
        let mirroring = self.settings.mirroring();
        let before = *scorecards;
        for (player, scorecard) in before.iter() {
            let Some(judgement) = self.settings.judge().judge(
                &self.choreography,
                dance_move,
                &poses[usize::from(player.index())],
                |reference, pose| comparison.compare_poses(reference, pose, mirroring),
            ) else {
                // Only gaps: the same for every player.
                return;
            };
            // Moves are judged once per player, in timeline order, so the scorecard always
            // accepts them.
            if let Ok(recorded) = scorecard.record(dance_move, judgement) {
                scorecards.set(player, recorded);
                events.push(RoundEvent::MoveJudged {
                    dance_move,
                    player,
                    judgement,
                    scorecard: recorded,
                });
            }
        }
    }
}

/// The pose buffer of each player, by player index; those of players who do not dance the
/// round stay empty.
type PlayerPoses = [Vec<PlayerPose>; PlayerCount::MAX.get() as usize];

/// The state of a round while it is playing or paused.
#[derive(Debug, Clone, PartialEq)]
struct Playback {
    /// The last playback time reported or sought.
    position: Timestamp,
    /// The poses of each player that may still match a move left, in arrival order.
    poses: PlayerPoses,
    /// The index of the next move to judge or skip; every move before it is settled.
    next_move: usize,
}

impl Playback {
    /// The playback at the start of the reference video, before any move.
    const fn from_the_start() -> Self {
        Self {
            position: Timestamp::ZERO,
            poses: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            next_move: 0,
        }
    }

    /// Drops every buffered pose.
    fn clear_poses(&mut self) {
        for poses in &mut self.poses {
            poses.clear();
        }
    }
}

/// The round phase, with the data valid in it.
#[derive(Debug, Clone, PartialEq)]
enum Phase {
    /// Counting down; `announced` is the last whole second announced, if any.
    Countdown {
        announced: Option<u32>,
    },
    Playing(Playback),
    Paused(Playback),
    Finished,
    Stopped,
}

#[cfg(test)]
mod tests;
