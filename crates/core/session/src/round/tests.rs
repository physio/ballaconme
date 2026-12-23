use body::{Confidence, Keypoint, Landmark, Pose};
use choreography::{DanceSegment, FrameRate, PoseSample, VideoInfo};
use scoring::{Judgement, PoseComparison, ReferenceMirroring, Score, Streak};

use super::*;
use crate::CountdownDuration;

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
    let mut round = Round::new(choreography, &segments(ranges), settings).unwrap();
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
/// reported just before the playback time it was seen at.
fn dance(round: &mut Round, from_ms: u64, to_ms: u64, pose: &Pose) -> Vec<RoundEvent> {
    (from_ms..=to_ms)
        .step_by(100)
        .flat_map(|millis| {
            round.add_player_pose(PlayerPose::new(at(millis), pose.clone()));
            round.playback_at(at(millis))
        })
        .collect()
}

/// The playback runs from `from_ms` to `to_ms` included, every 100 ms, without any pose.
fn play(round: &mut Round, from_ms: u64, to_ms: u64) -> Vec<RoundEvent> {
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

/// The moves judged among `events`, in order.
fn judged_moves(events: &[RoundEvent]) -> Vec<Move> {
    events
        .iter()
        .filter_map(|event| match event {
            RoundEvent::MoveJudged { dance_move, .. } => Some(*dance_move),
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
    )
    .unwrap();
    assert_eq!(round.phase(), RoundPhase::Countdown);
    assert_eq!(round.scorecard(), Scorecard::new());
    assert_eq!(round.settings(), &settings());
}

#[test]
fn splits_the_dance_segments_into_moves() {
    let round = Round::new(
        arms_up_all_along(),
        &segments(&[(1_000, 3_000), (6_000, 7_000)]),
        settings(),
    )
    .unwrap();
    let starts: Vec<Timestamp> = round.moves().iter().map(|m| m.start()).collect();
    assert_eq!(starts, [at(1_000), at(2_000), at(6_000)]);
}

#[test]
fn refuses_a_round_with_no_dance_segment() {
    let nothing_danced = DanceSegments::none(ten_second_video());
    assert_eq!(
        Round::new(arms_up_all_along(), &nothing_danced, settings()),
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
        Round::new(arms_up_all_along(), &other_segments, settings()),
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
            settings()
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
    round.add_player_pose(PlayerPose::new(at(2_000), arms_up()));
    assert_eq!(round.playback_at(at(9_000)), []);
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
    let card = round.scorecard();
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
    let after = round.playback_at(at(5_600));
    let expected_card = round.scorecard();
    assert_eq!(
        after,
        [
            RoundEvent::MoveJudged {
                dance_move: last,
                judgement: Judgement::Perfect,
                scorecard: expected_card,
            },
            RoundEvent::Finished {
                scorecard: expected_card,
            },
        ]
    );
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
        judgements(&round.playback_at(at(3_501))),
        [Judgement::Perfect]
    );
}

#[test]
fn judges_a_miss_when_the_player_does_the_opposite() {
    let mut round = three_move_round();
    let events = dance(&mut round, 0, 6_000, &opposite_of_arms_up());
    assert_eq!(judgements(&events), [Judgement::Miss; 3]);
    assert_eq!(round.scorecard().score(), Score::ZERO);
    assert_eq!(round.scorecard().best_streak(), Streak::ZERO);
}

#[test]
fn judges_a_miss_when_no_pose_arrives() {
    let mut round = three_move_round();
    let events = play(&mut round, 0, 6_000);
    assert_eq!(judgements(&events), [Judgement::Miss; 3]);
    assert_eq!(finished_count(&events), 1);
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
fn judges_the_moves_never_danced_as_misses_when_the_playback_ends_early() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_900, &arms_up());
    let events = round.end_playback().unwrap();
    assert_eq!(
        judgements(&events),
        [Judgement::Perfect, Judgement::Miss, Judgement::Miss]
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
            scorecard: Scorecard::new()
        }]
    );
}

#[test]
fn keeps_a_streak_across_dance_segments() {
    let mut round = playing_round(arms_up_all_along(), &[(1_000, 2_000), (6_000, 7_000)]);
    let events = dance(&mut round, 0, 8_000, &arms_up());
    assert_eq!(judgements(&events), [Judgement::Perfect; 2]);
    assert_eq!(round.scorecard().streak().moves(), 2);
}

#[test]
fn judges_with_the_reference_mirrored_when_set() {
    let reference = || choreography_of(|_| Some(left_arm_up()));
    let mut mirrored = playing_round_with(
        reference(),
        &[(2_000, 3_000)],
        settings().with_mirroring(ReferenceMirroring::Mirrored),
    );
    let mut as_is = playing_round(reference(), &[(2_000, 3_000)]);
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
        round.add_player_pose(PlayerPose::new(at(millis), arms_up()));
    }
    assert_eq!(
        judgements(&round.playback_at(at(3_600))),
        [Judgement::Perfect]
    );
}

#[test]
fn counts_poses_that_arrive_out_of_order() {
    let mut round = three_move_round();
    play(&mut round, 0, 3_000);
    for millis in (20..30).rev().map(|tenth: u64| tenth * 100) {
        round.add_player_pose(PlayerPose::new(at(millis), arms_up()));
    }
    assert_eq!(
        judgements(&round.playback_at(at(3_600))),
        [Judgement::Perfect]
    );
}

#[test]
fn drops_poses_that_arrive_after_their_move_was_judged() {
    let mut round = three_move_round();
    assert_eq!(judgements(&play(&mut round, 0, 3_600)), [Judgement::Miss]);
    round.add_player_pose(PlayerPose::new(at(2_500), arms_up()));
    assert_eq!(round.buffered_pose_count(), 0);
    round.add_player_pose(PlayerPose::new(at(3_000), arms_up()));
    assert_eq!(round.buffered_pose_count(), 1);
}

#[test]
fn drops_poses_before_the_first_move_and_after_the_last_window() {
    let mut round = three_move_round();
    round.add_player_pose(PlayerPose::new(at(1_999), arms_up()));
    // The last move ends at 5 s, and its lag-tolerance window at 5.5 s.
    round.add_player_pose(PlayerPose::new(at(5_501), arms_up()));
    assert_eq!(round.buffered_pose_count(), 0);
    round.add_player_pose(PlayerPose::new(at(2_000), arms_up()));
    round.add_player_pose(PlayerPose::new(at(5_500), arms_up()));
    assert_eq!(round.buffered_pose_count(), 2);
}

#[test]
fn keeps_the_pose_buffer_as_short_as_a_move_and_its_lag_window() {
    let mut round = playing_round(arms_up_all_along(), &[(1_000, 9_000)]);
    let mut longest = 0;
    for millis in (0..=10_000).step_by(100) {
        round.add_player_pose(PlayerPose::new(at(millis), arms_up()));
        round.playback_at(at(millis));
        longest = longest.max(round.buffered_pose_count());
    }
    // One move of 1 s and a lag tolerance of 0.5 s, at 10 poses per second.
    assert!(longest <= 16, "the buffer held {longest} poses");
    assert_eq!(round.phase(), RoundPhase::Finished);
    assert_eq!(round.scorecard().score().points(), 800);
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
fn ignores_playback_and_poses_while_paused() {
    let mut round = three_move_round();
    dance(&mut round, 0, 2_400, &arms_up());
    let buffered = round.buffered_pose_count();
    round.pause().unwrap();
    round.add_player_pose(PlayerPose::new(at(2_400), arms_up()));
    assert_eq!(round.playback_at(at(9_000)), []);
    assert_eq!(round.buffered_pose_count(), buffered);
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
    let card = round.scorecard();
    assert_eq!(card.score().points(), 100);
    assert_eq!(
        round.stop(),
        Ok(vec![RoundEvent::Stopped { scorecard: card }])
    );
    assert_eq!(round.phase(), RoundPhase::Stopped);
    assert_eq!(dance(&mut round, 3_700, 9_000, &arms_up()), []);
    assert_eq!(round.scorecard(), card);
}

#[test]
fn stops_during_the_countdown_and_while_paused() {
    for phase in [RoundPhase::Countdown, RoundPhase::Paused] {
        let mut round = round_in(phase);
        assert_eq!(
            round.stop(),
            Ok(vec![RoundEvent::Stopped {
                scorecard: Scorecard::new()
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
    assert_eq!(round.scorecard().score().points(), 100);
    assert_eq!(round.scorecard().best_streak().moves(), 1);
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
    assert_eq!(round.scorecard().streak().moves(), 2);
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
    assert_eq!(round.scorecard().streak().moves(), 4);
    assert_eq!(round.scorecard().score().points(), 400);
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
    let card = round.scorecard();
    assert_eq!(judgements(&events), [Judgement::Perfect]);
    assert_eq!(skipped_moves(&events), round.moves()[1..]);
    assert_eq!(
        events.last(),
        Some(&RoundEvent::Finished { scorecard: card })
    );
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
            let scorecard = round.scorecard();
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
            assert_eq!(round.scorecard(), scorecard);
        }
    }
}

#[test]
fn ignores_reports_once_finished_or_stopped() {
    for phase in [RoundPhase::Finished, RoundPhase::Stopped] {
        let mut round = round_in(phase);
        round.add_player_pose(PlayerPose::new(at(2_000), arms_up()));
        assert_eq!(round.playback_at(at(2_000)), []);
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
