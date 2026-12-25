//! Judging a player's poses against the reference poses of a move, within the lag tolerance.

use body::Pose;
use choreography::{Choreography, Move, Timestamp};

use crate::{Judgement, JudgementThresholds, LagTolerance, PoseSimilarity};

/// A player's pose seen by the camera, with the timestamp of the reference video that was
/// playing when the camera frame was taken.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerPose {
    timestamp: Timestamp,
    pose: Pose,
}

impl PlayerPose {
    /// The player's `pose` seen while the reference video was at `timestamp`.
    #[must_use]
    pub const fn new(timestamp: Timestamp, pose: Pose) -> Self {
        Self { timestamp, pose }
    }

    /// The timestamp of the reference video when the pose was seen.
    #[must_use]
    pub const fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    /// The player's pose.
    #[must_use]
    pub const fn pose(&self) -> &Pose {
        &self.pose
    }
}

/// What a move ended as for one player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MoveOutcome {
    /// The camera saw the player during the move, and judged them.
    Judged(Judgement),
    /// The camera saw no pose of the player during the whole move window: nobody was dancing
    /// in their player slot. The move is not judged for them.
    Unseen,
}

impl MoveOutcome {
    /// The judgement, or `None` for an unseen move.
    #[must_use]
    pub const fn judgement(self) -> Option<Judgement> {
        match self {
            Self::Judged(judgement) => Some(judgement),
            Self::Unseen => None,
        }
    }
}

/// What a move ended as for one player, with the move similarity behind a judgement: the
/// move similarity tells which of two moves with the same judgement the player danced better.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveAssessment {
    /// The camera saw the player during the move, and judged them from this move similarity.
    Judged {
        /// The judgement: the move similarity mapped by the judgement thresholds.
        judgement: Judgement,
        /// How well the player performed the move.
        similarity: PoseSimilarity,
    },
    /// The camera saw no pose of the player during the whole move window.
    Unseen,
}

impl MoveAssessment {
    /// The move outcome, without the move similarity.
    #[must_use]
    pub const fn outcome(self) -> MoveOutcome {
        match self {
            Self::Judged { judgement, .. } => MoveOutcome::Judged(judgement),
            Self::Unseen => MoveOutcome::Unseen,
        }
    }

    /// The move similarity of a judged move, or `None` for an unseen move.
    #[must_use]
    pub const fn similarity(self) -> Option<PoseSimilarity> {
        match self {
            Self::Judged { similarity, .. } => Some(similarity),
            Self::Unseen => None,
        }
    }
}

/// Judges moves for a player: it compares the player's poses with the reference poses of a
/// move within the lag tolerance, and maps the move similarity to a judgement.
///
/// How two poses are compared is passed in as a function of the reference pose and the
/// player's pose, such as [`PoseComparison::compare_poses`](crate::PoseComparison::compare_poses).
/// It returns `None` when the two poses have no comparable joints, which counts as no match,
/// never as a match.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoveJudge {
    lag_tolerance: LagTolerance,
    thresholds: JudgementThresholds,
}

impl MoveJudge {
    /// A judge with `lag_tolerance` and `thresholds`.
    #[must_use]
    pub const fn new(lag_tolerance: LagTolerance, thresholds: JudgementThresholds) -> Self {
        Self {
            lag_tolerance,
            thresholds,
        }
    }

    /// How late a player's pose may come and still match the reference.
    #[must_use]
    pub const fn lag_tolerance(&self) -> LagTolerance {
        self.lag_tolerance
    }

    /// The minimum move similarity for each judgement.
    #[must_use]
    pub const fn thresholds(&self) -> JudgementThresholds {
        self.thresholds
    }

    /// The timestamp from which `dance_move` can be judged: once the playback has passed it,
    /// no later player pose can match a reference pose of the move.
    #[must_use]
    pub fn judgeable_from(&self, dance_move: Move) -> Timestamp {
        self.lag_tolerance.window_end(dance_move.end())
    }

    /// Whether any of `player_poses` lies in the move window of `dance_move`: from its start to
    /// the end of the lag-tolerance window of its end, both included.
    #[must_use]
    pub fn saw_player(&self, dance_move: Move, player_poses: &[PlayerPose]) -> bool {
        let window_end = self.judgeable_from(dance_move);
        player_poses
            .iter()
            .any(|pose| dance_move.start() <= pose.timestamp() && pose.timestamp() <= window_end)
    }

    /// What `dance_move` of `choreography` ended as for the player, from `player_poses`:
    /// [`MoveOutcome::Unseen`] when none of them lies in its move window (see
    /// [`MoveJudge::saw_player`]), and its judgement otherwise (see [`MoveJudge::judge`]).
    ///
    /// Returns `None` when the move holds no reference pose, only gaps: it has no outcome,
    /// whether the player was seen or not.
    #[must_use]
    pub fn outcome<F>(
        &self,
        choreography: &Choreography,
        dance_move: Move,
        player_poses: &[PlayerPose],
        similarity: F,
    ) -> Option<MoveOutcome>
    where
        F: Fn(&Pose, &Pose) -> Option<PoseSimilarity>,
    {
        self.assess(choreography, dance_move, player_poses, similarity)
            .map(MoveAssessment::outcome)
    }

    /// What `dance_move` of `choreography` ended as for the player, from `player_poses`, as
    /// [`MoveJudge::outcome`], with the move similarity behind a judgement (see
    /// [`MoveJudge::move_similarity`]).
    ///
    /// Returns `None` when the move holds no reference pose, only gaps.
    #[must_use]
    pub fn assess<F>(
        &self,
        choreography: &Choreography,
        dance_move: Move,
        player_poses: &[PlayerPose],
        similarity: F,
    ) -> Option<MoveAssessment>
    where
        F: Fn(&Pose, &Pose) -> Option<PoseSimilarity>,
    {
        if self.saw_player(dance_move, player_poses) {
            self.move_similarity(choreography, dance_move, player_poses, similarity)
                .map(|similarity| MoveAssessment::Judged {
                    judgement: self.thresholds.judge(similarity),
                    similarity,
                })
        } else {
            // Without player poses nothing is compared: this only tells whether the move has
            // a reference pose.
            self.move_similarity(choreography, dance_move, &[], similarity)
                .map(|_| MoveAssessment::Unseen)
        }
    }

    /// How well the player performed `dance_move` of `choreography`, judging from
    /// `player_poses`, in any order.
    ///
    /// For each reference pose in the move, it keeps the best `similarity` with a player pose
    /// in that pose's lag-tolerance window, and averages these over the move's reference poses.
    /// A reference pose that no player pose can be compared with, because none lies in its
    /// window or none has comparable joints, counts as 0. Gaps in the choreography are skipped.
    ///
    /// Returns `None` when the move holds no reference pose at all, only gaps: then there is
    /// nothing to imitate, and the move is not judged.
    #[must_use]
    pub fn move_similarity<F>(
        &self,
        choreography: &Choreography,
        dance_move: Move,
        player_poses: &[PlayerPose],
        similarity: F,
    ) -> Option<PoseSimilarity>
    where
        F: Fn(&Pose, &Pose) -> Option<PoseSimilarity>,
    {
        let samples = choreography.samples();
        let first = samples.partition_point(|sample| sample.timestamp() < dance_move.start());
        let (total, count) = samples[first..]
            .iter()
            .take_while(|sample| dance_move.contains(sample.timestamp()))
            .filter_map(|sample| sample.pose().map(|pose| (sample.timestamp(), pose)))
            .map(|(timestamp, reference)| {
                self.best_match(timestamp, reference, player_poses, &similarity)
            })
            .fold((0.0_f32, 0_u32), |(total, count), best| {
                (total + best.value(), count + 1)
            });
        if count == 0 {
            return None;
        }
        #[allow(clippy::cast_precision_loss)] // A move holds a few dozen reference poses.
        let mean = total / count as f32;
        // The mean of similarities is a similarity; clamping only absorbs rounding.
        Some(PoseSimilarity::new(mean.clamp(0.0, 1.0)).unwrap_or(PoseSimilarity::NONE))
    }

    /// The judgement of the player on `dance_move` of `choreography`, judging from
    /// `player_poses`. See [`MoveJudge::move_similarity`].
    ///
    /// Returns `None` when the move holds no reference pose, only gaps, and is not judged.
    #[must_use]
    pub fn judge<F>(
        &self,
        choreography: &Choreography,
        dance_move: Move,
        player_poses: &[PlayerPose],
        similarity: F,
    ) -> Option<Judgement>
    where
        F: Fn(&Pose, &Pose) -> Option<PoseSimilarity>,
    {
        self.move_similarity(choreography, dance_move, player_poses, similarity)
            .map(|move_similarity| self.thresholds.judge(move_similarity))
    }

    /// The best similarity between the reference pose at `timestamp` and a player pose in its
    /// lag-tolerance window, or no similarity when there is none to compare.
    fn best_match<F>(
        &self,
        timestamp: Timestamp,
        reference: &Pose,
        player_poses: &[PlayerPose],
        similarity: &F,
    ) -> PoseSimilarity
    where
        F: Fn(&Pose, &Pose) -> Option<PoseSimilarity>,
    {
        player_poses
            .iter()
            .filter(|player| self.lag_tolerance.admits(timestamp, player.timestamp()))
            .filter_map(|player| similarity(reference, player.pose()))
            .fold(PoseSimilarity::NONE, |best, candidate| {
                if candidate > best { candidate } else { best }
            })
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;
    use crate::test_support::{
        at, choreography, dancing_tag, moves, one_second_move, similarity_by_tag, tagged_pose,
    };

    fn lag_ms(millis: u64) -> LagTolerance {
        LagTolerance::new(Duration::from_millis(millis)).unwrap()
    }

    fn judge_with_lag(millis: u64) -> MoveJudge {
        MoveJudge::new(lag_ms(millis), JudgementThresholds::default())
    }

    fn similarity(value: f32) -> PoseSimilarity {
        PoseSimilarity::new(value).unwrap()
    }

    /// A player who copies the reference `delay_ms` late, seen every `step_ms` from `from_ms`
    /// to `to_ms`, both included.
    fn late_player(
        reference_tag: impl Fn(u64) -> f32,
        delay_ms: u64,
        from_ms: u64,
        to_ms: u64,
        step_ms: u64,
    ) -> Vec<PlayerPose> {
        (from_ms..=to_ms)
            .step_by(usize::try_from(step_ms).unwrap())
            .map(|millis| {
                let copied = millis.saturating_sub(delay_ms);
                PlayerPose::new(at(millis), tagged_pose(reference_tag(copied)))
            })
            .collect()
    }

    /// A choreography with a single reference pose, tagged 0, at `millis`.
    fn single_pose_at(millis: u64) -> Choreography {
        choreography(|sample| (sample == millis).then_some(0.0))
    }

    #[test]
    fn keeps_its_lag_tolerance_and_thresholds() {
        let judge = MoveJudge::default();
        assert_eq!(judge.lag_tolerance(), LagTolerance::DEFAULT);
        assert_eq!(judge.thresholds(), JudgementThresholds::default());
    }

    #[test]
    fn keeps_the_timestamp_and_pose_of_a_player_pose() {
        let player = PlayerPose::new(at(1_234), tagged_pose(0.5));
        assert_eq!(player.timestamp(), at(1_234));
        assert_eq!(player.pose(), &tagged_pose(0.5));
    }

    #[test]
    fn judges_perfect_when_the_player_matches_on_time() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = late_player(dancing_tag, 0, 2_000, 3_000, 33);
        let judge = MoveJudge::default();
        let dance_move = one_second_move(2_000);
        assert_eq!(
            judge.move_similarity(&reference, dance_move, &player, similarity_by_tag),
            Some(PoseSimilarity::PERFECT)
        );
        assert_eq!(
            judge.judge(&reference, dance_move, &player, similarity_by_tag),
            Some(Judgement::Perfect)
        );
    }

    #[test]
    fn judges_miss_when_no_player_pose_in_window() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let judge = MoveJudge::default();
        let dance_move = one_second_move(2_000);
        assert_eq!(
            judge.move_similarity(&reference, dance_move, &[], similarity_by_tag),
            Some(PoseSimilarity::NONE)
        );
        assert_eq!(
            judge.judge(&reference, dance_move, &[], similarity_by_tag),
            Some(Judgement::Miss)
        );
    }

    #[test]
    fn judges_miss_when_the_player_poses_are_all_outside_the_windows() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let judge = MoveJudge::default();
        // Matching poses, but before the move and after its last window.
        let mut player = late_player(dancing_tag, 0, 0, 1_900, 100);
        player.extend(late_player(dancing_tag, 0, 3_500, 5_000, 100));
        assert_eq!(
            judge.judge(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            Some(Judgement::Miss)
        );
    }

    #[test]
    fn judges_miss_when_no_joints_are_comparable() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = late_player(dancing_tag, 0, 2_000, 2_900, 100);
        let judge = MoveJudge::default();
        let no_comparable_joints = |_: &Pose, _: &Pose| None;
        assert_eq!(
            judge.move_similarity(
                &reference,
                one_second_move(2_000),
                &player,
                no_comparable_joints
            ),
            Some(PoseSimilarity::NONE)
        );
        assert_eq!(
            judge.judge(
                &reference,
                one_second_move(2_000),
                &player,
                no_comparable_joints
            ),
            Some(Judgement::Miss)
        );
    }

    #[test]
    fn ignores_player_poses_without_comparable_joints_when_others_match() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = late_player(dancing_tag, 0, 2_000, 2_900, 100);
        let judge = MoveJudge::default();
        // Every other player pose has no comparable joints; each reference pose still has one
        // comparable player pose in its window.
        let half_comparable = |player: &Pose, reference: &Pose| {
            if player == reference {
                Some(PoseSimilarity::PERFECT)
            } else {
                None
            }
        };
        assert_eq!(
            judge.judge(&reference, one_second_move(2_000), &player, half_comparable),
            Some(Judgement::Perfect)
        );
    }

    #[test]
    fn matches_a_player_pose_exactly_at_either_window_bound() {
        let reference = single_pose_at(1_000);
        let judge = judge_with_lag(500);
        let dance_move = one_second_move(1_000);
        for millis in [1_000, 1_500] {
            let player = [PlayerPose::new(at(millis), tagged_pose(0.0))];
            assert_eq!(
                judge.judge(&reference, dance_move, &player, similarity_by_tag),
                Some(Judgement::Perfect),
                "a player pose at {millis} ms should match"
            );
        }
    }

    #[test]
    fn does_not_match_a_player_pose_just_outside_the_window() {
        let reference = single_pose_at(1_000);
        let judge = judge_with_lag(500);
        let dance_move = one_second_move(1_000);
        for millis in [999, 1_501] {
            let player = [PlayerPose::new(at(millis), tagged_pose(0.0))];
            assert_eq!(
                judge.judge(&reference, dance_move, &player, similarity_by_tag),
                Some(Judgement::Miss),
                "a player pose at {millis} ms should not match"
            );
        }
    }

    #[test]
    fn judges_a_player_consistently_400_ms_late_within_the_default_tolerance() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = late_player(dancing_tag, 400, 2_000, 3_500, 100);
        let judge = MoveJudge::default();
        assert_eq!(
            judge.judge(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            Some(Judgement::Perfect)
        );
    }

    #[test]
    fn penalises_a_player_400_ms_late_when_the_tolerance_is_shorter() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = late_player(dancing_tag, 400, 2_000, 3_500, 100);
        let judge = judge_with_lag(300);
        let move_similarity = judge
            .move_similarity(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag,
            )
            .unwrap();
        assert!(move_similarity < judge.thresholds().perfect());
    }

    #[test]
    fn judges_a_move_at_the_end_of_a_segment_with_late_poses_after_the_segment() {
        // The segment ends at 5 s, then comes an outro with other poses.
        let reference = choreography(|millis| {
            Some(if millis < 5_000 {
                dancing_tag(millis)
            } else {
                9.0
            })
        });
        let last = *moves(2_000, 5_000, 1_000).last().unwrap();
        assert_eq!(last.end(), last.segment().end());
        let player = late_player(dancing_tag, 400, 4_000, 5_400, 100);
        let judge = MoveJudge::default();
        assert_eq!(
            judge.judge(&reference, last, &player, similarity_by_tag),
            Some(Judgement::Perfect)
        );
    }

    #[test]
    fn judges_only_the_reference_poses_inside_the_move() {
        // The move's poses are all tagged 0, while the poses around it are tagged 1.
        let reference = choreography(|millis| {
            Some(if (2_000..3_000).contains(&millis) {
                0.0
            } else {
                1.0
            })
        });
        let player: Vec<PlayerPose> = (2_000..=3_000)
            .step_by(100)
            .map(|millis| PlayerPose::new(at(millis), tagged_pose(0.0)))
            .collect();
        assert_eq!(
            MoveJudge::default().judge(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            Some(Judgement::Perfect)
        );
    }

    #[test]
    fn averages_the_best_match_over_the_reference_poses() {
        // Ten reference poses, tagged 0; the player matches only the first five.
        let reference = choreography(|_| Some(0.0));
        let player = [PlayerPose::new(at(2_400), tagged_pose(0.0))];
        let judge = judge_with_lag(500);
        assert_eq!(
            judge.move_similarity(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            Some(similarity(0.5))
        );
        assert_eq!(
            judge.judge(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            Some(Judgement::Ok)
        );
    }

    #[test]
    fn keeps_the_best_player_pose_in_each_window() {
        let reference = single_pose_at(1_000);
        let player = [
            PlayerPose::new(at(1_300), tagged_pose(0.5)),
            PlayerPose::new(at(1_100), tagged_pose(0.1)),
            PlayerPose::new(at(1_200), tagged_pose(0.9)),
        ];
        let move_similarity = MoveJudge::default()
            .move_similarity(
                &reference,
                one_second_move(1_000),
                &player,
                similarity_by_tag,
            )
            .unwrap();
        assert!((move_similarity.value() - 0.9).abs() < 1e-6);
    }

    #[test]
    fn skips_gaps_in_the_reference() {
        // Only every other sample of the move has a pose.
        let reference = choreography(|millis| (millis % 200 == 0).then_some(0.0));
        let player = [
            PlayerPose::new(at(2_000), tagged_pose(0.0)),
            PlayerPose::new(at(2_400), tagged_pose(0.0)),
            PlayerPose::new(at(2_800), tagged_pose(0.0)),
        ];
        assert_eq!(
            judge_with_lag(0).move_similarity(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            Some(similarity(0.6))
        );
    }

    #[test]
    fn does_not_judge_a_move_without_reference_poses() {
        let reference = single_pose_at(0);
        let player = [PlayerPose::new(at(2_000), tagged_pose(0.0))];
        let judge = MoveJudge::default();
        assert_eq!(
            judge.move_similarity(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            None
        );
        assert_eq!(
            judge.judge(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            None
        );
    }

    #[test]
    fn judges_a_player_seen_in_the_move_window() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = late_player(dancing_tag, 0, 2_000, 3_000, 33);
        assert_eq!(
            MoveJudge::default().outcome(
                &reference,
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            Some(MoveOutcome::Judged(Judgement::Perfect))
        );
    }

    #[test]
    fn reports_an_unseen_move_when_no_player_pose_is_in_the_move_window() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let judge = MoveJudge::default();
        let dance_move = one_second_move(2_000);
        assert_eq!(
            judge.outcome(&reference, dance_move, &[], similarity_by_tag),
            Some(MoveOutcome::Unseen)
        );
        // Poses before the move and after its move window do not count.
        let around = [
            PlayerPose::new(at(1_999), tagged_pose(0.0)),
            PlayerPose::new(at(3_501), tagged_pose(0.0)),
        ];
        assert!(!judge.saw_player(dance_move, &around));
        assert_eq!(
            judge.outcome(&reference, dance_move, &around, similarity_by_tag),
            Some(MoveOutcome::Unseen)
        );
    }

    #[test]
    fn sees_a_player_at_either_bound_of_the_move_window() {
        let judge = judge_with_lag(500);
        let dance_move = one_second_move(2_000);
        for millis in [2_000, 3_500] {
            let player = [PlayerPose::new(at(millis), tagged_pose(0.0))];
            assert!(judge.saw_player(dance_move, &player), "{millis} ms");
        }
        let zero_lag = judge_with_lag(0);
        let just_after = [PlayerPose::new(at(3_001), tagged_pose(0.0))];
        assert!(!zero_lag.saw_player(dance_move, &just_after));
    }

    #[test]
    fn judges_a_miss_rather_than_unseen_when_a_seen_pose_has_nothing_comparable() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = [PlayerPose::new(at(2_500), tagged_pose(0.0))];
        let no_comparable_joints = |_: &Pose, _: &Pose| None;
        assert_eq!(
            MoveJudge::default().outcome(
                &reference,
                one_second_move(2_000),
                &player,
                no_comparable_joints
            ),
            Some(MoveOutcome::Judged(Judgement::Miss))
        );
    }

    #[test]
    fn a_short_detector_miss_inside_the_move_window_still_judges_the_move() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        // Seen at the start of the move only, then lost by the detector for the rest of it.
        let player = late_player(dancing_tag, 0, 2_000, 2_300, 100);
        let outcome = MoveJudge::default().outcome(
            &reference,
            one_second_move(2_000),
            &player,
            similarity_by_tag,
        );
        assert!(
            matches!(outcome, Some(MoveOutcome::Judged(_))),
            "{outcome:?}"
        );
    }

    #[test]
    fn gives_no_outcome_to_a_move_without_reference_poses_seen_or_not() {
        let reference = single_pose_at(0);
        let judge = MoveJudge::default();
        let player = [PlayerPose::new(at(2_000), tagged_pose(0.0))];
        for poses in [&player[..], &[]] {
            assert_eq!(
                judge.outcome(&reference, one_second_move(2_000), poses, similarity_by_tag),
                None
            );
        }
    }

    #[test]
    fn assesses_a_judged_move_with_the_move_similarity_behind_its_judgement() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let judge = MoveJudge::default();
        let dance_move = one_second_move(2_000);
        // Matches the first half of the move only.
        let player = late_player(dancing_tag, 0, 2_000, 2_400, 100);
        let expected = judge
            .move_similarity(&reference, dance_move, &player, similarity_by_tag)
            .unwrap();
        let assessment = judge
            .assess(&reference, dance_move, &player, similarity_by_tag)
            .unwrap();
        assert_eq!(assessment.similarity(), Some(expected));
        assert_eq!(
            assessment.outcome(),
            MoveOutcome::Judged(JudgementThresholds::default().judge(expected))
        );
        assert_eq!(
            judge.outcome(&reference, dance_move, &player, similarity_by_tag),
            Some(assessment.outcome())
        );
    }

    #[test]
    fn assesses_an_unseen_move_without_a_move_similarity() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let assessment = MoveJudge::default()
            .assess(&reference, one_second_move(2_000), &[], similarity_by_tag)
            .unwrap();
        assert_eq!(assessment, MoveAssessment::Unseen);
        assert_eq!(assessment.similarity(), None);
        assert_eq!(assessment.outcome(), MoveOutcome::Unseen);
    }

    #[test]
    fn assesses_a_miss_with_no_similarity_when_nothing_is_comparable() {
        let reference = choreography(|millis| Some(dancing_tag(millis)));
        let player = [PlayerPose::new(at(2_500), tagged_pose(0.0))];
        let assessment = MoveJudge::default().assess(
            &reference,
            one_second_move(2_000),
            &player,
            |_: &Pose, _: &Pose| None,
        );
        assert_eq!(
            assessment,
            Some(MoveAssessment::Judged {
                judgement: Judgement::Miss,
                similarity: PoseSimilarity::NONE,
            })
        );
    }

    #[test]
    fn assesses_nothing_for_a_move_without_reference_poses() {
        let player = [PlayerPose::new(at(2_000), tagged_pose(0.0))];
        assert_eq!(
            MoveJudge::default().assess(
                &single_pose_at(0),
                one_second_move(2_000),
                &player,
                similarity_by_tag
            ),
            None
        );
    }

    #[test]
    fn gives_the_judgement_of_an_outcome() {
        assert_eq!(
            MoveOutcome::Judged(Judgement::Good).judgement(),
            Some(Judgement::Good)
        );
        assert_eq!(MoveOutcome::Unseen.judgement(), None);
    }

    #[test]
    fn makes_a_move_judgeable_once_its_last_window_closes() {
        let dance_move = one_second_move(2_000);
        assert_eq!(MoveJudge::default().judgeable_from(dance_move), at(3_500));
        assert_eq!(judge_with_lag(0).judgeable_from(dance_move), at(3_000));
    }

    #[test]
    fn passes_the_reference_pose_first_and_the_player_pose_second() {
        let reference = single_pose_at(1_000);
        let player = [PlayerPose::new(at(1_000), tagged_pose(0.5))];
        // Matches only when the reference pose, tagged 0, comes first.
        let ordered = |reference: &Pose, player: &Pose| {
            Some(
                if player == &tagged_pose(0.5) && reference == &tagged_pose(0.0) {
                    PoseSimilarity::PERFECT
                } else {
                    PoseSimilarity::NONE
                },
            )
        };
        assert_eq!(
            MoveJudge::default().judge(&reference, one_second_move(1_000), &player, ordered),
            Some(Judgement::Perfect)
        );
    }

    #[test]
    fn judges_with_the_pose_comparison_of_this_crate() {
        use crate::test_support::{arms_up, choreography_of_poses, opposite_of_arms_up, threshold};
        use crate::{PoseComparison, ReferenceMirroring};

        let reference = choreography_of_poses(|_| Some(arms_up()));
        let dance_move = one_second_move(2_000);
        let comparison = PoseComparison::new(threshold());
        let compare = |reference: &Pose, player: &Pose| {
            comparison.compare_poses(reference, player, ReferenceMirroring::AsIs)
        };
        let copying: Vec<PlayerPose> = (2_000..=3_000)
            .step_by(100)
            .map(|millis| PlayerPose::new(at(millis), arms_up()))
            .collect();
        let opposing: Vec<PlayerPose> = (2_000..=3_000)
            .step_by(100)
            .map(|millis| PlayerPose::new(at(millis), opposite_of_arms_up()))
            .collect();
        let judge = MoveJudge::default();
        assert_eq!(
            judge.judge(&reference, dance_move, &copying, compare),
            Some(Judgement::Perfect)
        );
        assert_eq!(
            judge.judge(&reference, dance_move, &opposing, compare),
            Some(Judgement::Miss)
        );
    }
}
