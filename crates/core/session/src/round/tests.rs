use body::{Confidence, Keypoint, Landmark, Pose};
use choreography::{DanceSegment, DanceTrim, FrameRate, PoseSample, VideoInfo};
use scoring::{Judgement, PoseComparison, ReferenceMirroring, Score, Streak};

use super::*;
use crate::{CountdownDuration, Player, PlayerCount, Scorecards};

// Fixtures.

fn at(millis: u64) -> Timestamp {
    Timestamp::from_millis(millis)
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// A ten-second video at 25 fps.
fn ten_second_video() -> VideoInfo {
    VideoInfo::new(Duration::from_secs(10), FrameRate::new(25.0).unwrap())
}

/// The position of each landmark in a T-pose, facing the camera.
fn t_pose_position(landmark: Landmark) -> (f32, f32) {
    match landmark {
        Landmark::Nose => (0.50, 0.20),
        Landmark::LeftEye => (0.51, 0.19),
        Landmark::RightEye => (0.49, 0.19),
        Landmark::LeftEar => (0.52, 0.20),
        Landmark::RightEar => (0.48, 0.20),
        Landmark::LeftShoulder => (0.60, 0.30),
        Landmark::RightShoulder => (0.40, 0.30),
        Landmark::LeftElbow => (0.75, 0.30),
        Landmark::RightElbow => (0.25, 0.30),
        Landmark::LeftWrist => (0.90, 0.30),
        Landmark::RightWrist => (0.10, 0.30),
        Landmark::LeftHip => (0.60, 0.60),
        Landmark::RightHip => (0.40, 0.60),
        Landmark::LeftKnee => (0.60, 0.80),
        Landmark::RightKnee => (0.40, 0.80),
        Landmark::LeftAnkle => (0.60, 1.00),
        Landmark::RightAnkle => (0.40, 1.00),
    }
}

/// A T-pose where some landmarks move, every keypoint at confidence 0.9.
fn t_pose_moving(moves: &[(Landmark, f32, f32)]) -> Pose {
    Pose::from_fn(|landmark| {
        let (x, y) = moves
            .iter()
            .find(|(moved, _, _)| *moved == landmark)
            .map_or_else(|| t_pose_position(landmark), |&(_, x, y)| (x, y));
        Keypoint::from_raw(x, y, 0.9).unwrap()
    })
}

/// Both arms raised straight up.
fn arms_up() -> Pose {
    t_pose_moving(&[
        (Landmark::LeftElbow, 0.60, 0.15),
        (Landmark::LeftWrist, 0.60, 0.00),
        (Landmark::RightElbow, 0.40, 0.15),
        (Landmark::RightWrist, 0.40, 0.00),
    ])
}

/// Only the left arm raised straight up.
fn left_arm_up() -> Pose {
    t_pose_moving(&[
        (Landmark::LeftElbow, 0.60, 0.15),
        (Landmark::LeftWrist, 0.60, 0.00),
    ])
}

/// Only the right arm raised straight up.
fn right_arm_up() -> Pose {
    t_pose_moving(&[
        (Landmark::RightElbow, 0.40, 0.15),
        (Landmark::RightWrist, 0.40, 0.00),
    ])
}

/// A pose at least 90° away from [`arms_up`] at every angle.
fn opposite_of_arms_up() -> Pose {
    t_pose_moving(&[
        (Landmark::LeftElbow, 0.60, 0.45),
        (Landmark::LeftWrist, 0.45, 0.45),
        (Landmark::RightElbow, 0.40, 0.45),
        (Landmark::RightWrist, 0.55, 0.45),
        (Landmark::LeftKnee, 0.80, 0.60),
        (Landmark::LeftAnkle, 0.65, 0.60),
        (Landmark::RightKnee, 0.20, 0.60),
        (Landmark::RightAnkle, 0.35, 0.60),
    ])
}

/// A choreography of the ten-second video sampled at 10 fps, whose sample at `millis` is
/// `pose_at(millis)`, or a gap when it gives `None`.
fn choreography_of(pose_at: impl Fn(u64) -> Option<Pose>) -> Choreography {
    let samples = (0..100)
        .map(|index| PoseSample::new(at(index * 100), pose_at(index * 100)))
        .collect();
    Choreography::new(ten_second_video(), FrameRate::new(10.0).unwrap(), samples).unwrap()
}

/// A reference dancer with both arms up all along.
fn arms_up_all_along() -> Choreography {
    choreography_of(|_| Some(arms_up()))
}

/// The dance segments of the ten-second video, from and to the given milliseconds.
fn segments(ranges: &[(u64, u64)]) -> DanceSegments {
    let segments = ranges
        .iter()
        .map(|&(start, end)| DanceSegment::new(at(start), at(end)).unwrap())
        .collect();
    DanceSegments::new(ten_second_video(), segments).unwrap()
}

/// Round settings with the default judging and no countdown.
fn settings() -> RoundSettings {
    RoundSettings::new(PoseComparison::new(Confidence::new(0.5).unwrap()))
        .with_countdown(CountdownDuration::NONE)
}

/// A playing round of `choreography` over the dance segments `ranges`.
fn playing_round(choreography: Choreography, ranges: &[(u64, u64)]) -> Round {
    playing_round_with(choreography, ranges, settings())
}

/// A playing round of `choreography` over the dance segments `ranges`, with `settings`.
fn playing_round_with(
    choreography: Choreography,
    ranges: &[(u64, u64)],
    settings: RoundSettings,
) -> Round {
    let mut round =
        Round::new(choreography, &segments(ranges), settings, PlayerCount::ONE).unwrap();
    assert_eq!(
        round.advance_countdown(Duration::ZERO),
        [RoundEvent::CountdownFinished]
    );
    round
}

/// A round of moves from 2 s to 5 s: [2, 3), [3, 4) and [4, 5), with both arms up all along.
fn three_move_round() -> Round {
    playing_round(arms_up_all_along(), &[(2_000, 5_000)])
}

/// The player strikes `pose` every 100 ms from `from_ms` to `to_ms` included, each pose
/// reported with its camera frame just before the playback time it was seen at.
fn dance(round: &mut Round, from_ms: u64, to_ms: u64, pose: &Pose) -> Vec<RoundEvent> {
    (from_ms..=to_ms)
        .step_by(100)
        .flat_map(|millis| {
            round.add_player_pose(Player::FIRST, PlayerPose::new(at(millis), pose.clone()));
            frame_then_playback(round, millis)
        })
        .collect()
}

/// The playback runs from `from_ms` to `to_ms` included, every 100 ms, filming nobody.
fn play(round: &mut Round, from_ms: u64, to_ms: u64) -> Vec<RoundEvent> {
    (from_ms..=to_ms)
        .step_by(100)
        .flat_map(|millis| frame_then_playback(round, millis))
        .collect()
}

/// A camera frame captured at `millis` comes out of the live pose pipeline, then the playback
/// reaches `millis`.
fn frame_then_playback(round: &mut Round, millis: u64) -> Vec<RoundEvent> {
    let mut events = round.advance_pose_watermark(at(millis));
    events.extend(round.playback_at(at(millis)));
    events
}

/// The playback runs from `from_ms` to `to_ms` included, every 100 ms, while no camera frame
/// comes out of the live pose pipeline: the camera stalled.
fn play_without_frames(round: &mut Round, from_ms: u64, to_ms: u64) -> Vec<RoundEvent> {
    (from_ms..=to_ms)
        .step_by(100)
        .flat_map(|millis| round.playback_at(at(millis)))
        .collect()
}

/// The judgements among `events`, in order.
fn judgements(events: &[RoundEvent]) -> Vec<Judgement> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged { judgement, .. } => Some(*judgement),
            _ => None,
        })
        .collect()
}

/// The move outcomes among `events`, in order.
fn outcomes(events: &[RoundEvent]) -> Vec<MoveOutcome> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged { judgement, .. } => Some(MoveOutcome::Judged(*judgement)),
            RoundEvent::MoveUnseen { .. } => Some(MoveOutcome::Unseen),
            _ => None,
        })
        .collect()
}

/// The moves with an outcome among `events`, judged or unseen, in order.
fn judged_moves(events: &[RoundEvent]) -> Vec<Move> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged { dance_move, .. }
            | RoundEvent::MoveUnseen { dance_move, .. } => Some(*dance_move),
            _ => None,
        })
        .collect()
}

/// The moves skipped among `events`, in order.
fn skipped_moves(events: &[RoundEvent]) -> Vec<Move> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveSkipped { dance_move } => Some(*dance_move),
            _ => None,
        })
        .collect()
}

/// The scorecard of the one player of `round`.
fn card_of(round: &Round) -> Scorecard {
    round.scorecard(Player::FIRST).unwrap()
}

fn finished_count(events: &[RoundEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, RoundEvent::Finished { .. }))
        .count()
}

/// A round in each phase, with a three-second countdown.
fn round_in(phase: RoundPhase) -> Round {
    let counting_down = || {
        Round::new(
            arms_up_all_along(),
            &segments(&[(2_000, 5_000)]),
            settings().with_countdown(CountdownDuration::DEFAULT),
            PlayerCount::ONE,
        )
        .unwrap()
    };
    let playing = || {
        let mut round = counting_down();
        round.advance_countdown(Duration::from_secs(3));
        round
    };
    let mut round = match phase {
        RoundPhase::Countdown => return counting_down(),
        RoundPhase::Playing => return playing(),
        _ => playing(),
    };
    match phase {
        RoundPhase::Paused => {
            round.pause().unwrap();
        }
        RoundPhase::Finished => {
            round.end_playback().unwrap();
        }
        _ => {
            round.stop().unwrap();
        }
    }
    assert_eq!(round.phase(), phase);
    round
}

// Setting up a round.

#[test]
fn starts_counting_down_with_an_empty_scorecard() {
    let round = Round::new(
        arms_up_all_along(),
        &segments(&[(2_000, 5_000)]),
        settings(),
        PlayerCount::ONE,
    )
    .unwrap();
    assert_eq!(round.phase(), RoundPhase::Countdown);
    assert_eq!(card_of(&round), Scorecard::new());
    assert_eq!(round.settings(), &settings());
}

#[test]
fn splits_the_dance_segments_into_moves() {
    let round = Round::new(
        arms_up_all_along(),
        &segments(&[(1_000, 3_000), (6_000, 7_000)]),
        settings(),
        PlayerCount::ONE,
    )
    .unwrap();
    let starts: Vec<Timestamp> = round.moves().iter().map(|m| m.start()).collect();
    assert_eq!(starts, [at(1_000), at(2_000), at(6_000)]);
}

#[test]
fn refuses_a_round_with_no_dance_segment() {
    let nothing_danced = DanceSegments::none(ten_second_video());
    assert_eq!(
        Round::new(
            arms_up_all_along(),
            &nothing_danced,
            settings(),
            PlayerCount::ONE
        ),
        Err(RoundError::NoDanceSegment)
    );
}

#[test]
fn refuses_dance_segments_of_another_video() {
    let other_video = VideoInfo::new(Duration::from_secs(20), FrameRate::new(25.0).unwrap());
    let other_segments = DanceSegments::new(
        other_video,
        vec![DanceSegment::new(at(2_000), at(5_000)).unwrap()],
    )
    .unwrap();
    assert_eq!(
        Round::new(
            arms_up_all_along(),
            &other_segments,
            settings(),
            PlayerCount::ONE
        ),
        Err(RoundError::SegmentsOfAnotherVideo {
            segments: Duration::from_secs(20),
            choreography: Duration::from_secs(10),
        })
    );
}

#[test]
fn checks_the_video_before_the_dance_segments() {
    let other_video = VideoInfo::new(Duration::from_secs(20), FrameRate::new(25.0).unwrap());
    assert!(matches!(
        Round::new(
            arms_up_all_along(),
            &DanceSegments::none(other_video),
            settings(),
            PlayerCount::ONE,
        ),
        Err(RoundError::SegmentsOfAnotherVideo { .. })
    ));
}

#[test]
fn explains_why_a_round_cannot_be_set_up() {
    assert_eq!(
        RoundError::NoDanceSegment.to_string(),
        "nothing in the video is danced: set a dance trim to choose what to dance"
    );
    assert_eq!(
        RoundError::SegmentsOfAnotherVideo {
            segments: Duration::from_secs(20),
            choreography: Duration::from_secs(10),
        }
        .to_string(),
        "the dance segments belong to a video of 20s, but the choreography's video lasts 10s"
    );
}

// Countdown.

#[test]
fn announces_each_second_of_the_countdown_then_starts_playing() {
    let mut round = round_in(RoundPhase::Countdown);
    assert_eq!(
        round.advance_countdown(Duration::ZERO),
        [RoundEvent::CountdownTick { seconds_left: 3 }]
    );
    assert_eq!(round.advance_countdown(ms(500)), []);
    assert_eq!(
        round.advance_countdown(ms(1_000)),
        [RoundEvent::CountdownTick { seconds_left: 2 }]
    );
    assert_eq!(
        round.advance_countdown(ms(2_999)),
        [RoundEvent::CountdownTick { seconds_left: 1 }]
    );
    assert_eq!(round.phase(), RoundPhase::Countdown);
    assert_eq!(
        round.advance_countdown(ms(3_000)),
        [RoundEvent::CountdownFinished]
    );
    assert_eq!(round.phase(), RoundPhase::Playing);
}

#[test]
fn announces_only_the_current_second_when_the_countdown_jumps() {
    let mut round = round_in(RoundPhase::Countdown);
    assert_eq!(
        round.advance_countdown(ms(2_500)),
        [RoundEvent::CountdownTick { seconds_left: 1 }]
    );
}

#[test]
fn never_counts_back_up() {
    let mut round = round_in(RoundPhase::Countdown);
    round.advance_countdown(ms(1_500));
    assert_eq!(round.advance_countdown(ms(100)), []);
    assert_eq!(round.phase(), RoundPhase::Countdown);
}

#[test]
fn starts_playing_at_once_without_a_countdown() {
    let mut round = Round::new(
        arms_up_all_along(),
        &segments(&[(2_000, 5_000)]),
        settings(),
        PlayerCount::ONE,
    )
    .unwrap();
    assert_eq!(
        round.advance_countdown(Duration::ZERO),
        [RoundEvent::CountdownFinished]
    );
    assert_eq!(round.phase(), RoundPhase::Playing);
}

#[test]
fn starts_playing_when_the_countdown_is_long_over() {
    let mut round = round_in(RoundPhase::Countdown);
    assert_eq!(
        round.advance_countdown(Duration::MAX),
        [RoundEvent::CountdownFinished]
    );
}

#[test]
fn ignores_the_countdown_once_playing() {
    let mut round = round_in(RoundPhase::Playing);
    assert_eq!(round.advance_countdown(Duration::ZERO), []);
    assert_eq!(round.phase(), RoundPhase::Playing);
}

#[test]
fn ignores_playback_and_poses_during_the_countdown() {
    let mut round = round_in(RoundPhase::Countdown);
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(2_000), arms_up()));
    assert_eq!(round.playback_at(at(9_000)), []);
    assert_eq!(round.advance_pose_watermark(at(9_000)), []);
    assert_eq!(round.buffered_pose_count(), 0);
    assert_eq!(round.phase(), RoundPhase::Countdown);
}

// Playing a full round.

#[test]
fn judges_every_move_of_a_full_round() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &arms_up());
    assert_eq!(judgements(&events), [Judgement::Perfect; 3]);
    assert_eq!(judged_moves(&events), round.moves());
    assert_eq!(round.phase(), RoundPhase::Finished);
    let card = card_of(&round);
    assert_eq!(card.score().points(), 300);
    assert_eq!(card.streak().moves(), 3);
    assert_eq!(card.best_streak().moves(), 3);
}

#[test]
fn reports_the_scorecard_with_each_judged_move() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &arms_up());
    let scores: Vec<(u32, u32)> = events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged { scorecard, .. } => {
                Some((scorecard.score().points(), scorecard.streak().moves()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(scores, [(100, 1), (200, 2), (300, 3)]);
}

#[test]
fn emits_round_finished_after_the_last_move() {
    let mut round = three_move_round();
    let before = dance(&mut round, 0, 5_500, &arms_up());
    assert_eq!(judgements(&before), [Judgement::Perfect; 2]);
    assert_eq!(finished_count(&before), 0);
    let last = round.moves()[2];
    let after = play(&mut round, 5_600, 5_600);
    let expected_card = card_of(&round);
    let [judged, RoundEvent::Finished { scorecards, .. }] = &after[..] else {
        panic!("{after:?}");
    };
    assert_eq!(
        judged,
        &RoundEvent::MoveJudged {
            dance_move: last,
            player: Player::FIRST,
            judgement: Judgement::Perfect,
            scorecard: expected_card,
        }
    );
    assert_eq!(*scorecards, round.scorecards());
}

#[test]
fn finishes_only_once() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 9_000, &arms_up());
    assert_eq!(finished_count(&events), 1);
    assert_eq!(round.playback_at(at(9_900)), []);
}

#[test]
fn judges_a_move_only_once_the_playback_passes_its_lag_window() {
    let mut round = three_move_round();
    // The first move, [2 s, 3 s), is judgeable from 3.5 s with the default lag tolerance.
    assert_eq!(dance(&mut round, 0, 3_500, &arms_up()), []);
    assert_eq!(
        judgements(&play(&mut round, 3_501, 3_501)),
        [Judgement::Perfect]
    );
}

// The judging delay.

#[test]
fn waits_for_the_poses_still_in_the_pipeline_before_judging() {
    let mut round = three_move_round();
    // The pipeline is 300 ms late: the frames captured up to 3.3 s have come out of it, while
    // the playback reached 3.6 s, past the first move's lag-tolerance window.
    for millis in (0..=3_300).step_by(100) {
        round.add_player_pose(Player::FIRST, PlayerPose::new(at(millis), arms_up()));
        assert_eq!(round.advance_pose_watermark(at(millis)), []);
    }
    assert_eq!(play_without_frames(&mut round, 0, 3_600), []);
    // The late poses captured inside the window still come, and count.
    for millis in [3_400, 3_500] {
        round.add_player_pose(Player::FIRST, PlayerPose::new(at(millis), arms_up()));
        assert_eq!(round.advance_pose_watermark(at(millis)), []);
    }
    // The first frame captured after the window judges the move at once.
    let events = round.advance_pose_watermark(at(3_600));
    assert_eq!(judgements(&events), [Judgement::Perfect]);
    assert_eq!(judged_moves(&events), [round.moves()[0]]);
}

#[test]
fn counts_a_late_pose_that_alone_makes_the_move() {
    // A single reference pose, at 2 s, inside the move [2 s, 3 s).
    let choreography = choreography_of(|millis| (millis == 2_000).then(arms_up));
    let mut round = playing_round(choreography, &[(2_000, 3_000)]);
    play(&mut round, 0, 2_300);
    play_without_frames(&mut round, 2_400, 3_900);
    // The only pose in the window of the reference pose, captured at 2.4 s, arrives last.
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(2_400), arms_up()));
    let events = round.advance_pose_watermark(at(3_600));
    assert_eq!(judgements(&events), [Judgement::Perfect]);
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn judges_after_the_maximum_judging_delay_when_the_camera_stalls() {
    let mut round = three_move_round();
    // Frames stop coming at 2.5 s. The first move is judgeable from 3.5 s; without frames, it
    // waits for the maximum judging delay of playback, up to 4.5 s.
    dance(&mut round, 0, 2_500, &arms_up());
    assert_eq!(play_without_frames(&mut round, 2_600, 4_500), []);
    let events = play_without_frames(&mut round, 4_501, 4_501);
    // Judged from the poses that came: half of the move.
    assert_eq!(judgements(&events), [Judgement::Ok]);
    assert_eq!(judged_moves(&events), [round.moves()[0]]);
}

#[test]
fn judges_at_the_latest_after_the_maximum_delay_however_late_the_pipeline() {
    let mut round = three_move_round();
    // The pipeline is 1.5 s late, longer than the maximum judging delay.
    let mut judged_at = Vec::new();
    for millis in (0..=7_000).step_by(100) {
        let captured = millis - millis.min(1_500);
        round.add_player_pose(Player::FIRST, PlayerPose::new(at(captured), arms_up()));
        let mut events = round.advance_pose_watermark(at(captured));
        events.extend(round.playback_at(at(millis)));
        judged_at.extend(judged_moves(&events).iter().map(|_| millis));
    }
    // Each move is judged 1 s of playback after its lag-tolerance window: 4.6, 5.6, 6.6 s.
    assert_eq!(judged_at, [4_600, 5_600, 6_600]);
}

#[test]
fn never_judges_on_the_watermark_before_the_playback_passes_the_window() {
    let mut round = three_move_round();
    play(&mut round, 0, 3_000);
    // A frame stamped past the window, while the video is still reported at 3 s: the video
    // may have stalled behind the playback clock.
    assert_eq!(round.advance_pose_watermark(at(3_600)), []);
    assert_eq!(
        outcomes(&round.playback_at(at(3_501))),
        [MoveOutcome::Unseen]
    );
}

#[test]
fn never_moves_the_watermark_back() {
    let mut round = three_move_round();
    play_without_frames(&mut round, 0, 3_600);
    assert_eq!(round.advance_pose_watermark(at(3_400)), []);
    // An earlier watermark changes nothing; a later one judges.
    assert_eq!(round.advance_pose_watermark(at(3_000)), []);
    assert_eq!(round.advance_pose_watermark(at(3_400)), []);
    assert_eq!(outcomes(&round.advance_pose_watermark(at(3_501))).len(), 1);
}

#[test]
fn starts_the_watermark_again_after_a_seek_back() {
    let mut round = three_move_round();
    play(&mut round, 0, 3_000);
    // Frames stamped ahead of the playback reported so far.
    assert_eq!(round.advance_pose_watermark(at(4_600)), []);
    round.seek(at(1_000)).unwrap();
    // That watermark belonged to the playback before the seek: the second move, [3 s, 4 s),
    // waits for frames of the new playback.
    assert_eq!(play_without_frames(&mut round, 1_000, 4_600), []);
    let events = round.advance_pose_watermark(at(4_600));
    assert_eq!(judged_moves(&events), [round.moves()[1]]);
}

#[test]
fn judges_at_the_end_of_the_video_once_frames_reach_it() {
    // The last move, [9 s, 10 s), would be judgeable from 10.5 s: after the video ends.
    let mut round = playing_round(arms_up_all_along(), &[(7_000, 10_000)]);
    dance(&mut round, 0, 9_900, &arms_up());
    assert_eq!(play_without_frames(&mut round, 10_000, 10_000), []);
    let events = round.advance_pose_watermark(at(10_000));
    assert_eq!(judgements(&events), [Judgement::Perfect]);
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn ignores_the_watermark_during_the_countdown_and_once_over() {
    for phase in [
        RoundPhase::Countdown,
        RoundPhase::Finished,
        RoundPhase::Stopped,
    ] {
        let mut round = round_in(phase);
        assert_eq!(round.advance_pose_watermark(at(9_000)), []);
        assert_eq!(round.phase(), phase);
    }
}

#[test]
fn judges_a_miss_when_the_player_does_the_opposite() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &opposite_of_arms_up());
    assert_eq!(judgements(&events), [Judgement::Miss; 3]);
    assert_eq!(card_of(&round).score(), Score::ZERO);
    assert_eq!(card_of(&round).best_streak(), Streak::ZERO);
}

#[test]
fn reports_every_move_unseen_when_no_pose_arrives() {
    let mut round = three_move_round();
    let events = play(&mut round, 0, 6_000);
    assert_eq!(judgements(&events), []);
    assert_eq!(outcomes(&events), [MoveOutcome::Unseen; 3]);
    assert_eq!(finished_count(&events), 1);
    let card = card_of(&round);
    assert_eq!(card.score(), Score::ZERO);
    assert_eq!((card.judged_moves(), card.unseen_moves()), (0, 3));
    assert!(card.is_absent());
}

#[test]
fn reports_the_unseen_move_with_the_scorecard_that_records_it() {
    let mut round = three_move_round();
    let events = play(&mut round, 0, 3_600);
    let [
        RoundEvent::MoveUnseen {
            dance_move,
            player,
            scorecard,
        },
    ] = events[..]
    else {
        panic!("{events:?}");
    };
    assert_eq!(dance_move, round.moves()[0]);
    assert_eq!(player, Player::FIRST);
    assert_eq!(scorecard, card_of(&round));
    assert_eq!(scorecard.unseen_moves(), 1);
}

#[test]
fn judges_a_player_who_is_lost_for_a_moment_inside_the_move_window() {
    let mut round = three_move_round();
    // Seen every 100 ms, except for 600 ms in the middle of each move: a short detector miss.
    let mut events = Vec::new();
    for millis in (0..=6_000).step_by(100) {
        if !(200..800).contains(&(millis % 1_000)) {
            round.add_player_pose(Player::FIRST, PlayerPose::new(at(millis), arms_up()));
        }
        events.extend(frame_then_playback(&mut round, millis));
    }
    assert_eq!(
        outcomes(&events),
        [MoveOutcome::Judged(Judgement::Perfect); 3]
    );
}

#[test]
fn judges_moves_at_the_end_of_the_video_even_before_their_lag_window_closes() {
    // The last move, [9 s, 10 s), would be judgeable from 10.5 s: after the video ends.
    let mut round = playing_round(arms_up_all_along(), &[(7_000, 10_000)]);
    let events = dance(&mut round, 0, 10_000, &arms_up());
    assert_eq!(judgements(&events), [Judgement::Perfect; 3]);
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn finishes_when_the_playback_ends_judging_every_move_left() {
    let mut round = playing_round(arms_up_all_along(), &[(7_000, 10_000)]);
    let before = dance(&mut round, 0, 9_900, &arms_up());
    assert_eq!(judgements(&before), [Judgement::Perfect; 2]);
    let after = round.end_playback().unwrap();
    assert_eq!(judgements(&after), [Judgement::Perfect]);
    assert_eq!(finished_count(&after), 1);
    assert_eq!(round.phase(), RoundPhase::Finished);
}

#[test]
fn reports_the_moves_never_played_as_unseen_when_the_playback_ends_early() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_900, &arms_up());
    let events = round.end_playback().unwrap();
    assert_eq!(
        outcomes(&events),
        [
            MoveOutcome::Judged(Judgement::Perfect),
            MoveOutcome::Unseen,
            MoveOutcome::Unseen
        ]
    );
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn finishes_with_an_empty_scorecard_when_no_move_has_a_reference_pose() {
    // The only reference pose is in the intro; the dance segment holds only gaps.
    let choreography = choreography_of(|millis| (millis == 0).then(arms_up));
    let mut round = playing_round(choreography, &[(2_000, 5_000)]);
    let events = dance(&mut round, 0, 6_000, &arms_up());
    assert_eq!(judgements(&events), []);
    assert_eq!(
        events,
        [RoundEvent::Finished {
            scorecards: Scorecards::new(PlayerCount::ONE),
            best_moments: BestMoments::new(),
        }]
    );
}

#[test]
fn keeps_a_streak_across_dance_segments() {
    let mut round = playing_round(arms_up_all_along(), &[(1_000, 2_000), (6_000, 7_000)]);
    let events = dance(&mut round, 0, 8_000, &arms_up());
    assert_eq!(judgements(&events), [Judgement::Perfect; 2]);
    assert_eq!(card_of(&round).streak().moves(), 2);
}

#[test]
fn judges_with_the_reference_mirrored_when_set() {
    let reference = || choreography_of(|_| Some(left_arm_up()));
    let mut mirrored = playing_round_with(
        reference(),
        &[(2_000, 3_000)],
        settings().with_mirroring(ReferenceMirroring::Mirrored),
    );
    let mut as_is = playing_round_with(
        reference(),
        &[(2_000, 3_000)],
        settings().with_mirroring(ReferenceMirroring::AsIs),
    );
    assert_eq!(
        judgements(&dance(&mut mirrored, 0, 4_000, &right_arm_up())),
        [Judgement::Perfect]
    );
    assert_ne!(
        judgements(&dance(&mut as_is, 0, 4_000, &right_arm_up())),
        [Judgement::Perfect]
    );
}

// Player poses.

#[test]
fn counts_poses_that_arrive_late_within_the_lag_tolerance() {
    let mut round = three_move_round();
    // The playback has passed the first move, but its lag-tolerance window is still open.
    assert_eq!(play(&mut round, 0, 3_400), []);
    for millis in (2_000..3_000).step_by(100) {
        round.add_player_pose(Player::FIRST, PlayerPose::new(at(millis), arms_up()));
    }
    assert_eq!(
        judgements(&play(&mut round, 3_600, 3_600)),
        [Judgement::Perfect]
    );
}

#[test]
fn counts_poses_that_arrive_out_of_order() {
    let mut round = three_move_round();
    play(&mut round, 0, 3_000);
    for millis in (20..30).rev().map(|tenth: u64| tenth * 100) {
        round.add_player_pose(Player::FIRST, PlayerPose::new(at(millis), arms_up()));
    }
    assert_eq!(
        judgements(&play(&mut round, 3_600, 3_600)),
        [Judgement::Perfect]
    );
}

#[test]
fn drops_poses_that_arrive_after_their_move_was_judged() {
    let mut round = three_move_round();
    assert_eq!(outcomes(&play(&mut round, 0, 3_600)), [MoveOutcome::Unseen]);
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(2_500), arms_up()));
    assert_eq!(round.buffered_pose_count(), 0);
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(3_000), arms_up()));
    assert_eq!(round.buffered_pose_count(), 1);
}

#[test]
fn drops_poses_before_the_first_move_and_after_the_last_window() {
    let mut round = three_move_round();
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(1_999), arms_up()));
    // The last move ends at 5 s, and its lag-tolerance window at 5.5 s.
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(5_501), arms_up()));
    assert_eq!(round.buffered_pose_count(), 0);
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(2_000), arms_up()));
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(5_500), arms_up()));
    assert_eq!(round.buffered_pose_count(), 2);
}

#[test]
fn keeps_the_pose_buffer_as_short_as_a_move_and_its_lag_window() {
    let mut round = playing_round(arms_up_all_along(), &[(1_000, 9_000)]);
    let mut longest = 0;
    for millis in (0..=10_000).step_by(100) {
        round.add_player_pose(Player::FIRST, PlayerPose::new(at(millis), arms_up()));
        frame_then_playback(&mut round, millis);
        longest = longest.max(round.buffered_pose_count());
    }
    // One move of 1 s and a lag tolerance of 0.5 s, at 10 poses per second.
    assert!(longest <= 16, "the buffer held {longest} poses");
    assert_eq!(round.phase(), RoundPhase::Finished);
    assert_eq!(card_of(&round).score().points(), 800);
}

// Pause and resume.

#[test]
fn pauses_and_resumes_where_it_was() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_900, &arms_up());
    assert_eq!(round.pause(), Ok(vec![RoundEvent::Paused]));
    assert_eq!(round.phase(), RoundPhase::Paused);
    assert_eq!(round.resume(), Ok(vec![RoundEvent::Resumed]));
    assert_eq!(round.phase(), RoundPhase::Playing);
    let events = dance(&mut round, 3_000, 6_000, &arms_up());
    assert_eq!(judgements(&events), [Judgement::Perfect; 3]);
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn ignores_the_playback_time_while_paused() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_400, &arms_up());
    round.pause().unwrap();
    assert_eq!(round.playback_at(at(9_000)), []);
    assert_eq!(round.phase(), RoundPhase::Paused);
}

#[test]
fn takes_the_poses_captured_before_a_pause_that_come_after_it() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_400, &arms_up());
    let buffered = round.buffered_pose_count();
    round.pause().unwrap();
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(2_500), arms_up()));
    assert_eq!(round.buffered_pose_count(), buffered + 1);
    assert_eq!(round.phase(), RoundPhase::Paused);
}

#[test]
fn judges_while_paused_once_the_poses_captured_before_the_pause_are_in() {
    let mut round = three_move_round();
    // Paused at 3.6 s, past the first move's window, before its last poses came out.
    dance(&mut round, 0, 3_400, &arms_up());
    play_without_frames(&mut round, 3_500, 3_600);
    round.pause().unwrap();
    round.add_player_pose(Player::FIRST, PlayerPose::new(at(3_500), arms_up()));
    assert_eq!(round.advance_pose_watermark(at(3_500)), []);
    let events = round.advance_pose_watermark(at(3_550));
    assert_eq!(judgements(&events), [Judgement::Perfect]);
    assert_eq!(round.phase(), RoundPhase::Paused);
}

// Stop.

#[test]
fn stops_mid_round_with_the_scorecard_so_far() {
    let mut round = three_move_round();
    assert_eq!(
        judgements(&dance(&mut round, 0, 3_600, &arms_up())),
        [Judgement::Perfect]
    );
    let card = card_of(&round);
    assert_eq!(card.score().points(), 100);
    assert_eq!(
        round.stop(),
        Ok(vec![RoundEvent::Stopped {
            scorecards: round.scorecards()
        }])
    );
    assert_eq!(round.phase(), RoundPhase::Stopped);
    assert_eq!(dance(&mut round, 3_700, 9_000, &arms_up()), []);
    assert_eq!(card_of(&round), card);
}

#[test]
fn stops_during_the_countdown_and_while_paused() {
    for phase in [RoundPhase::Countdown, RoundPhase::Paused] {
        let mut round = round_in(phase);
        assert_eq!(
            round.stop(),
            Ok(vec![RoundEvent::Stopped {
                scorecards: Scorecards::new(PlayerCount::ONE)
            }])
        );
        assert_eq!(round.phase(), RoundPhase::Stopped);
    }
}

// Seeking.

#[test]
fn never_judges_a_move_twice_after_seeking_back() {
    let mut round = three_move_round();
    assert_eq!(
        judgements(&dance(&mut round, 0, 3_600, &arms_up())),
        [Judgement::Perfect]
    );
    assert_eq!(round.seek(at(1_000)), Ok(vec![]));
    let events = dance(&mut round, 1_000, 6_000, &opposite_of_arms_up());
    assert_eq!(judged_moves(&events), round.moves()[1..]);
    assert_eq!(judgements(&events), [Judgement::Miss; 2]);
    assert_eq!(card_of(&round).score().points(), 100);
    assert_eq!(card_of(&round).best_streak().moves(), 1);
}

#[test]
fn judges_the_moves_fully_played_before_a_seek_at_once() {
    let mut round = three_move_round();
    // The first move is fully played, but its lag-tolerance window is still open.
    assert_eq!(dance(&mut round, 0, 3_200, &arms_up()), []);
    let events = round.seek(at(1_000)).unwrap();
    assert_eq!(judgements(&events), [Judgement::Perfect]);
    assert_eq!(judged_moves(&events), [round.moves()[0]]);
}

#[test]
fn skips_the_move_a_seek_back_jumps_into() {
    let mut round = three_move_round();
    dance(&mut round, 0, 3_600, &arms_up());
    // The second move, [3 s, 4 s), was partly played and cannot be played whole from 3.2 s.
    let events = round.seek(at(3_200)).unwrap();
    assert_eq!(skipped_moves(&events), [round.moves()[1]]);
    let rest = dance(&mut round, 3_200, 6_000, &arms_up());
    assert_eq!(judged_moves(&rest), [round.moves()[2]]);
    assert_eq!(card_of(&round).streak().moves(), 2);
}

#[test]
fn handles_a_playback_time_going_backwards_as_a_seek() {
    let mut round = three_move_round();
    dance(&mut round, 0, 3_600, &arms_up());
    assert_eq!(round.playback_at(at(1_000)), []);
    assert_eq!(round.buffered_pose_count(), 0);
    let events = dance(&mut round, 1_000, 6_000, &arms_up());
    assert_eq!(judged_moves(&events), round.moves()[1..]);
}

#[test]
fn skips_the_moves_a_seek_forward_jumps_over_or_into() {
    // Six moves, from [2 s, 3 s) to [7 s, 8 s).
    let mut round = playing_round(arms_up_all_along(), &[(2_000, 8_000)]);
    dance(&mut round, 0, 3_600, &arms_up());
    let events = round.seek(at(5_000)).unwrap();
    // [3 s, 4 s) was only partly played, [4 s, 5 s) not at all; [5 s, 6 s) starts at 5 s.
    assert_eq!(skipped_moves(&events), round.moves()[1..3]);
    assert_eq!(judgements(&events), []);
    let rest = dance(&mut round, 5_000, 9_000, &arms_up());
    assert_eq!(judged_moves(&rest), round.moves()[3..]);
    // Skipped moves leave the streak as it is.
    assert_eq!(card_of(&round).streak().moves(), 4);
    assert_eq!(card_of(&round).score().points(), 400);
}

#[test]
fn drops_the_buffered_poses_on_a_seek() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_500, &arms_up());
    assert!(round.buffered_pose_count() > 0);
    round.seek(at(2_000)).unwrap();
    assert_eq!(round.buffered_pose_count(), 0);
}

#[test]
fn changes_nothing_when_seeking_to_the_current_playback_time() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_500, &arms_up());
    let buffered = round.buffered_pose_count();
    assert_eq!(round.seek(at(2_500)), Ok(vec![]));
    assert_eq!(round.buffered_pose_count(), buffered);
    let events = dance(&mut round, 2_600, 6_000, &arms_up());
    assert_eq!(judgements(&events), [Judgement::Perfect; 3]);
}

#[test]
fn finishes_when_a_seek_jumps_past_the_last_move() {
    let mut round = three_move_round();
    dance(&mut round, 0, 3_200, &arms_up());
    let events = round.seek(at(9_000)).unwrap();
    assert_eq!(judgements(&events), [Judgement::Perfect]);
    assert_eq!(skipped_moves(&events), round.moves()[1..]);
    let Some(RoundEvent::Finished { scorecards, .. }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(*scorecards, round.scorecards());
    assert_eq!(round.phase(), RoundPhase::Finished);
}

#[test]
fn stays_paused_when_seeking_while_paused() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_500, &arms_up());
    round.pause().unwrap();
    // Back before the first move, which was only partly played: it is played again whole.
    assert_eq!(round.seek(at(1_000)), Ok(vec![]));
    assert_eq!(round.phase(), RoundPhase::Paused);
    round.resume().unwrap();
    let events = dance(&mut round, 1_000, 6_000, &arms_up());
    assert_eq!(judged_moves(&events), round.moves());
}

// Invalid transitions.

#[test]
fn rejects_commands_the_phase_does_not_accept_and_stays_in_it() {
    type Command = fn(&mut Round) -> Result<Vec<RoundEvent>, InvalidTransition>;
    let commands: [(RoundCommand, Command); 5] = [
        (RoundCommand::Pause, Round::pause),
        (RoundCommand::Resume, Round::resume),
        (RoundCommand::Seek, |round| round.seek(at(1_000))),
        (RoundCommand::EndPlayback, Round::end_playback),
        (RoundCommand::Stop, Round::stop),
    ];
    let rejected = [
        (
            RoundPhase::Countdown,
            &[
                RoundCommand::Pause,
                RoundCommand::Resume,
                RoundCommand::Seek,
                RoundCommand::EndPlayback,
            ][..],
        ),
        (RoundPhase::Playing, &[RoundCommand::Resume][..]),
        (
            RoundPhase::Paused,
            &[RoundCommand::Pause, RoundCommand::EndPlayback][..],
        ),
        (
            RoundPhase::Finished,
            &[
                RoundCommand::Pause,
                RoundCommand::Resume,
                RoundCommand::Seek,
                RoundCommand::EndPlayback,
                RoundCommand::Stop,
            ][..],
        ),
        (
            RoundPhase::Stopped,
            &[
                RoundCommand::Pause,
                RoundCommand::Resume,
                RoundCommand::Seek,
                RoundCommand::EndPlayback,
                RoundCommand::Stop,
            ][..],
        ),
    ];
    for (phase, commands_rejected) in rejected {
        for &command in commands_rejected {
            let mut round = round_in(phase);
            let scorecard = card_of(&round);
            let run = commands
                .iter()
                .find(|(candidate, _)| *candidate == command)
                .unwrap()
                .1;
            assert_eq!(
                run(&mut round),
                Err(InvalidTransition { command, phase }),
                "{command} should be rejected while {phase}"
            );
            assert_eq!(round.phase(), phase);
            assert_eq!(card_of(&round), scorecard);
        }
    }
}

#[test]
fn ignores_reports_once_finished_or_stopped() {
    for phase in [RoundPhase::Finished, RoundPhase::Stopped] {
        let mut round = round_in(phase);
        round.add_player_pose(Player::FIRST, PlayerPose::new(at(2_000), arms_up()));
        assert_eq!(round.playback_at(at(2_000)), []);
        assert_eq!(round.advance_pose_watermark(at(2_000)), []);
        assert_eq!(round.advance_countdown(Duration::ZERO), []);
        assert_eq!(round.buffered_pose_count(), 0);
        assert_eq!(round.phase(), phase);
    }
}

#[test]
fn explains_a_rejected_command() {
    let error = InvalidTransition {
        command: RoundCommand::EndPlayback,
        phase: RoundPhase::Countdown,
    };
    assert_eq!(
        error.to_string(),
        "cannot end the playback of a round that is counting down"
    );
    assert_eq!(
        InvalidTransition {
            command: RoundCommand::Resume,
            phase: RoundPhase::Playing,
        }
        .to_string(),
        "cannot resume a round that is playing"
    );
}

#[test]
fn names_every_phase_and_command() {
    let phases: Vec<String> = [
        RoundPhase::Countdown,
        RoundPhase::Playing,
        RoundPhase::Paused,
        RoundPhase::Finished,
        RoundPhase::Stopped,
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    assert_eq!(
        phases,
        ["counting down", "playing", "paused", "finished", "stopped"]
    );
    let commands: Vec<String> = [
        RoundCommand::Pause,
        RoundCommand::Resume,
        RoundCommand::Seek,
        RoundCommand::EndPlayback,
        RoundCommand::Stop,
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    assert_eq!(
        commands,
        ["pause", "resume", "seek", "end the playback of", "stop"]
    );
}

// Several players.

fn players(count: u8) -> PlayerCount {
    PlayerCount::new(count).unwrap()
}

fn player(index: u8) -> Player {
    PlayerCount::MAX.player(index).unwrap()
}

/// A playing round of `count` players over moves [2, 3), [3, 4) and [4, 5), with both arms up
/// all along.
fn round_of(count: u8) -> Round {
    let mut round = Round::new(
        arms_up_all_along(),
        &segments(&[(2_000, 5_000)]),
        settings(),
        players(count),
    )
    .unwrap();
    round.advance_countdown(Duration::ZERO);
    round
}

/// A player and the pose they strike at each time, if any.
type Dancer<'a> = (Player, &'a dyn Fn(u64) -> Option<Pose>);

/// Every 100 ms from `from_ms` to `to_ms` included, each player of `dancers` strikes the pose
/// that `pose_at` gives them at that time, if any, then the playback reaches that time.
fn dance_together(
    round: &mut Round,
    from_ms: u64,
    to_ms: u64,
    dancers: &[Dancer<'_>],
) -> Vec<RoundEvent> {
    (from_ms..=to_ms)
        .step_by(100)
        .flat_map(|millis| {
            for (dancer, pose_at) in dancers {
                if let Some(pose) = pose_at(millis) {
                    round.add_player_pose(*dancer, PlayerPose::new(at(millis), pose));
                }
            }
            frame_then_playback(round, millis)
        })
        .collect()
}

/// The judged player and judgement of each move judged among `events`, in order.
fn judged(events: &[RoundEvent]) -> Vec<(u64, u8, Judgement)> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged {
                dance_move,
                player,
                judgement,
                ..
            } => Some((
                dance_move.start().offset().as_secs(),
                player.number(),
                *judgement,
            )),
            _ => None,
        })
        .collect()
}

fn always(pose: fn() -> Pose) -> impl Fn(u64) -> Option<Pose> {
    move |_| Some(pose())
}

#[test]
fn starts_with_an_empty_scorecard_for_every_player() {
    let round = round_of(4);
    assert_eq!(round.players(), players(4));
    assert_eq!(round.scorecards(), Scorecards::new(players(4)));
    assert_eq!(round.scorecard(player(3)), Some(Scorecard::new()));
    assert_eq!(round_of(2).scorecard(player(2)), None);
}

#[test]
fn judges_every_player_on_every_move_from_their_own_poses() {
    use Judgement::{Miss, Perfect};
    let mut round = round_of(2);
    let copying = always(arms_up);
    let opposite = always(opposite_of_arms_up);
    let events = dance_together(
        &mut round,
        0,
        6_000,
        &[(player(0), &copying), (player(1), &opposite)],
    );
    assert_eq!(
        judged(&events),
        [
            (2, 1, Perfect),
            (2, 2, Miss),
            (3, 1, Perfect),
            (3, 2, Miss),
            (4, 1, Perfect),
            (4, 2, Miss),
        ]
    );
    assert_eq!(round.scorecard(player(0)).unwrap().score().points(), 300);
    assert_eq!(round.scorecard(player(1)).unwrap().score(), Score::ZERO);
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn reports_each_players_own_scorecard_with_their_judgement() {
    let mut round = round_of(2);
    let copying = always(arms_up);
    let events = dance_together(&mut round, 0, 3_600, &[(player(1), &copying)]);
    let cards: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged {
                player, scorecard, ..
            }
            | RoundEvent::MoveUnseen {
                player, scorecard, ..
            } => Some((player.number(), scorecard.score().points())),
            _ => None,
        })
        .collect();
    assert_eq!(cards, [(1, 0), (2, 100)]);
    assert_eq!(outcomes(&events)[0], MoveOutcome::Unseen);
}

/// The players a move was unseen for among `events`, with the move's start in seconds, in
/// order.
fn unseen(events: &[RoundEvent]) -> Vec<(u64, u8)> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveUnseen {
                dance_move, player, ..
            } => Some((dance_move.start().offset().as_secs(), player.number())),
            _ => None,
        })
        .collect()
}

#[test]
fn never_judges_a_player_out_of_view_and_reports_their_moves_unseen() {
    let mut round = round_of(3);
    let copying = always(arms_up);
    let events = dance_together(
        &mut round,
        0,
        6_000,
        &[(player(0), &copying), (player(2), &copying)],
    );
    assert!(judged(&events).iter().all(|(_, number, _)| *number != 2));
    assert_eq!(judged(&events).len(), 6);
    assert_eq!(unseen(&events), [(2, 2), (3, 2), (4, 2)]);
    let card = round.scorecard(player(1)).unwrap();
    assert!(card.is_absent());
    assert_eq!(card.unseen_moves(), 3);
}

#[test]
fn reports_the_outcomes_of_a_move_together_in_player_order() {
    let mut round = round_of(4);
    let copying = always(arms_up);
    let events = dance_together(
        &mut round,
        0,
        3_600,
        &[(player(1), &copying), (player(3), &copying)],
    );
    let players: Vec<u8> = events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged { player, .. } | RoundEvent::MoveUnseen { player, .. } => {
                Some(player.number())
            }
            _ => None,
        })
        .collect();
    assert_eq!(players, [1, 2, 3, 4]);
    assert_eq!(unseen(&events), [(2, 1), (2, 3)]);
}

#[test]
fn judges_a_player_who_comes_back_from_the_moves_they_dance_again() {
    let mut round = round_of(2);
    let copying = always(arms_up);
    // Player 2 is out of the frame during the first move window, and back for the others.
    let back = |millis: u64| (millis >= 3_600).then(arms_up);
    let events = dance_together(
        &mut round,
        0,
        6_000,
        &[(player(0), &copying), (player(1), &back)],
    );
    let second: Vec<_> = judged(&events)
        .into_iter()
        .filter(|(_, number, _)| *number == 2)
        .map(|(_, _, judgement)| judgement)
        .collect();
    assert_eq!(second, [Judgement::Perfect, Judgement::Perfect]);
    assert_eq!(unseen(&events), [(2, 2)]);
    let card = round.scorecard(player(1)).unwrap();
    assert_eq!((card.judged_moves(), card.unseen_moves()), (2, 1));
    assert_eq!(card.score().points(), 200);
}

#[test]
fn keeps_the_streak_of_a_player_who_leaves_and_comes_back() {
    let mut round = round_of(1);
    // Seen for the first move, away for the second move window, back for the third.
    let away = |millis: u64| (!(3_000..4_600).contains(&millis)).then(arms_up);
    let events = dance_together(&mut round, 0, 6_000, &[(player(0), &away)]);
    assert_eq!(
        outcomes(&events),
        [
            MoveOutcome::Judged(Judgement::Perfect),
            MoveOutcome::Unseen,
            MoveOutcome::Judged(Judgement::Perfect)
        ]
    );
    let card = round.scorecard(player(0)).unwrap();
    assert_eq!(card.streak().moves(), 2);
    assert_eq!(card.score().points(), 200);
}

#[test]
fn ignores_the_poses_of_someone_who_does_not_dance_the_round() {
    let mut round = round_of(2);
    round.playback_at(at(2_000));
    round.add_player_pose(player(2), PlayerPose::new(at(2_000), arms_up()));
    round.add_player_pose(player(3), PlayerPose::new(at(2_000), arms_up()));
    assert_eq!(round.buffered_pose_count(), 0);
    round.add_player_pose(player(1), PlayerPose::new(at(2_000), arms_up()));
    assert_eq!(round.buffered_pose_count(), 1);
}

#[test]
fn keeps_a_pose_buffer_per_player() {
    let mut round = round_of(4);
    round.playback_at(at(2_000));
    for index in 0..4 {
        for millis in [2_000, 2_100] {
            round.add_player_pose(player(index), PlayerPose::new(at(millis), arms_up()));
        }
    }
    assert_eq!(round.buffered_pose_count(), 8);
    // Once the first move is judged, the poses that can only match it are dropped for all.
    play(&mut round, 3_600, 3_600);
    assert_eq!(round.buffered_pose_count(), 0);
}

#[test]
fn counts_every_players_late_poses_before_judging_them_all() {
    use Judgement::Perfect;
    let mut round = round_of(4);
    play_without_frames(&mut round, 0, 3_700);
    // The frames of the whole first move come out of the pipeline after the playback passed
    // its window, with every player in view.
    for millis in (2_000..=3_500).step_by(100) {
        for index in 0..4 {
            round.add_player_pose(player(index), PlayerPose::new(at(millis), arms_up()));
        }
        assert_eq!(round.advance_pose_watermark(at(millis)), []);
    }
    let events = round.advance_pose_watermark(at(3_600));
    assert_eq!(
        judged(&events),
        [
            (2, 1, Perfect),
            (2, 2, Perfect),
            (2, 3, Perfect),
            (2, 4, Perfect)
        ]
    );
}

#[test]
fn judges_every_player_after_the_maximum_delay_when_the_camera_stalls() {
    let mut round = round_of(2);
    let copying = always(arms_up);
    dance_together(&mut round, 0, 3_000, &[(player(0), &copying)]);
    assert_eq!(play_without_frames(&mut round, 3_100, 4_500), []);
    let events = play_without_frames(&mut round, 4_600, 4_600);
    assert_eq!(judged(&events), [(2, 1, Judgement::Perfect)]);
    assert_eq!(unseen(&events), [(2, 2)]);
}

#[test]
fn judges_nobody_on_a_move_without_a_reference_pose() {
    let choreography = choreography_of(|millis| (millis == 0).then(arms_up));
    let mut round = Round::new(
        choreography,
        &segments(&[(2_000, 5_000)]),
        settings(),
        players(3),
    )
    .unwrap();
    round.advance_countdown(Duration::ZERO);
    let copying = always(arms_up);
    let events = dance_together(&mut round, 0, 6_000, &[(player(0), &copying)]);
    assert_eq!(
        events,
        [RoundEvent::Finished {
            scorecards: Scorecards::new(players(3)),
            best_moments: BestMoments::new(),
        }]
    );
}

#[test]
fn skips_a_move_once_for_every_player() {
    let mut round = round_of(2);
    let events = round.seek(at(3_500)).unwrap();
    assert_eq!(skipped_moves(&events), round.moves()[..2]);
    assert_eq!(judged(&events), []);
}

#[test]
fn never_judges_a_player_twice_on_a_move_after_seeking_back() {
    let mut round = round_of(2);
    let copying = always(arms_up);
    let both: [Dancer<'_>; 2] = [(player(0), &copying), (player(1), &copying)];
    let first = dance_together(&mut round, 0, 3_600, &both);
    assert_eq!(judged(&first).len(), 2);
    round.seek(at(1_000)).unwrap();
    let again = dance_together(&mut round, 1_000, 6_000, &both);
    let moves: Vec<_> = judged(&again).iter().map(|(start, _, _)| *start).collect();
    assert_eq!(moves, [3, 3, 4, 4]);
    for index in 0..2 {
        assert_eq!(
            round.scorecard(player(index)).unwrap().score().points(),
            300
        );
    }
}

#[test]
fn finishes_and_stops_with_the_scorecard_of_every_player() {
    let mut round = round_of(2);
    let copying = always(arms_up);
    let events = dance_together(&mut round, 0, 6_000, &[(player(1), &copying)]);
    let Some(RoundEvent::Finished { scorecards, .. }) = events.last() else {
        panic!("{events:?}");
    };
    let scores: Vec<_> = scorecards
        .iter()
        .map(|(player, card)| (player.number(), card.score().points()))
        .collect();
    assert_eq!(scores, [(1, 0), (2, 300)]);

    let mut stopped = round_of(3);
    dance_together(&mut stopped, 0, 3_600, &[(player(2), &copying)]);
    let Ok(events) = stopped.stop() else {
        panic!("the round should stop");
    };
    let [RoundEvent::Stopped { scorecards }] = events[..] else {
        panic!("{events:?}");
    };
    assert_eq!(scorecards.players(), players(3));
    assert_eq!(scorecards.get(player(2)).unwrap().score().points(), 100);
}

// Players dancing different parts.

/// The part of dancing `choreography` over the dance segments `ranges`.
fn part(choreography: Choreography, ranges: &[(u64, u64)]) -> Part {
    Part::new(choreography, segments(ranges)).unwrap()
}

/// A playing round of two players, player 1 dancing `first` and player 2 `second`.
fn round_of_parts(first: Part, second: Part) -> Round {
    let mut parts = [first, second].into_iter();
    let parts = PlayerParts::new(players(2), |_| parts.next().unwrap()).unwrap();
    let mut round = Round::with_parts(parts, settings()).unwrap();
    round.advance_countdown(Duration::ZERO);
    round
}

/// The player and outcome of each move with an outcome among `events`, by the move's start in
/// whole seconds, in order.
fn outcomes_by_player(events: &[RoundEvent]) -> Vec<(u64, u8, MoveOutcome)> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged {
                dance_move,
                player,
                judgement,
                ..
            } => Some((
                dance_move.start().offset().as_secs(),
                player.number(),
                MoveOutcome::Judged(*judgement),
            )),
            RoundEvent::MoveUnseen {
                dance_move, player, ..
            } => Some((
                dance_move.start().offset().as_secs(),
                player.number(),
                MoveOutcome::Unseen,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn judges_each_player_against_the_choreography_of_their_own_dancer() {
    use Judgement::{Miss, Perfect};
    // Two dancers with different, symmetric parts, so that the mirroring does not matter.
    let mut round = round_of_parts(
        part(choreography_of(|_| Some(arms_up())), &[(2_000, 4_000)]),
        part(
            choreography_of(|_| Some(opposite_of_arms_up())),
            &[(2_000, 4_000)],
        ),
    );
    let up = always(arms_up);
    let opposite = always(opposite_of_arms_up);
    let events = dance_together(
        &mut round,
        0,
        5_000,
        &[(player(0), &up), (player(1), &opposite)],
    );
    assert_eq!(
        judged(&events),
        [
            (2, 1, Perfect),
            (2, 2, Perfect),
            (3, 1, Perfect),
            (3, 2, Perfect)
        ]
    );

    let mut swapped = round_of_parts(
        part(choreography_of(|_| Some(arms_up())), &[(2_000, 3_000)]),
        part(
            choreography_of(|_| Some(opposite_of_arms_up())),
            &[(2_000, 3_000)],
        ),
    );
    let up = always(arms_up);
    let events = dance_together(
        &mut swapped,
        0,
        4_000,
        &[(player(0), &up), (player(1), &up)],
    );
    assert_eq!(
        judged(&events),
        [(2, 1, Perfect), (2, 2, Miss)],
        "player 2 copied player 1's dancer, not their own"
    );
}

#[test]
fn cuts_the_moves_from_every_players_dance_segments_together() {
    let round = round_of_parts(
        part(arms_up_all_along(), &[(2_000, 4_000)]),
        part(arms_up_all_along(), &[(3_000, 6_000), (8_000, 9_000)]),
    );
    let starts: Vec<u64> = round
        .moves()
        .iter()
        .map(|dance_move| dance_move.start().offset().as_secs())
        .collect();
    assert_eq!(starts, [2, 3, 4, 5, 8]);
    assert_eq!(
        round.segments(),
        &segments(&[(2_000, 6_000), (8_000, 9_000)])
    );
    assert_eq!(round.parts().players(), players(2));
}

#[test]
fn judges_a_player_only_on_the_moves_their_dancer_dances() {
    use Judgement::Perfect;
    let mut round = round_of_parts(
        part(arms_up_all_along(), &[(2_000, 4_000)]),
        part(arms_up_all_along(), &[(3_000, 5_000)]),
    );
    let up = always(arms_up);
    let events = dance_together(&mut round, 0, 6_000, &[(player(0), &up), (player(1), &up)]);
    assert_eq!(
        outcomes_by_player(&events),
        [
            (2, 1, MoveOutcome::Judged(Perfect)),
            (3, 1, MoveOutcome::Judged(Perfect)),
            (3, 2, MoveOutcome::Judged(Perfect)),
            (4, 2, MoveOutcome::Judged(Perfect)),
        ],
        "move 2 rests player 2, move 4 rests player 1"
    );
    let first = round.scorecard(player(0)).unwrap();
    let second = round.scorecard(player(1)).unwrap();
    assert_eq!((first.judged_moves(), first.unseen_moves()), (2, 0));
    assert_eq!((second.judged_moves(), second.unseen_moves()), (2, 0));
    assert_eq!(first.score().points(), 200);
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn judges_nothing_while_a_players_dancer_is_off_stage() {
    use Judgement::Perfect;
    // Player 2's dancer leaves the stage from 3 s to 5 s, inside her dance segment.
    let leaving = choreography_of(|millis| (!(3_000..5_000).contains(&millis)).then(arms_up));
    let mut round = round_of_parts(
        part(arms_up_all_along(), &[(2_000, 6_000)]),
        part(leaving, &[(2_000, 6_000)]),
    );
    let up = always(arms_up);
    // Player 2 keeps dancing, then leaves too during the last move.
    let until_five = |millis: u64| (millis < 5_000).then(arms_up);
    let events = dance_together(
        &mut round,
        0,
        7_000,
        &[(player(0), &up), (player(1), &until_five)],
    );
    let second: Vec<_> = outcomes_by_player(&events)
        .into_iter()
        .filter(|&(_, number, _)| number == 2)
        .collect();
    assert_eq!(
        second,
        [
            (2, 2, MoveOutcome::Judged(Perfect)),
            (5, 2, MoveOutcome::Unseen),
        ],
        "moves 3 and 4 are not judged, not even as unseen"
    );
    let card = round.scorecard(player(1)).unwrap();
    assert_eq!(
        card.streak().moves(),
        1,
        "the dancer's absence keeps the streak"
    );
    assert_eq!(card.judged_moves(), 1);
    assert_eq!(round.scorecard(player(0)).unwrap().judged_moves(), 4);
}

#[test]
fn a_resting_move_leaves_the_streak_and_score_as_they_are() {
    use Judgement::Perfect;
    let mut round = round_of_parts(
        part(arms_up_all_along(), &[(2_000, 6_000)]),
        part(arms_up_all_along(), &[(2_000, 3_000), (4_000, 6_000)]),
    );
    let up = always(arms_up);
    let events = dance_together(&mut round, 0, 7_000, &[(player(0), &up), (player(1), &up)]);
    let second: Vec<_> = judged(&events)
        .into_iter()
        .filter(|&(_, number, _)| number == 2)
        .collect();
    assert_eq!(second, [(2, 2, Perfect), (4, 2, Perfect), (5, 2, Perfect)]);
    let card = round.scorecard(player(1)).unwrap();
    assert_eq!(card.streak().moves(), 3, "unbroken by the rest at 3 s");
    assert_eq!(card.score().points(), 300);
}

#[test]
fn players_following_the_same_dancer_dance_as_in_a_round_of_one_part() {
    let shared = part(arms_up_all_along(), &[(2_000, 5_000)]);
    let mut parted = round_of_parts(shared.clone(), shared);
    let mut plain = round_of(2);
    let copying = always(arms_up);
    let opposite = always(opposite_of_arms_up);
    let dancers: [Dancer<'_>; 2] = [(player(0), &copying), (player(1), &opposite)];
    assert_eq!(
        dance_together(&mut parted, 0, 6_000, &dancers),
        dance_together(&mut plain, 0, 6_000, &dancers)
    );
    assert_eq!(parted.scorecards(), plain.scorecards());
}

#[test]
fn refuses_a_round_where_no_players_dancer_dances() {
    let parts = PlayerParts::new(players(2), |_| part(arms_up_all_along(), &[])).unwrap();
    assert_eq!(
        Round::with_parts(parts, settings()),
        Err(RoundError::NoDanceSegment)
    );
    let one_dancing = PlayerParts::new(players(2), |player| {
        part(
            arms_up_all_along(),
            if player.index() == 0 {
                &[]
            } else {
                &[(2_000, 3_000)]
            },
        )
    })
    .unwrap();
    let round = Round::with_parts(one_dancing, settings()).unwrap();
    assert_eq!(round.moves().len(), 1);
}

#[test]
fn explains_parts_of_another_video() {
    let error = RoundError::PartsOfAnotherVideo {
        first: Duration::from_secs(10),
        other: Duration::from_secs(20),
    };
    assert!(error.to_string().contains("one video"), "{error}");
}

// Players resting for the whole round.

/// A dance trim from `start_ms` to `end_ms`.
fn trim(start_ms: u64, end_ms: u64) -> DanceTrim {
    DanceTrim::new(Some(at(start_ms)), Some(at(end_ms))).unwrap()
}

/// A playing round of two players, `first` and `second` with their detected dance segments,
/// once `trim` is applied to them.
fn trimmed_round_of_parts(first: Part, second: Part, trim: DanceTrim) -> Round {
    let mut parts = [first, second].into_iter();
    let parts = PlayerParts::trimmed(players(2), trim, |_| parts.next().unwrap()).unwrap();
    let mut round = Round::with_parts(parts, settings()).unwrap();
    round.advance_countdown(Duration::ZERO);
    round
}

#[test]
fn rests_a_player_whose_dancer_has_no_segment_inside_the_trim() {
    use Judgement::Perfect;
    // Player 2's dancer dances from 6 s to 9 s only, after the trim.
    let mut round = trimmed_round_of_parts(
        part(arms_up_all_along(), &[(1_000, 5_000)]),
        part(arms_up_all_along(), &[(6_000, 9_000)]),
        trim(2_000, 4_000),
    );
    assert!(round.parts().rests_throughout(player(1)));
    assert_eq!(round.segments(), &segments(&[(2_000, 4_000)]));
    let up = always(arms_up);
    let events = dance_together(&mut round, 0, 6_000, &[(player(0), &up), (player(1), &up)]);
    assert_eq!(
        outcomes_by_player(&events),
        [
            (2, 1, MoveOutcome::Judged(Perfect)),
            (3, 1, MoveOutcome::Judged(Perfect)),
        ],
        "no event for player 2, not even unseen"
    );
    let card = round.scorecard(player(1)).unwrap();
    assert_eq!((card.judged_moves(), card.unseen_moves()), (0, 0));
    assert_eq!(card.score().points(), 0);
    assert_eq!(card.streak().moves(), 0);
    assert_eq!(card.best_streak().moves(), 0);
    let moments = best_moments_of(&events);
    assert!(moments.get(player(1)).is_none(), "no replay for a rest");
    assert!(moments.get(player(0)).is_some());
}

#[test]
fn rests_a_player_following_the_reference_dancer_when_only_another_dancer_dances_in_the_trim() {
    use Judgement::Perfect;
    // Player 1 follows the reference dancer, who dances only before the trim.
    let mut round = trimmed_round_of_parts(
        part(arms_up_all_along(), &[(0, 2_000)]),
        part(arms_up_all_along(), &[(3_000, 8_000)]),
        trim(4_000, 6_000),
    );
    assert_eq!(
        round.parts().resting_players().collect::<Vec<_>>(),
        [player(0)]
    );
    let up = always(arms_up);
    // Player 1 dances along anyway: nothing counts for them.
    let events = dance_together(&mut round, 0, 7_000, &[(player(0), &up), (player(1), &up)]);
    assert_eq!(judged(&events), [(4, 2, Perfect), (5, 2, Perfect)]);
    assert_eq!(round.scorecard(player(0)).unwrap().score().points(), 0);
    assert_eq!(finished_count(&events), 1);
}

#[test]
fn every_player_dances_the_whole_trim_when_no_dancer_dances_inside_it() {
    use Judgement::Perfect;
    let mut round = trimmed_round_of_parts(
        part(arms_up_all_along(), &[(0, 1_000)]),
        part(arms_up_all_along(), &[]),
        trim(2_000, 4_000),
    );
    assert_eq!(round.parts().resting_players().count(), 0);
    let up = always(arms_up);
    let events = dance_together(&mut round, 0, 5_000, &[(player(0), &up), (player(1), &up)]);
    assert_eq!(
        judged(&events),
        [
            (2, 1, Perfect),
            (2, 2, Perfect),
            (3, 1, Perfect),
            (3, 2, Perfect)
        ]
    );
}

#[test]
fn rests_a_player_until_their_dancer_enters_and_after_they_leave_the_trim() {
    use Judgement::{Miss, Perfect};
    // Player 2's dancer enters 2 s after the trim's start and leaves 1 s before its end.
    let mut round = trimmed_round_of_parts(
        part(arms_up_all_along(), &[(0, 9_000)]),
        part(arms_up_all_along(), &[(3_000, 6_000)]),
        trim(1_000, 7_000),
    );
    assert_eq!(round.segments(), &segments(&[(1_000, 7_000)]));
    assert_eq!(round.parts().resting_players().count(), 0);
    let up = always(arms_up);
    let wrong = always(opposite_of_arms_up);
    // Player 2 copies the wrong pose all along: only the moves of their dancer count.
    let events = dance_together(
        &mut round,
        0,
        8_000,
        &[(player(0), &up), (player(1), &wrong)],
    );
    let of_player_two: Vec<(u64, Judgement)> = judged(&events)
        .into_iter()
        .filter(|&(_, number, _)| number == 2)
        .map(|(start, _, judgement)| (start, judgement))
        .collect();
    assert_eq!(of_player_two, [(3, Miss), (4, Miss), (5, Miss)]);
    assert_eq!(
        judged(&events)
            .iter()
            .filter(|&&(_, number, judgement)| number == 1 && judgement == Perfect)
            .count(),
        6
    );
    let card = round.scorecard(player(1)).unwrap();
    assert_eq!((card.judged_moves(), card.unseen_moves()), (3, 0));
}

// Best moments.

/// The best moments the round handed over with its results among `events`.
fn best_moments_of(events: &[RoundEvent]) -> &BestMoments {
    match events.last() {
        Some(RoundEvent::Finished { best_moments, .. }) => best_moments,
        _ => panic!("the round did not finish: {events:?}"),
    }
}

/// The index of the move of `round` that `moment` is about.
fn move_index(round: &Round, moment: &BestMoment) -> usize {
    round
        .moves()
        .iter()
        .position(|&dance_move| dance_move == moment.dance_move())
        .unwrap()
}

#[test]
fn picks_the_perfect_move_with_the_highest_similarity() {
    let mut round = three_move_round();
    // Both arms up in [3, 4), the left one only elsewhere: PERFECT in the second move only.
    let perfect_in_the_second_move = |millis: u64| {
        Some(if (3_000..4_000).contains(&millis) {
            arms_up()
        } else {
            left_arm_up()
        })
    };
    let events = dance_together(
        &mut round,
        0,
        6_000,
        &[(Player::FIRST, &perfect_in_the_second_move)],
    );
    let moments = best_moments_of(&events);
    let best = moments.get(Player::FIRST).unwrap();
    assert_eq!(move_index(&round, best), 1);
    assert_eq!(best.judgement(), Judgement::Perfect);
    assert_eq!(moments.len(), 1);
}

#[test]
fn picks_the_earliest_of_equally_good_moves() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &arms_up());
    assert_eq!(judgements(&events), [Judgement::Perfect; 3]);
    let best = best_moments_of(&events).get(Player::FIRST).unwrap();
    assert_eq!(move_index(&round, best), 0);
}

#[test]
fn picks_the_best_judged_move_without_any_perfect() {
    let mut round = three_move_round();
    // Copies the reference badly, then a little better in the last move.
    let poses = |millis: u64| {
        Some(if millis >= 4_000 {
            left_arm_up()
        } else {
            opposite_of_arms_up()
        })
    };
    let events = dance_together(&mut round, 0, 6_000, &[(Player::FIRST, &poses)]);
    assert!(!judgements(&events).contains(&Judgement::Perfect));
    let best = best_moments_of(&events).get(Player::FIRST).unwrap();
    assert_eq!(move_index(&round, best), 2);
    assert_ne!(best.judgement(), Judgement::Perfect);
}

#[test]
fn keeps_a_best_moment_for_a_player_with_misses_only() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &opposite_of_arms_up());
    assert_eq!(judgements(&events), [Judgement::Miss; 3]);
    let best = best_moments_of(&events).get(Player::FIRST).unwrap();
    assert_eq!(best.judgement(), Judgement::Miss);
}

#[test]
fn keeps_the_player_poses_of_the_move_window_and_the_reference_poses_of_the_move() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &arms_up());
    let best = best_moments_of(&events).get(Player::FIRST).unwrap();
    // The first move [2, 3), seen every 100 ms up to the end of its window at 3.5 s.
    let player_times: Vec<u64> = best
        .player_poses()
        .iter()
        .map(|pose| u64::try_from(pose.timestamp().offset().as_millis()).unwrap())
        .collect();
    assert_eq!(
        player_times,
        (2_000..=3_500).step_by(100).collect::<Vec<_>>()
    );
    let reference_times: Vec<u64> = best
        .reference_poses()
        .iter()
        .map(|sample| u64::try_from(sample.timestamp().offset().as_millis()).unwrap())
        .collect();
    assert_eq!(
        reference_times,
        (2_000..3_000).step_by(100).collect::<Vec<_>>()
    );
    assert!(
        best.reference_poses()
            .iter()
            .all(|sample| sample.pose() == Some(&arms_up()))
    );
    assert!(
        best.player_poses()
            .iter()
            .all(|pose| pose.pose() == &arms_up())
    );
}

#[test]
fn keeps_the_mirroring_the_player_was_judged_with() {
    let mut round = playing_round_with(
        arms_up_all_along(),
        &[(2_000, 3_000)],
        settings().with_mirroring(ReferenceMirroring::AsIs),
    );
    let events = dance(&mut round, 0, 4_000, &arms_up());
    let best = best_moments_of(&events).get(Player::FIRST).unwrap();
    assert_eq!(best.mirroring(), ReferenceMirroring::AsIs);
}

#[test]
fn keeps_a_best_moment_in_a_round_of_a_single_short_move() {
    let mut round = playing_round(arms_up_all_along(), &[(2_000, 2_100)]);
    let events = dance(&mut round, 0, 3_000, &arms_up());
    assert_eq!(round.moves().len(), 1);
    let best = best_moments_of(&events).get(Player::FIRST).unwrap();
    assert_eq!(best.dance_move(), round.moves()[0]);
    assert_eq!(best.reference_poses().len(), 1);
}

#[test]
fn has_no_best_moment_for_an_absent_player() {
    let mut round = round_of(2);
    let copying = always(arms_up);
    let events = dance_together(&mut round, 0, 6_000, &[(player(1), &copying)]);
    let moments = best_moments_of(&events);
    assert_eq!(moments.get(player(0)), None);
    assert!(moments.get(player(1)).is_some());
    assert_eq!(moments.len(), 1);
}

#[test]
fn has_no_best_moment_for_a_player_who_danced_only_while_their_dancer_rested() {
    let mut round = round_of_parts(
        part(arms_up_all_along(), &[(2_000, 3_000)]),
        part(arms_up_all_along(), &[(6_000, 7_000)]),
    );
    let copying = always(arms_up);
    // Player 2 dances along in [2, 3), where their dancer rests, and is gone by [6, 7).
    let early = |millis: u64| (millis < 4_000).then(arms_up);
    let events = dance_together(
        &mut round,
        0,
        8_000,
        &[(player(0), &copying), (player(1), &early)],
    );
    let moments = best_moments_of(&events);
    assert!(moments.get(player(0)).is_some());
    assert_eq!(moments.get(player(1)), None);
}

#[test]
fn compares_each_player_with_their_own_dancer_for_the_best_moment() {
    let first = choreography_of(|_| Some(left_arm_up()));
    let second = choreography_of(|_| Some(right_arm_up()));
    let mut round = round_of_parts(
        part(first, &[(2_000, 3_000)]),
        part(second, &[(2_000, 3_000)]),
    );
    let left = always(left_arm_up);
    let right = always(right_arm_up);
    let events = dance_together(
        &mut round,
        0,
        4_000,
        &[(player(0), &left), (player(1), &right)],
    );
    let moments = best_moments_of(&events);
    let reference_of = |index| {
        moments.get(player(index)).unwrap().reference_poses()[0]
            .pose()
            .cloned()
    };
    assert_eq!(reference_of(0), Some(left_arm_up()));
    assert_eq!(reference_of(1), Some(right_arm_up()));
}

#[test]
fn keeps_the_best_moments_of_moves_judged_before_a_seek() {
    let mut round = three_move_round();
    dance(&mut round, 0, 3_200, &arms_up());
    let events = round.seek(at(9_000)).unwrap();
    let best = best_moments_of(&events).get(Player::FIRST).unwrap();
    assert_eq!(move_index(&round, best), 0);
}

#[test]
fn keeps_only_the_poses_of_the_best_move_so_far() {
    let mut round = three_move_round();
    dance(&mut round, 0, 5_000, &arms_up());
    // The first move's window: 16 poses, whatever has been danced since.
    assert_eq!(round.best_moment_pose_count(), 16);
}

#[test]
fn hands_the_best_moments_over_and_keeps_none_once_finished() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &arms_up());
    assert_eq!(best_moments_of(&events).len(), 1);
    assert_eq!(round.phase(), RoundPhase::Finished);
    assert_eq!(round.best_moment_pose_count(), 0);
}

#[test]
fn drops_the_best_moments_when_stopped() {
    let mut round = three_move_round();
    dance(&mut round, 0, 4_000, &arms_up());
    assert!(round.best_moment_pose_count() > 0);
    let events = round.stop().unwrap();
    assert!(matches!(&events[..], [RoundEvent::Stopped { .. }]));
    assert_eq!(round.best_moment_pose_count(), 0);
}

#[test]
fn starts_a_new_round_without_any_best_moment() {
    let mut round = three_move_round();
    dance(&mut round, 0, 6_000, &arms_up());
    let next = three_move_round();
    assert_eq!(next.best_moment_pose_count(), 0);
    let mut next = next;
    let events = play(&mut next, 0, 6_000);
    assert!(best_moments_of(&events).is_empty());
}
