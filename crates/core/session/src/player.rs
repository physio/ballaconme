//! The players of a round, how many they are, and their scorecards.

use core::fmt;

use scoring::Scorecard;

/// How many players a round has: from 1 to [`PlayerCount::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlayerCount(u8);

impl PlayerCount {
    /// One player.
    pub const ONE: Self = Self(1);
    /// The most players a round can have: one webcam films at most four students side by side.
    pub const MAX: Self = Self(4);

    /// `count` players.
    ///
    /// # Errors
    ///
    /// Returns [`PlayerCountError`] when `count` is zero or above [`PlayerCount::MAX`].
    pub const fn new(count: u8) -> Result<Self, PlayerCountError> {
        if count >= Self::ONE.0 && count <= Self::MAX.0 {
            Ok(Self(count))
        } else {
            Err(PlayerCountError(count))
        }
    }

    /// How many players.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    /// The players, from player 1 on.
    pub fn players(self) -> impl ExactSizeIterator<Item = Player> {
        (0..self.0).map(Player)
    }

    /// The player at `index`, from 0, or `None` when there are not that many players.
    #[must_use]
    pub const fn player(self, index: u8) -> Option<Player> {
        if index < self.0 {
            Some(Player(index))
        } else {
            None
        }
    }

    /// Whether `player` is one of these players.
    #[must_use]
    pub const fn includes(self, player: Player) -> bool {
        player.0 < self.0
    }
}

impl Default for PlayerCount {
    fn default() -> Self {
        Self::ONE
    }
}

/// A round cannot have this many players. Holds the rejected count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerCountError(pub u8);

impl fmt::Display for PlayerCountError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a round has from {} to {} players, got {}",
            PlayerCount::ONE.0,
            PlayerCount::MAX.0,
            self.0
        )
    }
}

impl std::error::Error for PlayerCountError {}

/// A player of a round, by their place among the players: player 1 is the first.
///
/// A player only comes from a [`PlayerCount`], so their index is always below
/// [`PlayerCount::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Player(u8);

impl Player {
    /// Player 1, the only player of a round of one.
    pub const FIRST: Self = Self(0);

    /// The player's index among the players, from 0.
    #[must_use]
    pub const fn index(self) -> u8 {
        self.0
    }

    /// The player's number, from 1, as players are called.
    #[must_use]
    pub const fn number(self) -> u8 {
        self.0 + 1
    }
}

impl fmt::Display for Player {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "player {}", self.number())
    }
}

/// One scorecard per player of a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Scorecards {
    players: PlayerCount,
    cards: [Scorecard; PlayerCount::MAX.0 as usize],
}

impl Scorecards {
    /// An empty scorecard for each of `players`.
    #[must_use]
    pub const fn new(players: PlayerCount) -> Self {
        Self {
            players,
            cards: [Scorecard::new(); PlayerCount::MAX.0 as usize],
        }
    }

    /// How many players there are.
    #[must_use]
    pub const fn players(&self) -> PlayerCount {
        self.players
    }

    /// The scorecard of `player`, or `None` when they are not one of the players.
    #[must_use]
    pub const fn get(&self, player: Player) -> Option<Scorecard> {
        if self.players.includes(player) {
            Some(self.cards[player.0 as usize])
        } else {
            None
        }
    }

    /// Each player with their scorecard, from player 1 on.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (Player, Scorecard)> + '_ {
        self.players.players().zip(self.cards.iter().copied())
    }

    /// Replaces the scorecard of `player`. Ignored when they are not one of the players.
    pub(crate) fn set(&mut self, player: Player, scorecard: Scorecard) {
        if self.players.includes(player) {
            self.cards[usize::from(player.0)] = scorecard;
        }
    }
}

#[cfg(test)]
mod tests {
    use choreography::{DanceSegment, DanceSegments, FrameRate, MoveLength, Timestamp, VideoInfo};
    use core::time::Duration;
    use scoring::Judgement;

    use super::*;

    fn count(players: u8) -> PlayerCount {
        PlayerCount::new(players).unwrap()
    }

    fn a_judged_card() -> Scorecard {
        let video = VideoInfo::new(Duration::from_secs(10), FrameRate::new(30.0).unwrap());
        let segment =
            DanceSegment::new(Timestamp::from_millis(1_000), Timestamp::from_millis(3_000))
                .unwrap();
        let moves = DanceSegments::new(video, vec![segment])
            .unwrap()
            .moves(MoveLength::default());
        Scorecard::new().record(moves[0], Judgement::Good).unwrap()
    }

    #[test]
    fn counts_one_to_four_players() {
        for players in 1..=4 {
            assert_eq!(count(players).get(), players);
        }
        assert_eq!(PlayerCount::default(), PlayerCount::ONE);
    }

    #[test]
    fn refuses_no_player_and_more_than_four() {
        assert_eq!(PlayerCount::new(0), Err(PlayerCountError(0)));
        assert_eq!(PlayerCount::new(5), Err(PlayerCountError(5)));
        assert_eq!(PlayerCount::new(u8::MAX), Err(PlayerCountError(u8::MAX)));
    }

    #[test]
    fn explains_a_refused_count() {
        assert_eq!(
            PlayerCountError(5).to_string(),
            "a round has from 1 to 4 players, got 5"
        );
    }

    #[test]
    fn lists_the_players_from_player_one() {
        let numbers: Vec<_> = count(3).players().map(Player::number).collect();
        assert_eq!(numbers, [1, 2, 3]);
        let indices: Vec<_> = count(3).players().map(Player::index).collect();
        assert_eq!(indices, [0, 1, 2]);
        assert_eq!(
            PlayerCount::ONE.players().collect::<Vec<_>>(),
            [Player::FIRST]
        );
    }

    #[test]
    fn gives_a_player_only_below_the_count() {
        assert_eq!(count(2).player(1).map(Player::number), Some(2));
        assert_eq!(count(2).player(2), None);
        assert_eq!(PlayerCount::MAX.player(3).map(Player::index), Some(3));
        assert_eq!(PlayerCount::MAX.player(4), None);
    }

    #[test]
    fn includes_only_its_own_players() {
        let fourth = PlayerCount::MAX.player(3).unwrap();
        assert!(PlayerCount::MAX.includes(fourth));
        assert!(!count(3).includes(fourth));
        assert!(PlayerCount::ONE.includes(Player::FIRST));
    }

    #[test]
    fn names_a_player_by_number() {
        assert_eq!(Player::FIRST.to_string(), "player 1");
        assert_eq!(count(4).player(3).unwrap().to_string(), "player 4");
    }

    #[test]
    fn starts_with_an_empty_scorecard_per_player() {
        let cards = Scorecards::new(count(3));
        assert_eq!(cards.players(), count(3));
        assert_eq!(cards.iter().len(), 3);
        assert!(cards.iter().all(|(_, card)| card == Scorecard::new()));
    }

    #[test]
    fn keeps_each_players_scorecard_apart() {
        let mut cards = Scorecards::new(count(2));
        let second = count(2).player(1).unwrap();
        cards.set(second, a_judged_card());
        assert_eq!(cards.get(Player::FIRST), Some(Scorecard::new()));
        assert_eq!(cards.get(second), Some(a_judged_card()));
        let listed: Vec<_> = cards.iter().map(|(player, _)| player).collect();
        assert_eq!(listed, [Player::FIRST, second]);
    }

    #[test]
    fn has_no_scorecard_for_someone_who_is_not_a_player() {
        let mut cards = Scorecards::new(PlayerCount::ONE);
        let fourth = PlayerCount::MAX.player(3).unwrap();
        cards.set(fourth, a_judged_card());
        assert_eq!(cards.get(fourth), None);
        assert_eq!(cards, Scorecards::new(PlayerCount::ONE));
    }
}
