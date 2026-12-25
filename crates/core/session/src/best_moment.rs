//! The best moment of each player in a round, for the replay on the results screen.
//!
//! Only poses: the player's poses the round already judged and their dancer's reference poses.
//! Never a camera image. A round keeps them in memory while it runs, hands them over with its
//! results, and keeps nothing afterwards.

use choreography::{Move, PoseSample, ReferenceMirroring};
use scoring::{Judgement, PlayerPose, PoseSimilarity};

use crate::Player;

/// The judged move a player danced best in a round, with the poses the replay shows: the
/// player's poses in its move window and their dancer's reference poses in the move.
///
/// A best moment holds poses only, never an image, and at most [`BestMoment::MAX_POSES`] of
/// each kind, so that it stays small whatever the move length, the lag tolerance and the
/// camera's frame rate.
#[derive(Debug, Clone, PartialEq)]
pub struct BestMoment {
    player: Player,
    dance_move: Move,
    judgement: Judgement,
    similarity: PoseSimilarity,
    mirroring: ReferenceMirroring,
    reference_poses: Vec<PoseSample>,
    player_poses: Vec<PlayerPose>,
}

impl BestMoment {
    /// The most player poses, and the most reference poses, a best moment keeps: enough for a
    /// smooth replay of the longest move (5 s, plus a lag tolerance of 2 s) at about 13 poses a
    /// second, and of the default move (1 s, plus 0.5 s) at 60 poses a second.
    pub const MAX_POSES: usize = 90;

    /// The best moment of `player` on `dance_move`, judged `judgement` from its move
    /// `similarity`, comparing with `mirroring`: the `reference_poses` of their dancer in the
    /// move (gaps are left out) and the `player_poses` in its move window, in any order.
    ///
    /// Both kinds of poses are put in timeline order, and thinned out evenly, keeping the first
    /// and the last, when there are more than [`BestMoment::MAX_POSES`].
    #[must_use]
    pub fn new(
        player: Player,
        dance_move: Move,
        judgement: Judgement,
        similarity: PoseSimilarity,
        mirroring: ReferenceMirroring,
        reference_poses: Vec<PoseSample>,
        player_poses: Vec<PlayerPose>,
    ) -> Self {
        let mut reference_poses: Vec<PoseSample> = reference_poses
            .into_iter()
            .filter(|sample| !sample.is_gap())
            .collect();
        reference_poses.sort_by_key(PoseSample::timestamp);
        let mut player_poses = player_poses;
        player_poses.sort_by_key(PlayerPose::timestamp);
        Self {
            player,
            dance_move,
            judgement,
            similarity,
            mirroring,
            reference_poses: thin_evenly(reference_poses, Self::MAX_POSES),
            player_poses: thin_evenly(player_poses, Self::MAX_POSES),
        }
    }

    /// The player whose best moment it is.
    #[must_use]
    pub const fn player(&self) -> Player {
        self.player
    }

    /// The move they danced best.
    #[must_use]
    pub const fn dance_move(&self) -> Move {
        self.dance_move
    }

    /// Their judgement on it.
    #[must_use]
    pub const fn judgement(&self) -> Judgement {
        self.judgement
    }

    /// Their move similarity on it.
    #[must_use]
    pub const fn similarity(&self) -> PoseSimilarity {
        self.similarity
    }

    /// How the player's poses were compared with the reference poses: the replay shows the
    /// player the same way, so that a well danced move looks like the dancer's.
    #[must_use]
    pub const fn mirroring(&self) -> ReferenceMirroring {
        self.mirroring
    }

    /// The reference poses of the player's dancer in the move, in timeline order, without gaps.
    #[must_use]
    pub fn reference_poses(&self) -> &[PoseSample] {
        &self.reference_poses
    }

    /// The player's poses in the move window, in timeline order, as the camera saw them (not
    /// mirrored).
    #[must_use]
    pub fn player_poses(&self) -> &[PlayerPose] {
        &self.player_poses
    }
}

/// The best moment of each player of a round who has one, in player order: at most one per
/// player.
///
/// A player's best moment is the judged move with the highest move similarity: since the
/// judgement thresholds map a higher similarity to the same or a better judgement, a PERFECT
/// always beats a GOOD, and between two PERFECT moves the one closer to the dancer wins.
/// Between two moves with the same similarity, the earlier one stays. A player with no judged
/// move (an absent player, or one whose dancer rested the whole round) has none.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BestMoments {
    moments: Vec<BestMoment>,
}

impl BestMoments {
    /// No best moment yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            moments: Vec::new(),
        }
    }

    /// The best moment of `player`, or `None` when they have none.
    #[must_use]
    pub fn get(&self, player: Player) -> Option<&BestMoment> {
        self.moments.iter().find(|moment| moment.player() == player)
    }

    /// The best moments, in player order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &BestMoment> + '_ {
        self.moments.iter()
    }

    /// How many players have a best moment.
    #[must_use]
    pub fn len(&self) -> usize {
        self.moments.len()
    }

    /// Whether no player has a best moment.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.moments.is_empty()
    }

    /// Whether a move of `player` judged with `similarity`, after every move offered so far,
    /// would become their best moment: they have none yet, or its similarity is strictly
    /// higher than their best moment's.
    #[must_use]
    pub fn would_improve(&self, player: Player, similarity: PoseSimilarity) -> bool {
        self.get(player)
            .is_none_or(|best| similarity > best.similarity())
    }

    /// Keeps `moment` as its player's best moment when it would improve on theirs (see
    /// [`BestMoments::would_improve`]), dropping the one it replaces with its poses. Moves are
    /// offered in timeline order, so the earlier of two equal moves stays. Returns whether
    /// `moment` was kept.
    pub fn offer(&mut self, moment: BestMoment) -> bool {
        if !self.would_improve(moment.player(), moment.similarity()) {
            return false;
        }
        match self
            .moments
            .binary_search_by_key(&moment.player(), BestMoment::player)
        {
            Ok(index) => self.moments[index] = moment,
            Err(index) => self.moments.insert(index, moment),
        }
        true
    }
}

/// At most `max` of `items`, spread evenly over them, keeping the first and the last: all of
/// them when there are no more than `max`. Keeps none when `max` is 0, and the first when it
/// is 1.
fn thin_evenly<T>(items: Vec<T>, max: usize) -> Vec<T> {
    let count = items.len();
    if count <= max {
        return items;
    }
    if max <= 1 {
        return items.into_iter().take(max).collect();
    }
    // The index of each item kept, rounded to the nearest: strictly increasing, since
    // `count > max`, from 0 to `count - 1`.
    let mut kept = (0..max)
        .map(|step| (step * (count - 1) + (max - 1) / 2) / (max - 1))
        .peekable();
    items
        .into_iter()
        .enumerate()
        .filter_map(|(index, item)| {
            if kept.peek() == Some(&index) {
                kept.next();
                Some(item)
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use body::{Keypoint, Pose};
    use choreography::{DanceSegment, DanceSegments, FrameRate, MoveLength, Timestamp, VideoInfo};

    use super::*;
    use crate::PlayerCount;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn player(index: u8) -> Player {
        PlayerCount::MAX.player(index).unwrap()
    }

    fn similarity(value: f32) -> PoseSimilarity {
        PoseSimilarity::new(value).unwrap()
    }

    /// The move from 2 s to 3 s of a ten-second video.
    fn the_move() -> Move {
        let video = VideoInfo::new(Duration::from_secs(10), FrameRate::new(25.0).unwrap());
        let segment = DanceSegment::new(at(2_000), at(3_000)).unwrap();
        let segments = DanceSegments::new(video, vec![segment]).unwrap();
        segments.moves(MoveLength::DEFAULT)[0]
    }

    /// A pose whose every keypoint is at (`x`, 0.5), so that poses can be told apart.
    fn pose(x: f32) -> Pose {
        Pose::from_fn(|_| Keypoint::from_raw(x, 0.5, 0.9).unwrap())
    }

    fn player_poses(millis: impl IntoIterator<Item = u64>) -> Vec<PlayerPose> {
        millis
            .into_iter()
            .map(|millis| PlayerPose::new(at(millis), pose(0.5)))
            .collect()
    }

    fn moment_of(player: Player, similarity: PoseSimilarity, mark: f32) -> BestMoment {
        BestMoment::new(
            player,
            the_move(),
            Judgement::Good,
            similarity,
            ReferenceMirroring::Mirrored,
            vec![PoseSample::found(at(2_000), pose(mark))],
            vec![PlayerPose::new(at(2_100), pose(mark))],
        )
    }

    fn timestamps(poses: &[PlayerPose]) -> Vec<Timestamp> {
        poses.iter().map(PlayerPose::timestamp).collect()
    }

    #[test]
    fn keeps_what_the_replay_shows_of_a_best_moment() {
        let moment = BestMoment::new(
            player(1),
            the_move(),
            Judgement::Perfect,
            similarity(0.95),
            ReferenceMirroring::AsIs,
            vec![
                PoseSample::found(at(2_000), pose(0.1)),
                PoseSample::found(at(2_100), pose(0.2)),
            ],
            player_poses([2_050, 2_150]),
        );
        assert_eq!(moment.player(), player(1));
        assert_eq!(moment.dance_move(), the_move());
        assert_eq!(moment.judgement(), Judgement::Perfect);
        assert_eq!(moment.similarity(), similarity(0.95));
        assert_eq!(moment.mirroring(), ReferenceMirroring::AsIs);
        assert_eq!(moment.reference_poses().len(), 2);
        assert_eq!(timestamps(moment.player_poses()), [at(2_050), at(2_150)]);
    }

    #[test]
    fn leaves_the_gaps_of_the_reference_out() {
        let moment = BestMoment::new(
            Player::FIRST,
            the_move(),
            Judgement::Ok,
            similarity(0.6),
            ReferenceMirroring::Mirrored,
            vec![
                PoseSample::gap(at(2_000)),
                PoseSample::found(at(2_100), pose(0.2)),
                PoseSample::gap(at(2_200)),
            ],
            Vec::new(),
        );
        let kept: Vec<Timestamp> = moment
            .reference_poses()
            .iter()
            .map(PoseSample::timestamp)
            .collect();
        assert_eq!(kept, [at(2_100)]);
        assert_eq!(moment.player_poses(), []);
    }

    #[test]
    fn puts_the_poses_in_timeline_order() {
        let moment = BestMoment::new(
            Player::FIRST,
            the_move(),
            Judgement::Good,
            similarity(0.8),
            ReferenceMirroring::Mirrored,
            vec![
                PoseSample::found(at(2_200), pose(0.3)),
                PoseSample::found(at(2_000), pose(0.1)),
            ],
            player_poses([2_300, 2_100, 2_200]),
        );
        assert_eq!(
            timestamps(moment.player_poses()),
            [at(2_100), at(2_200), at(2_300)]
        );
        assert_eq!(moment.reference_poses()[0].timestamp(), at(2_000));
    }

    #[test]
    fn keeps_at_most_max_poses_of_each_kind_from_the_first_to_the_last() {
        // 7 s at 60 fps: far more than a best moment keeps.
        let many: Vec<u64> = (0..420).map(|frame| 2_000 + frame * 1_000 / 60).collect();
        let reference = many
            .iter()
            .map(|&millis| PoseSample::found(at(millis), pose(0.5)))
            .collect();
        let moment = BestMoment::new(
            Player::FIRST,
            the_move(),
            Judgement::Perfect,
            similarity(1.0),
            ReferenceMirroring::Mirrored,
            reference,
            player_poses(many.iter().copied()),
        );
        assert_eq!(moment.player_poses().len(), BestMoment::MAX_POSES);
        assert_eq!(moment.reference_poses().len(), BestMoment::MAX_POSES);
        let kept = timestamps(moment.player_poses());
        assert_eq!(kept.first(), Some(&at(many[0])));
        assert_eq!(kept.last(), Some(&at(*many.last().unwrap())));
        assert!(kept.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn keeps_every_pose_up_to_the_limit() {
        let millis: Vec<u64> = (0..BestMoment::MAX_POSES as u64)
            .map(|frame| 2_000 + frame * 10)
            .collect();
        let moment = BestMoment::new(
            Player::FIRST,
            the_move(),
            Judgement::Perfect,
            similarity(1.0),
            ReferenceMirroring::Mirrored,
            Vec::new(),
            player_poses(millis.iter().copied()),
        );
        assert_eq!(moment.player_poses().len(), BestMoment::MAX_POSES);
        assert_eq!(moment.reference_poses(), []);
    }

    #[test]
    fn thins_out_evenly_keeping_the_ends() {
        assert_eq!(thin_evenly((0..10).collect(), 4), [0, 3, 6, 9]);
        assert_eq!(thin_evenly((0..5).collect(), 2), [0, 4]);
        assert_eq!(thin_evenly((0..91).collect(), 90).len(), 90);
    }

    #[test]
    fn thins_out_nothing_within_the_limit() {
        assert_eq!(thin_evenly(vec![1, 2, 3], 3), [1, 2, 3]);
        assert_eq!(thin_evenly(Vec::<u8>::new(), 0), Vec::<u8>::new());
        assert_eq!(thin_evenly(Vec::<u8>::new(), 5), Vec::<u8>::new());
    }

    #[test]
    fn thins_out_to_the_first_or_to_nothing_with_a_tiny_limit() {
        assert_eq!(thin_evenly(vec![7, 8, 9], 1), [7]);
        assert_eq!(thin_evenly(vec![7, 8, 9], 0), Vec::<i32>::new());
    }

    #[test]
    fn has_no_best_moment_at_first() {
        let moments = BestMoments::new();
        assert!(moments.is_empty());
        assert_eq!(moments.len(), 0);
        assert_eq!(moments.get(Player::FIRST), None);
        assert!(moments.would_improve(Player::FIRST, PoseSimilarity::NONE));
        assert_eq!(BestMoments::default(), moments);
    }

    #[test]
    fn keeps_the_first_move_offered_for_a_player() {
        let mut moments = BestMoments::new();
        assert!(moments.offer(moment_of(Player::FIRST, PoseSimilarity::NONE, 0.1)));
        assert_eq!(moments.len(), 1);
        assert_eq!(
            moments.get(Player::FIRST).map(BestMoment::similarity),
            Some(PoseSimilarity::NONE)
        );
    }

    #[test]
    fn replaces_a_best_moment_with_a_strictly_better_move() {
        let mut moments = BestMoments::new();
        moments.offer(moment_of(Player::FIRST, similarity(0.7), 0.1));
        assert!(moments.would_improve(Player::FIRST, similarity(0.71)));
        assert!(moments.offer(moment_of(Player::FIRST, similarity(0.71), 0.2)));
        let best = moments.get(Player::FIRST).unwrap();
        assert_eq!(best.similarity(), similarity(0.71));
        assert_eq!(best.player_poses()[0].pose(), &pose(0.2));
        assert_eq!(moments.len(), 1);
    }

    #[test]
    fn keeps_the_earlier_of_two_equally_good_moves() {
        let mut moments = BestMoments::new();
        moments.offer(moment_of(Player::FIRST, similarity(0.9), 0.1));
        assert!(!moments.would_improve(Player::FIRST, similarity(0.9)));
        assert!(!moments.offer(moment_of(Player::FIRST, similarity(0.9), 0.2)));
        assert_eq!(
            moments.get(Player::FIRST).unwrap().player_poses()[0].pose(),
            &pose(0.1)
        );
    }

    #[test]
    fn keeps_a_best_moment_over_a_worse_move() {
        let mut moments = BestMoments::new();
        moments.offer(moment_of(Player::FIRST, similarity(0.9), 0.1));
        assert!(!moments.offer(moment_of(Player::FIRST, similarity(0.2), 0.2)));
        assert_eq!(
            moments.get(Player::FIRST).map(BestMoment::similarity),
            Some(similarity(0.9))
        );
    }

    #[test]
    fn keeps_one_best_moment_per_player_in_player_order() {
        let mut moments = BestMoments::new();
        moments.offer(moment_of(player(3), similarity(0.5), 0.4));
        moments.offer(moment_of(player(1), similarity(0.5), 0.2));
        moments.offer(moment_of(player(3), similarity(0.6), 0.5));
        let players: Vec<Player> = moments.iter().map(BestMoment::player).collect();
        assert_eq!(players, [player(1), player(3)]);
        assert_eq!(moments.get(player(0)), None);
        assert_eq!(moments.get(player(2)), None);
        // A better move of one player never beats another player's best moment.
        assert_eq!(
            moments.get(player(1)).map(BestMoment::similarity),
            Some(similarity(0.5))
        );
    }
}
