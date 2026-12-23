//! A running round as the UI sees it: the round, the playback clock, and the events sent to
//! the UI.
//!
//! [`RoundSession`] does no I/O and starts no thread. The round runner feeds it the countdown
//! time and the live pose pipeline's events, and the `report_playback` command feeds it the
//! playback reports; it turns them into round events on the channel of `start_round`, in
//! order, and stops sending after the round's last event.

use core::time::Duration;
use std::sync::Arc;

use media::{LiveEvent, SharedPlaybackClock};
use session::{LivePoses, MonotonicInstant, PlayerIdentification, Round, RoundEvent, RoundPhase};

use crate::ipc::{EventSink, IpcError, PersonDto, PlaybackReport, RoundEventDto};

/// How the camera is doing, as last told to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CameraState {
    /// Frames arrive.
    Filming,
    /// No frame arrived for the stall timeout; it may recover.
    Stalled,
    /// The camera or the pose estimator failed for good.
    Failed,
}

/// A running round, the playback clock its live poses are stamped with, and the channel its
/// events go to.
pub struct RoundSession {
    round: Round,
    clock: SharedPlaybackClock,
    events: Arc<dyn EventSink<RoundEventDto>>,
    identification: PlayerIdentification,
    live_poses_interval: Duration,
    last_live_poses: Option<MonotonicInstant>,
    camera: CameraState,
    over: bool,
}

impl RoundSession {
    /// The session of `round`, whose live poses are stamped by `clock`, sending its events to
    /// `events`. The people in view are assigned to the players by `identification`, which must
    /// have as many players as the round, and live poses are sent at most once per
    /// `live_poses_interval` of capture time.
    pub fn new(
        round: Round,
        clock: SharedPlaybackClock,
        events: Arc<dyn EventSink<RoundEventDto>>,
        identification: PlayerIdentification,
        live_poses_interval: Duration,
    ) -> Self {
        debug_assert_eq!(round.players(), identification.players());
        Self {
            round,
            clock,
            events,
            identification,
            live_poses_interval,
            last_live_poses: None,
            camera: CameraState::Filming,
            over: false,
        }
    }

    /// Whether the round's last event was sent: it finished, was stopped, or the UI no longer
    /// listens. Nothing more is sent, and the camera can be released.
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// Where the round is in its lifecycle.
    #[cfg(test)]
    pub fn phase(&self) -> RoundPhase {
        self.round.phase()
    }

    /// Reports that `elapsed` has passed since the countdown began.
    pub fn advance_countdown(&mut self, elapsed: Duration) {
        let events = self.round.advance_countdown(elapsed);
        self.send_round_events(events);
    }

    /// Handles an event of the live pose pipeline.
    pub fn live_event(&mut self, event: LiveEvent) {
        match event {
            LiveEvent::Poses(live) => self.live_poses(&live),
            LiveEvent::CameraStalled => {
                if self.camera == CameraState::Filming {
                    self.camera = CameraState::Stalled;
                    self.send(RoundEventDto::CameraStalled);
                }
            }
            LiveEvent::Stopped(error) => {
                if self.camera != CameraState::Failed {
                    self.camera = CameraState::Failed;
                    self.send(RoundEventDto::CameraFailed {
                        error: error.into(),
                    });
                }
            }
        }
    }

    /// Applies what the `<video>` element just did to the playback clock and the round. A
    /// report that does not fit the round phase is ignored.
    ///
    /// # Errors
    ///
    /// Returns `invalidRequest` when the report's position is negative or not finite.
    pub fn report_playback(&mut self, report: PlaybackReport) -> Result<(), IpcError> {
        let position = report.position()?;
        if self.over {
            return Ok(());
        }
        let phase = self.round.phase();
        let playing = phase == RoundPhase::Playing;
        let started = playing || phase == RoundPhase::Paused;
        let events = match report {
            PlaybackReport::Playing { .. } if started => {
                self.clock.play(position);
                if playing {
                    Vec::new()
                } else {
                    self.round.resume().unwrap_or_default()
                }
            }
            PlaybackReport::TimeUpdate { .. } if playing => {
                self.clock.resync(position);
                self.round.playback_at(position)
            }
            PlaybackReport::Paused { .. } if playing => {
                self.clock.pause(position);
                self.round.pause().unwrap_or_default()
            }
            PlaybackReport::Seeked { .. } if started => {
                self.clock.seek(position);
                self.round.seek(position).unwrap_or_default()
            }
            PlaybackReport::Ended { .. } if started => {
                self.clock.stop();
                let mut events = if playing {
                    Vec::new()
                } else {
                    self.round.resume().unwrap_or_default()
                };
                events.extend(self.round.end_playback().unwrap_or_default());
                events
            }
            _ => Vec::new(),
        };
        self.send_round_events(events);
        Ok(())
    }

    /// Stops the round, unless it is already over: the UI receives `stopped` with the
    /// scorecard so far.
    pub fn stop(&mut self) {
        if self.over {
            return;
        }
        let events = self.round.stop().unwrap_or_default();
        self.send_round_events(events);
        self.end();
    }

    /// Assigns the people in view to the players, feeds each player's pose to the round, and
    /// sends the live poses, each person marked with their player, unless some were sent less
    /// than the live poses interval before.
    fn live_poses(&mut self, live: &LivePoses) {
        if self.over || self.camera == CameraState::Failed {
            return;
        }
        if self.camera == CameraState::Stalled {
            self.camera = CameraState::Filming;
            self.send(RoundEventDto::CameraRecovered);
        }
        let assignment = self.identification.assign(live);
        for (player, person) in assignment.assigned() {
            if let Some(pose) = live.player_pose(person) {
                self.round.add_player_pose(player, pose);
            }
        }
        let captured_at = live.captured_at();
        let due = self.last_live_poses.is_none_or(|last| {
            captured_at
                .checked_duration_since(last)
                .is_none_or(|since| since >= self.live_poses_interval)
        });
        if !due {
            return;
        }
        self.last_live_poses = Some(captured_at);
        let people = live
            .poses()
            .iter()
            .enumerate()
            .map(|(person, pose)| PersonDto::new(pose, assignment.player_of(person)))
            .collect();
        self.send(RoundEventDto::live_poses(live.timestamp(), people));
    }

    fn send_round_events(&mut self, events: Vec<RoundEvent>) {
        for event in events {
            let event = RoundEventDto::from_round_event(event, self.round.moves());
            self.send(event);
        }
    }

    /// Sends `event`, unless the round is over. After the last event of the round, or when the
    /// UI no longer listens, the round is over: it is stopped, and nothing more is sent.
    fn send(&mut self, event: RoundEventDto) {
        if self.over {
            return;
        }
        let last = event.ends_the_round();
        if self.events.send(event).is_err() {
            // The window closed or reloaded: nobody watches the round, so it stops, and the
            // camera is released.
            let _ = self.round.stop();
            self.end();
        } else if last {
            self.end();
        }
    }

    fn end(&mut self) {
        self.over = true;
        self.clock.stop();
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use body::{Confidence, Keypoint, MostProminentPerson, Pose, PoseEstimatorError};
    use choreography::{
        Choreography, DanceSegment, DanceSegments, FrameRate, PoseSample, Timestamp, VideoInfo,
    };
    use media::LiveError;
    use scoring::PoseComparison;
    use session::{CameraError, FrameAspect, PlayerCount, RoundSettings};

    use super::*;
    use crate::ipc::{ErrorCode, JudgementDto, RecordingSink};
    use crate::test_support::ManualClock;

    const INTERVAL: Duration = Duration::from_millis(40);

    fn secs(seconds: f64) -> Timestamp {
        Timestamp::from_secs_f64(seconds).unwrap()
    }

    fn threshold() -> Confidence {
        Confidence::new(0.3).unwrap()
    }

    /// A person standing at `x`, `height` tall, every keypoint reliable.
    fn person(x: f32, height: f32) -> Pose {
        Pose::from_fn(|landmark| {
            #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
            let share = landmark.index() as f32 / 16.0;
            let side = if landmark.index() % 2 == 0 { 0.2 } else { -0.2 };
            Keypoint::from_raw(x + side * height, share * height, 0.9).unwrap()
        })
    }

    /// A round of `players` on a 4 s video whose dancer stands still from 0 to 4 s, dancing
    /// from 1 to 3 s: two moves, [1, 2) and [2, 3).
    fn round(countdown_secs: u64, players: PlayerCount) -> Round {
        let video = VideoInfo::new(Duration::from_secs(4), FrameRate::new(30.0).unwrap());
        let samples = (0..40)
            .map(|tenth| PoseSample::found(Timestamp::from_millis(tenth * 100), person(0.5, 0.9)))
            .collect();
        let choreography =
            Choreography::new(video, FrameRate::new(10.0).unwrap(), samples).unwrap();
        let segments = DanceSegments::new(
            video,
            vec![DanceSegment::new(secs(1.0), secs(3.0)).unwrap()],
        )
        .unwrap();
        let settings = RoundSettings::new(PoseComparison::new(threshold())).with_countdown(
            session::CountdownDuration::new(Duration::from_secs(countdown_secs)).unwrap(),
        );
        Round::new(choreography, &segments, settings, players).unwrap()
    }

    /// The zones of `players` in camera frames twice as wide as high: x runs from 0 to 2, and
    /// the players' left is the right of the camera image.
    fn zones(players: PlayerCount) -> PlayerIdentification {
        PlayerIdentification::Zones(session::PlayerZones::new(
            players,
            FrameAspect::new(2.0).unwrap(),
            MostProminentPerson::new(threshold()),
        ))
    }

    struct Fixture {
        session: RoundSession,
        sink: Arc<RecordingSink<RoundEventDto>>,
        time: Arc<ManualClock>,
        clock: SharedPlaybackClock,
    }

    impl Fixture {
        fn new(countdown_secs: u64) -> Self {
            Self::of_players(countdown_secs, PlayerCount::ONE)
        }

        fn of_players(countdown_secs: u64, players: PlayerCount) -> Self {
            let time = Arc::new(ManualClock::default());
            let clock = SharedPlaybackClock::new(time.clone());
            let sink = Arc::new(RecordingSink::new());
            let session = RoundSession::new(
                round(countdown_secs, players),
                clock.clone(),
                sink.clone(),
                zones(players),
                INTERVAL,
            );
            Self {
                session,
                sink,
                time,
                clock,
            }
        }

        /// A session past its countdown, playing from 0.
        fn playing() -> Self {
            Self::playing_with(PlayerCount::ONE)
        }

        /// A session of `players` past its countdown, playing from 0.
        fn playing_with(players: PlayerCount) -> Self {
            let mut fixture = Self::of_players(0, players);
            fixture.session.advance_countdown(Duration::ZERO);
            fixture.report(PlaybackReport::Playing { position_secs: 0.0 });
            fixture.sink_events();
            fixture
        }

        fn report(&mut self, report: PlaybackReport) {
            self.session.report_playback(report).unwrap();
        }

        /// The live poses of a frame captured at `millis`, at the playback clock's timestamp.
        fn frame(&mut self, millis: u64, people: Vec<Pose>) {
            self.time.set_millis(millis);
            let captured_at = MonotonicInstant::from_millis(millis);
            let timestamp = self.clock.timestamp_at(captured_at);
            self.session.live_event(LiveEvent::Poses(LivePoses::new(
                captured_at,
                timestamp,
                people,
            )));
        }

        /// The events sent since the last call.
        fn sink_events(&self) -> Vec<RoundEventDto> {
            self.sink.take()
        }

        fn types(&self) -> Vec<String> {
            self.sink_events()
                .iter()
                .map(|event| {
                    serde_json::to_value(event).unwrap()["type"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect()
        }
    }

    #[test]
    fn counts_down_then_tells_the_ui_to_play() {
        let mut fixture = Fixture::new(3);
        for millis in [0, 500, 1_000, 1_999, 2_000, 3_000, 3_500] {
            fixture
                .session
                .advance_countdown(Duration::from_millis(millis));
        }
        assert_eq!(
            fixture.sink_events(),
            [
                RoundEventDto::CountdownTick { seconds_left: 3 },
                RoundEventDto::CountdownTick { seconds_left: 2 },
                RoundEventDto::CountdownTick { seconds_left: 1 },
                RoundEventDto::CountdownFinished,
            ]
        );
        assert_eq!(fixture.session.phase(), RoundPhase::Playing);
    }

    #[test]
    fn finishes_the_countdown_at_once_without_a_countdown() {
        let mut fixture = Fixture::new(0);
        fixture.session.advance_countdown(Duration::ZERO);
        assert_eq!(fixture.sink_events(), [RoundEventDto::CountdownFinished]);
    }

    #[test]
    fn ignores_playback_reports_during_the_countdown() {
        let mut fixture = Fixture::new(3);
        fixture.report(PlaybackReport::Playing { position_secs: 0.0 });
        fixture.report(PlaybackReport::Ended { position_secs: 4.0 });
        assert!(!fixture.clock.playback().is_playing());
        assert_eq!(fixture.session.phase(), RoundPhase::Countdown);
        assert_eq!(fixture.sink_events(), []);
    }

    #[test]
    fn plays_the_clock_and_judges_each_move_as_the_video_plays() {
        let mut fixture = Fixture::playing();
        assert!(fixture.clock.playback().is_playing());
        // The player copies the dancer from 1 to 3 s, 100 ms late.
        for millis in (1_100..3_100).step_by(50) {
            fixture.frame(millis, vec![person(0.5, 0.9)]);
        }
        fixture.sink_events();
        fixture.report(PlaybackReport::TimeUpdate { position_secs: 2.6 });
        let events = fixture.sink_events();
        assert!(
            matches!(
                events[..],
                [RoundEventDto::MoveJudged {
                    judgement: JudgementDto::Perfect,
                    ..
                }]
            ),
            "{events:?}"
        );
        fixture.report(PlaybackReport::TimeUpdate { position_secs: 3.6 });
        assert_eq!(fixture.types(), ["moveJudged", "finished"]);
        assert!(fixture.session.is_over());
        assert!(!fixture.clock.playback().is_playing());
    }

    #[test]
    fn judges_nothing_before_the_video_starts_playing_late() {
        // Autoplay was blocked: the teacher starts the video 5 s after the countdown.
        let mut fixture = Fixture::new(0);
        fixture.session.advance_countdown(Duration::ZERO);
        for millis in (0..5_000).step_by(100) {
            fixture.frame(millis, vec![person(0.5, 0.9)]);
        }
        let waiting = fixture.sink_events();
        assert!(waiting.iter().all(|event| matches!(
            event,
            RoundEventDto::CountdownFinished
                | RoundEventDto::LivePoses {
                    timestamp_secs: None,
                    ..
                }
        )));
        // Playback starts from 0, without a seek: the first move is played and judged.
        fixture.time.set_millis(5_000);
        fixture.report(PlaybackReport::Playing { position_secs: 0.0 });
        for millis in (6_100..8_100).step_by(50) {
            fixture.frame(millis, vec![person(0.5, 0.9)]);
        }
        fixture.report(PlaybackReport::TimeUpdate { position_secs: 2.6 });
        let events = fixture.sink_events();
        let judged: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                RoundEventDto::MoveJudged {
                    dance_move,
                    judgement,
                    ..
                } => Some((dance_move.index, *judgement)),
                RoundEventDto::MoveSkipped { .. } => panic!("{event:?}"),
                _ => None,
            })
            .collect();
        assert_eq!(judged, [(0, JudgementDto::Perfect)]);
    }

    #[test]
    fn scores_nothing_for_a_player_out_of_view() {
        let mut fixture = Fixture::playing();
        for millis in (0..3_600).step_by(100) {
            fixture.frame(millis, Vec::new());
        }
        fixture.report(PlaybackReport::Ended { position_secs: 4.0 });
        let events = fixture.sink_events();
        let judgements: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                RoundEventDto::MoveJudged { judgement, .. } => Some(*judgement),
                _ => None,
            })
            .collect();
        assert_eq!(judgements, [JudgementDto::Miss, JudgementDto::Miss]);
        assert!(events.last().unwrap().ends_the_round());
    }

    #[test]
    fn pauses_and_resumes_the_clock_and_the_round() {
        let mut fixture = Fixture::playing();
        fixture.time.set_millis(1_000);
        fixture.report(PlaybackReport::Paused { position_secs: 1.0 });
        assert!(!fixture.clock.playback().is_playing());
        assert_eq!(fixture.session.phase(), RoundPhase::Paused);
        // A second pause, or time updates while paused, change nothing.
        fixture.report(PlaybackReport::Paused { position_secs: 1.0 });
        fixture.report(PlaybackReport::TimeUpdate { position_secs: 1.0 });
        fixture.time.set_millis(5_000);
        fixture.report(PlaybackReport::Playing { position_secs: 1.0 });
        assert!(fixture.clock.playback().is_playing());
        assert_eq!(
            fixture
                .clock
                .timestamp_at(MonotonicInstant::from_millis(5_500)),
            Some(secs(1.5))
        );
        assert_eq!(fixture.types(), ["paused", "resumed"]);
    }

    #[test]
    fn seeks_the_clock_and_skips_the_moves_jumped_into() {
        let mut fixture = Fixture::playing();
        fixture.time.set_millis(100);
        fixture.report(PlaybackReport::Seeked { position_secs: 1.5 });
        assert_eq!(
            fixture
                .clock
                .timestamp_at(MonotonicInstant::from_millis(200)),
            Some(secs(1.6))
        );
        let events = fixture.sink_events();
        assert!(
            matches!(&events[..], [RoundEventDto::MoveSkipped { dance_move }] if dance_move.index == 0),
            "{events:?}"
        );
    }

    #[test]
    fn finishes_when_a_seek_skips_every_move_left() {
        let mut fixture = Fixture::playing();
        fixture.report(PlaybackReport::Seeked { position_secs: 3.5 });
        assert_eq!(fixture.types(), ["moveSkipped", "moveSkipped", "finished"]);
        assert!(fixture.session.is_over());
        assert!(!fixture.clock.playback().is_playing());
    }

    #[test]
    fn seeks_while_paused_without_playing() {
        let mut fixture = Fixture::playing();
        fixture.report(PlaybackReport::Paused { position_secs: 0.2 });
        fixture.report(PlaybackReport::Seeked { position_secs: 0.5 });
        assert!(!fixture.clock.playback().is_playing());
        assert_eq!(fixture.session.phase(), RoundPhase::Paused);
        assert_eq!(fixture.types(), ["paused"]);
    }

    #[test]
    fn resumes_a_paused_round_when_the_video_ends() {
        let mut fixture = Fixture::playing();
        fixture.report(PlaybackReport::Paused { position_secs: 3.9 });
        fixture.report(PlaybackReport::Ended { position_secs: 4.0 });
        assert_eq!(
            fixture.types(),
            ["paused", "resumed", "moveJudged", "moveJudged", "finished"]
        );
        assert!(fixture.session.is_over());
    }

    #[test]
    fn ignores_reports_after_the_round_ended() {
        let mut fixture = Fixture::playing();
        fixture.report(PlaybackReport::Ended { position_secs: 4.0 });
        fixture.sink_events();
        fixture.report(PlaybackReport::Playing { position_secs: 0.0 });
        fixture.report(PlaybackReport::Seeked { position_secs: 1.0 });
        assert_eq!(fixture.sink_events(), []);
        assert!(!fixture.clock.playback().is_playing());
    }

    #[test]
    fn rejects_a_report_with_an_invalid_position_and_changes_nothing() {
        let mut fixture = Fixture::playing();
        let error = fixture
            .session
            .report_playback(PlaybackReport::Paused {
                position_secs: f64::NAN,
            })
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidRequest);
        assert_eq!(fixture.session.phase(), RoundPhase::Playing);
    }

    #[test]
    fn stops_with_the_scorecard_so_far_then_sends_nothing() {
        let mut fixture = Fixture::playing();
        fixture.session.stop();
        assert_eq!(
            fixture.sink_events(),
            [RoundEventDto::Stopped {
                scorecards: vec![crate::ipc::ScorecardDto {
                    player: 0,
                    score: 0,
                    streak: 0,
                    best_streak: 0
                }]
            }]
        );
        assert!(fixture.session.is_over());
        fixture.session.stop();
        fixture.frame(100, vec![person(0.5, 0.9)]);
        fixture.session.live_event(LiveEvent::CameraStalled);
        fixture.session.advance_countdown(Duration::from_secs(9));
        assert_eq!(fixture.sink_events(), []);
    }

    #[test]
    fn stops_during_the_countdown() {
        let mut fixture = Fixture::new(3);
        fixture.session.advance_countdown(Duration::ZERO);
        fixture.session.stop();
        assert_eq!(fixture.types(), ["countdownTick", "stopped"]);
    }

    #[test]
    fn sends_live_poses_with_the_player_marked_during_the_countdown() {
        let mut fixture = Fixture::new(3);
        fixture.frame(0, vec![person(0.2, 0.3), person(0.6, 0.9)]);
        let events = fixture.sink_events();
        let [
            RoundEventDto::LivePoses {
                timestamp_secs,
                people,
            },
        ] = &events[..]
        else {
            panic!("{events:?}");
        };
        assert_eq!(*timestamp_secs, None);
        let players: Vec<_> = people.iter().map(|person| person.player).collect();
        assert_eq!(players, [None, Some(0)]);
    }

    #[test]
    fn marks_each_person_with_the_player_of_their_zone() {
        let mut fixture = Fixture::of_players(3, PlayerCount::new(2).unwrap());
        // The players' left is the right of the camera image: x = 1.5 is player 1's zone.
        fixture.frame(
            0,
            vec![person(1.5, 0.9), person(0.5, 0.9), person(1.3, 0.3)],
        );
        let events = fixture.sink_events();
        let [RoundEventDto::LivePoses { people, .. }] = &events[..] else {
            panic!("{events:?}");
        };
        let players: Vec<_> = people.iter().map(|person| person.player).collect();
        assert_eq!(players, [Some(0), Some(1), None]);
    }

    #[test]
    fn judges_every_player_from_the_person_in_their_zone() {
        let mut fixture = Fixture::playing_with(PlayerCount::new(2).unwrap());
        // Player 1 copies the dancer; nobody stands in player 2's zone.
        for millis in (1_100..3_100).step_by(50) {
            fixture.frame(millis, vec![person(1.5, 0.9)]);
        }
        fixture.report(PlaybackReport::Ended { position_secs: 4.0 });
        let events = fixture.sink_events();
        let judged: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                RoundEventDto::MoveJudged {
                    dance_move,
                    judgement,
                    scorecard,
                    ..
                } => Some((dance_move.index, scorecard.player, *judgement)),
                _ => None,
            })
            .collect();
        assert_eq!(
            judged,
            [
                (0, 0, JudgementDto::Perfect),
                (0, 1, JudgementDto::Miss),
                (1, 0, JudgementDto::Perfect),
                (1, 1, JudgementDto::Miss),
            ]
        );
        let Some(RoundEventDto::Finished { scorecards }) = events.last() else {
            panic!("{events:?}");
        };
        let scores: Vec<_> = scorecards
            .iter()
            .map(|card| (card.player, card.score))
            .collect();
        assert_eq!(scores, [(0, 200), (1, 0)]);
    }

    #[test]
    fn stops_with_the_scorecard_of_every_player() {
        let mut fixture = Fixture::playing_with(PlayerCount::MAX);
        fixture.session.stop();
        let events = fixture.sink_events();
        let [RoundEventDto::Stopped { scorecards }] = &events[..] else {
            panic!("{events:?}");
        };
        let players: Vec<_> = scorecards.iter().map(|card| card.player).collect();
        assert_eq!(players, [0, 1, 2, 3]);
    }

    #[test]
    fn sends_live_poses_with_their_timestamp_while_playing() {
        let mut fixture = Fixture::playing();
        fixture.frame(1_500, vec![person(0.5, 0.9)]);
        assert_eq!(
            fixture.sink_events(),
            [RoundEventDto::live_poses(
                Some(secs(1.5)),
                vec![PersonDto::new(
                    &person(0.5, 0.9),
                    Some(session::Player::FIRST)
                )]
            )]
        );
    }

    #[test]
    fn sends_live_poses_of_an_empty_frame() {
        let mut fixture = Fixture::new(3);
        fixture.frame(0, Vec::new());
        assert_eq!(
            fixture.sink_events(),
            [RoundEventDto::live_poses(None, Vec::new())]
        );
    }

    #[test]
    fn throttles_live_poses_to_the_interval_but_scores_every_frame() {
        let mut fixture = Fixture::new(3);
        for millis in [0, 10, 39, 40, 41, 100] {
            fixture.frame(millis, vec![person(0.5, 0.9)]);
        }
        assert_eq!(fixture.types(), ["livePoses", "livePoses", "livePoses"]);
    }

    #[test]
    fn sends_live_poses_captured_before_the_last_one_sent() {
        // Capture instants never go back, but a clock reset must not silence the poses.
        let mut fixture = Fixture::new(3);
        fixture.frame(1_000, Vec::new());
        fixture.frame(500, Vec::new());
        assert_eq!(fixture.types(), ["livePoses", "livePoses"]);
    }

    #[test]
    fn reports_a_stall_once_then_the_recovery() {
        let mut fixture = Fixture::new(3);
        fixture.session.live_event(LiveEvent::CameraStalled);
        fixture.session.live_event(LiveEvent::CameraStalled);
        fixture.frame(2_000, Vec::new());
        fixture.frame(2_100, Vec::new());
        assert_eq!(
            fixture.types(),
            ["cameraStalled", "cameraRecovered", "livePoses", "livePoses"]
        );
    }

    #[test]
    fn reports_a_failed_camera_once_and_sends_no_more_live_poses() {
        let mut fixture = Fixture::playing();
        fixture
            .session
            .live_event(LiveEvent::Stopped(LiveError::Camera(
                CameraError::Disconnected,
            )));
        fixture
            .session
            .live_event(LiveEvent::Stopped(LiveError::Estimator(
                PoseEstimatorError::Failed("x".into()),
            )));
        fixture.frame(100, vec![person(0.5, 0.9)]);
        let events = fixture.sink_events();
        let [RoundEventDto::CameraFailed { error }] = &events[..] else {
            panic!("{events:?}");
        };
        assert_eq!(error.code, ErrorCode::CameraFailed);
        // The round goes on until the UI stops it.
        assert!(!fixture.session.is_over());
        assert_eq!(fixture.session.phase(), RoundPhase::Playing);
    }

    #[test]
    fn reports_a_failed_pose_estimator_with_its_code() {
        let mut fixture = Fixture::new(3);
        fixture
            .session
            .live_event(LiveEvent::Stopped(LiveError::Estimator(
                PoseEstimatorError::ModelUnavailable("gone".into()),
            )));
        let events = fixture.sink_events();
        assert!(
            matches!(&events[..], [RoundEventDto::CameraFailed { error }] if error.code == ErrorCode::PoseModelUnavailable)
        );
    }

    #[test]
    fn stops_the_round_when_the_ui_no_longer_listens() {
        let mut fixture = Fixture::playing();
        fixture.sink.close();
        fixture.frame(100, vec![person(0.5, 0.9)]);
        assert!(fixture.session.is_over());
        assert_eq!(fixture.session.phase(), RoundPhase::Stopped);
        assert!(!fixture.clock.playback().is_playing());
    }
}
