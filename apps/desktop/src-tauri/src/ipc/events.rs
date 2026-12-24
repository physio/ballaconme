//! What the engine streams to the UI through the channels of its commands.

use core::time::Duration;

use body::{Keypoint, Landmark, Pose};
use choreography::{DownloadProgress, ExtractionProgress, Move, Timestamp};
use scoring::{Judgement, Scorecard};
use serde::{Deserialize, Serialize};
use session::{Player, RoundEvent, Scorecards};

use super::{IpcError, MoveDto};

/// `prepare_choreography`: how far the preparation has got.
///
/// On the wire: `{ "type": "extracting", "reachedSecs": 12.0, "durationSecs": 180.0 }`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PreparationProgress {
    /// The reference video is downloading. The video may arrive as several files (picture and
    /// sound), so the progress can start again from zero.
    Downloading {
        /// The bytes of the current file received so far.
        downloaded_bytes: u64,
        /// The size of the current file, when known.
        total_bytes: Option<u64>,
    },
    /// The pose models are being checked, and downloaded on first use.
    PreparingPoseModels,
    /// The choreography is being extracted from the video.
    Extracting {
        /// The timestamp of the last processed frame, in seconds.
        reached_secs: f64,
        /// How long the video lasts, in seconds.
        duration_secs: f64,
    },
}

impl From<DownloadProgress> for PreparationProgress {
    fn from(progress: DownloadProgress) -> Self {
        Self::Downloading {
            downloaded_bytes: progress.downloaded_bytes(),
            total_bytes: progress.total_bytes(),
        }
    }
}

impl From<ExtractionProgress> for PreparationProgress {
    fn from(progress: ExtractionProgress) -> Self {
        Self::Extracting {
            reached_secs: progress.reached().as_secs_f64(),
            duration_secs: progress.duration().as_secs_f64(),
        }
    }
}

/// The verdict on one move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JudgementDto {
    /// The move was matched almost exactly.
    Perfect,
    /// The move was matched well.
    Good,
    /// The move was roughly matched.
    Ok,
    /// The move was not matched.
    Miss,
}

impl From<Judgement> for JudgementDto {
    fn from(judgement: Judgement) -> Self {
        match judgement {
            Judgement::Perfect => Self::Perfect,
            Judgement::Good => Self::Good,
            Judgement::Ok => Self::Ok,
            Judgement::Miss => Self::Miss,
        }
    }
}

/// A player's scorecard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScorecardDto {
    /// The player's index in the round, from 0: player 1 is 0.
    pub player: u8,
    /// The points accumulated so far.
    pub score: u32,
    /// The current streak.
    pub streak: u32,
    /// The longest streak so far.
    pub best_streak: u32,
    /// How many moves were judged: the moves the camera saw the player in.
    pub judged_moves: u32,
    /// How many moves were unseen: the camera did not see the player at all in them.
    pub unseen_moves: u32,
}

impl ScorecardDto {
    /// The scorecard of `player`.
    #[must_use]
    pub const fn of_player(player: Player, scorecard: &Scorecard) -> Self {
        Self {
            player: player.index(),
            score: scorecard.score().points(),
            streak: scorecard.streak().moves(),
            best_streak: scorecard.best_streak().moves(),
            judged_moves: scorecard.judged_moves(),
            unseen_moves: scorecard.unseen_moves(),
        }
    }

    /// The scorecard of every player, from player 1 on.
    #[must_use]
    pub fn all(scorecards: &Scorecards) -> Vec<Self> {
        scorecards
            .iter()
            .map(|(player, scorecard)| Self::of_player(player, &scorecard))
            .collect()
    }
}

/// A keypoint in normalized image coordinates of the camera frame: both axes divided by the
/// frame height, origin at the top-left, y pointing down. Not mirrored.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KeypointDto {
    /// From 0 at the left edge to `width / height` at the right edge.
    pub x: f32,
    /// From 0 at the top edge to 1 at the bottom edge.
    pub y: f32,
    /// The pose model's confidence, in [0, 1].
    pub confidence: f32,
}

impl From<Keypoint> for KeypointDto {
    fn from(keypoint: Keypoint) -> Self {
        Self {
            x: keypoint.position().x(),
            y: keypoint.position().y(),
            confidence: keypoint.confidence().value(),
        }
    }
}

/// A person the camera sees: their keypoints only, never the camera image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PersonDto {
    /// The index of the player this person was assigned to, from 0, or `None` for anyone else
    /// in view.
    pub player: Option<u8>,
    /// The 17 keypoints, in COCO landmark order (nose first, right ankle last).
    pub keypoints: Vec<KeypointDto>,
}

impl PersonDto {
    /// The person whose pose is `pose`, assigned to `player` if any.
    #[must_use]
    pub fn new(pose: &Pose, player: Option<Player>) -> Self {
        let keypoints = pose
            .keypoints()
            .map(|(_, keypoint)| keypoint.into())
            .collect();
        Self {
            player: player.map(Player::index),
            keypoints,
        }
    }
}

/// `start_round`: what happens in the round, in the order it happened.
///
/// On the wire: `{ "type": "countdownTick", "secondsLeft": 3 }`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum RoundEventDto {
    /// The countdown reached a new whole second.
    CountdownTick {
        /// The whole seconds left before playback starts. Never zero.
        seconds_left: u32,
    },
    /// The countdown is over: the UI plays the reference video from its start.
    CountdownFinished,
    /// A move was judged for one player. Every player gets a `moveJudged` or a `moveUnseen` on
    /// the same move, one event each, from player 1 on.
    MoveJudged {
        /// The judged move.
        #[serde(rename = "move")]
        dance_move: MoveDto,
        /// The judgement.
        judgement: JudgementDto,
        /// The points the judgement added to the score.
        points: u32,
        /// The player's scorecard with the move recorded.
        scorecard: ScorecardDto,
    },
    /// The camera did not see one player at all during a move: it is not judged for them,
    /// adds no points and leaves their streak as it was.
    MoveUnseen {
        /// The unseen move.
        #[serde(rename = "move")]
        dance_move: MoveDto,
        /// The player's scorecard with the unseen move recorded.
        scorecard: ScorecardDto,
    },
    /// A seek jumped over or into a move: it is not judged.
    MoveSkipped {
        /// The skipped move.
        #[serde(rename = "move")]
        dance_move: MoveDto,
    },
    /// The round is paused.
    Paused,
    /// The round is playing again after a pause.
    Resumed,
    /// Every move was judged or skipped. The last event of the round.
    Finished {
        /// The final scorecards: the results, one per player.
        scorecards: Vec<ScorecardDto>,
    },
    /// The round was stopped before its end. The last event of the round.
    Stopped {
        /// The scorecards when the round was stopped, one per player.
        scorecards: Vec<ScorecardDto>,
    },
    /// The people the camera sees in its newest frame. Sent for each estimated frame, from
    /// the start of the countdown until the end of the round. Never the camera image.
    LivePoses {
        /// The timestamp of the reference video when the frame was captured, in seconds, or
        /// `None` outside a playback span (countdown, pause, just after a seek).
        timestamp_secs: Option<f64>,
        /// The capture-to-pose latency of the frame, in seconds: how long after its capture
        /// its poses reached the round. For the developer overlay.
        latency_secs: f64,
        /// The people in view. Empty when nobody is seen.
        people: Vec<PersonDto>,
    },
    /// The camera sent no frame for longer than the stall timeout. It may recover.
    CameraStalled,
    /// The camera sends frames again after a stall.
    CameraRecovered,
    /// The camera or the pose estimator failed for good: no more live poses will come. The
    /// round goes on until the UI stops it.
    CameraFailed {
        /// Why: `cameraFailed`, `poseModelUnavailable` or `poseEstimationFailed`.
        error: IpcError,
    },
}

impl RoundEventDto {
    /// The event for the round `event` of a round whose moves are `moves`.
    #[must_use]
    pub fn from_round_event(event: RoundEvent, moves: &[Move]) -> Self {
        match event {
            RoundEvent::CountdownTick { seconds_left } => Self::CountdownTick { seconds_left },
            RoundEvent::CountdownFinished => Self::CountdownFinished,
            RoundEvent::MoveJudged {
                dance_move,
                player,
                judgement,
                scorecard,
            } => Self::MoveJudged {
                dance_move: MoveDto::in_round(dance_move, moves),
                judgement: judgement.into(),
                points: judgement.points(),
                scorecard: ScorecardDto::of_player(player, &scorecard),
            },
            RoundEvent::MoveUnseen {
                dance_move,
                player,
                scorecard,
            } => Self::MoveUnseen {
                dance_move: MoveDto::in_round(dance_move, moves),
                scorecard: ScorecardDto::of_player(player, &scorecard),
            },
            RoundEvent::MoveSkipped { dance_move } => Self::MoveSkipped {
                dance_move: MoveDto::in_round(dance_move, moves),
            },
            RoundEvent::Paused => Self::Paused,
            RoundEvent::Resumed => Self::Resumed,
            RoundEvent::Finished { scorecards } => Self::Finished {
                scorecards: ScorecardDto::all(&scorecards),
            },
            RoundEvent::Stopped { scorecards } => Self::Stopped {
                scorecards: ScorecardDto::all(&scorecards),
            },
        }
    }

    /// The live poses of a camera frame captured at `timestamp` of the reference video, if
    /// any, showing `people`, whose poses reached the round `latency` after its capture.
    #[must_use]
    pub fn live_poses(
        timestamp: Option<Timestamp>,
        latency: Duration,
        people: Vec<PersonDto>,
    ) -> Self {
        Self::LivePoses {
            timestamp_secs: timestamp.map(Timestamp::as_secs_f64),
            latency_secs: latency.as_secs_f64(),
            people,
        }
    }

    /// Whether this is the last event of a round: nothing follows it on the channel.
    #[must_use]
    pub const fn ends_the_round(&self) -> bool {
        matches!(self, Self::Finished { .. } | Self::Stopped { .. })
    }
}

/// The number of keypoints of a person on the wire.
pub const KEYPOINTS_PER_PERSON: usize = Landmark::COUNT;

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use choreography::{DanceSegment, DanceSegments, FrameRate, MoveLength, VideoInfo};
    use serde_json::json;

    use session::PlayerCount;

    use super::*;
    use crate::ipc::{ErrorCode, ScorecardDto};

    fn player(index: u8) -> Player {
        PlayerCount::MAX.player(index).unwrap()
    }

    fn secs(seconds: f64) -> Timestamp {
        Timestamp::from_secs_f64(seconds).unwrap()
    }

    fn moves() -> Vec<Move> {
        let video = VideoInfo::new(Duration::from_secs(10), FrameRate::new(30.0).unwrap());
        let segment = DanceSegment::new(secs(1.0), secs(4.0)).unwrap();
        DanceSegments::new(video, vec![segment])
            .unwrap()
            .moves(MoveLength::default())
    }

    fn pose() -> Pose {
        Pose::from_fn(|landmark| {
            #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
            let x = landmark.index() as f32 / 10.0;
            Keypoint::from_raw(x, 0.5, 0.75).unwrap()
        })
    }

    #[test]
    fn maps_download_progress_with_and_without_a_total() {
        let progress = DownloadProgress::new(512, Some(1024));
        assert_eq!(
            serde_json::to_value(PreparationProgress::from(progress)).unwrap(),
            json!({ "type": "downloading", "downloadedBytes": 512, "totalBytes": 1024 })
        );
        let unknown = PreparationProgress::from(DownloadProgress::new(0, None));
        assert_eq!(
            serde_json::to_value(unknown).unwrap(),
            json!({ "type": "downloading", "downloadedBytes": 0, "totalBytes": null })
        );
    }

    #[test]
    fn maps_extraction_progress_to_seconds() {
        let progress = ExtractionProgress::new(secs(12.5), Duration::from_secs(180));
        assert_eq!(
            PreparationProgress::from(progress),
            PreparationProgress::Extracting {
                reached_secs: 12.5,
                duration_secs: 180.0
            }
        );
    }

    #[test]
    fn tags_a_stage_without_data_by_its_type_only() {
        assert_eq!(
            serde_json::to_value(PreparationProgress::PreparingPoseModels).unwrap(),
            json!({ "type": "preparingPoseModels" })
        );
    }

    #[test]
    fn maps_every_judgement() {
        let cases = [
            (Judgement::Perfect, "perfect"),
            (Judgement::Good, "good"),
            (Judgement::Ok, "ok"),
            (Judgement::Miss, "miss"),
        ];
        for (judgement, wire) in cases {
            assert_eq!(
                serde_json::to_value(JudgementDto::from(judgement)).unwrap(),
                json!(wire)
            );
        }
    }

    #[test]
    fn maps_a_scorecard_with_its_player() {
        let all = moves();
        let scorecard = Scorecard::new()
            .record(all[0], Judgement::Perfect)
            .unwrap()
            .record(all[1], Judgement::Miss)
            .unwrap();
        assert_eq!(
            ScorecardDto::of_player(player(2), &scorecard),
            ScorecardDto {
                player: 2,
                score: 100,
                streak: 0,
                best_streak: 1,
                judged_moves: 2,
                unseen_moves: 0,
            }
        );
    }

    #[test]
    fn maps_an_unseen_move_with_its_scorecard_and_no_judgement() {
        let all = moves();
        let scorecard = Scorecard::new()
            .record(all[0], Judgement::Good)
            .unwrap()
            .record_unseen(all[1])
            .unwrap();
        let event = RoundEvent::MoveUnseen {
            dance_move: all[1],
            player: player(1),
            scorecard,
        };
        assert_eq!(
            serde_json::to_value(RoundEventDto::from_round_event(event, &all)).unwrap(),
            json!({
                "type": "moveUnseen",
                "move": { "index": 1, "startSecs": 2.0, "endSecs": 3.0 },
                "scorecard": {
                    "player": 1,
                    "score": 70,
                    "streak": 1,
                    "bestStreak": 1,
                    "judgedMoves": 1,
                    "unseenMoves": 1
                }
            })
        );
    }

    #[test]
    fn maps_a_judged_move_with_its_index_points_and_scorecard() {
        let all = moves();
        let scorecard = Scorecard::new().record(all[1], Judgement::Good).unwrap();
        let event = RoundEvent::MoveJudged {
            dance_move: all[1],
            player: player(3),
            judgement: Judgement::Good,
            scorecard,
        };
        assert_eq!(
            serde_json::to_value(RoundEventDto::from_round_event(event, &all)).unwrap(),
            json!({
                "type": "moveJudged",
                "move": { "index": 1, "startSecs": 2.0, "endSecs": 3.0 },
                "judgement": "good",
                "points": 70,
                "scorecard": {
                    "player": 3,
                    "score": 70,
                    "streak": 1,
                    "bestStreak": 1,
                    "judgedMoves": 1,
                    "unseenMoves": 0
                }
            })
        );
    }

    #[test]
    fn maps_every_other_round_event() {
        let all = moves();
        let scorecards = Scorecards::new(PlayerCount::ONE);
        let zero = vec![ScorecardDto::of_player(Player::FIRST, &Scorecard::new())];
        let cases = [
            (
                RoundEvent::CountdownTick { seconds_left: 3 },
                RoundEventDto::CountdownTick { seconds_left: 3 },
            ),
            (
                RoundEvent::CountdownFinished,
                RoundEventDto::CountdownFinished,
            ),
            (
                RoundEvent::MoveSkipped { dance_move: all[2] },
                RoundEventDto::MoveSkipped {
                    dance_move: MoveDto::in_round(all[2], &all),
                },
            ),
            (RoundEvent::Paused, RoundEventDto::Paused),
            (RoundEvent::Resumed, RoundEventDto::Resumed),
            (
                RoundEvent::Finished { scorecards },
                RoundEventDto::Finished {
                    scorecards: zero.clone(),
                },
            ),
            (
                RoundEvent::Stopped { scorecards },
                RoundEventDto::Stopped { scorecards: zero },
            ),
        ];
        for (event, expected) in cases {
            assert_eq!(RoundEventDto::from_round_event(event, &all), expected);
        }
    }

    #[test]
    fn lists_the_scorecard_of_every_player_in_order() {
        let scorecards = Scorecards::new(PlayerCount::MAX);
        let players: Vec<_> = ScorecardDto::all(&scorecards)
            .iter()
            .map(|card| card.player)
            .collect();
        assert_eq!(players, [0, 1, 2, 3]);
        let finished = RoundEventDto::from_round_event(RoundEvent::Finished { scorecards }, &[]);
        assert!(
            matches!(finished, RoundEventDto::Finished { scorecards } if scorecards.len() == 4)
        );
    }

    #[test]
    fn ends_the_round_only_when_finished_or_stopped() {
        assert!(RoundEventDto::Finished { scorecards: vec![] }.ends_the_round());
        assert!(RoundEventDto::Stopped { scorecards: vec![] }.ends_the_round());
        assert!(!RoundEventDto::Paused.ends_the_round());
        assert!(!RoundEventDto::live_poses(None, Duration::ZERO, vec![]).ends_the_round());
    }

    #[test]
    fn sends_the_seventeen_keypoints_of_a_person_in_coco_order() {
        let person = PersonDto::new(&pose(), Some(player(2)));
        assert_eq!(person.player, Some(2));
        assert_eq!(person.keypoints.len(), KEYPOINTS_PER_PERSON);
        assert_eq!(
            person.keypoints[Landmark::RightAnkle.index()],
            KeypointDto {
                x: 1.6,
                y: 0.5,
                confidence: 0.75
            }
        );
    }

    #[test]
    fn sends_live_poses_with_or_without_a_timestamp() {
        let event = RoundEventDto::live_poses(
            Some(secs(4.5)),
            Duration::from_millis(25),
            vec![PersonDto::new(&pose(), None)],
        );
        let value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["type"], "livePoses");
        assert_eq!(value["timestampSecs"], 4.5);
        assert_eq!(value["latencySecs"], 0.025);
        assert_eq!(value["people"][0]["player"], json!(null));
        assert_eq!(
            value["people"][0]["keypoints"].as_array().unwrap().len(),
            17
        );

        let nobody = RoundEventDto::live_poses(None, Duration::ZERO, vec![]);
        assert_eq!(
            serde_json::to_value(nobody).unwrap(),
            json!({ "type": "livePoses", "timestampSecs": null, "latencySecs": 0.0, "people": [] })
        );
    }

    #[test]
    fn carries_the_error_of_a_failed_camera() {
        let event = RoundEventDto::CameraFailed {
            error: session::CameraError::Disconnected.into(),
        };
        let value = serde_json::to_value(event).unwrap();
        assert_eq!(value["error"]["code"], "cameraFailed");
        assert_eq!(
            serde_json::from_value::<IpcError>(value["error"].clone())
                .unwrap()
                .code,
            ErrorCode::CameraFailed
        );
    }
}
