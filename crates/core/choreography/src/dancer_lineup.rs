//! The dancer line-up: which candidate each player follows, when the reference video shows
//! several dancers with different parts.

use core::fmt;

use crate::TrackId;

/// The teacher's choice of a player's dancer for each player, from player 1: one to
/// [`DancerLineup::MAX_PLAYERS`] track ids of candidates, the same one possibly more than once.
///
/// Without a line-up every player follows the reference dancer. The cast checks that every
/// player's dancer is one of its candidates.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DancerLineup(Vec<TrackId>);

/// Why a list of player's dancers is not a dancer line-up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DancerLineupError {
    /// No player at all.
    Empty,
    /// More players than a round can have. Holds how many were given.
    TooManyPlayers(usize),
}

impl fmt::Display for DancerLineupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("a dancer line-up needs at least one player"),
            Self::TooManyPlayers(count) => write!(
                f,
                "a dancer line-up has at most {} players, not {count}",
                DancerLineup::MAX_PLAYERS
            ),
        }
    }
}

impl std::error::Error for DancerLineupError {}

impl DancerLineup {
    /// The most players a round has, and so a line-up.
    pub const MAX_PLAYERS: usize = 4;

    /// The line-up where player *n* follows the *n*-th of `dancers`.
    ///
    /// # Errors
    ///
    /// Returns [`DancerLineupError::Empty`] without dancers, and
    /// [`DancerLineupError::TooManyPlayers`] with more than [`DancerLineup::MAX_PLAYERS`].
    pub fn new(dancers: Vec<TrackId>) -> Result<Self, DancerLineupError> {
        match dancers.len() {
            0 => Err(DancerLineupError::Empty),
            count if count > Self::MAX_PLAYERS => Err(DancerLineupError::TooManyPlayers(count)),
            _ => Ok(Self(dancers)),
        }
    }

    /// The player's dancers, from player 1. Never empty.
    #[must_use]
    pub fn dancers(&self) -> &[TrackId] {
        &self.0
    }

    /// How many players the line-up gives a dancer to: from 1 to
    /// [`DancerLineup::MAX_PLAYERS`].
    #[must_use]
    pub fn player_count(&self) -> usize {
        self.0.len()
    }

    /// The dancer of the player at `index`, from 0 for player 1, or `None` past the line-up.
    #[must_use]
    pub fn dancer_of(&self, index: usize) -> Option<TrackId> {
        self.0.get(index).copied()
    }

    /// Whether the players follow different dancers: at least two of them do not follow the
    /// same one.
    #[must_use]
    pub fn differs(&self) -> bool {
        self.0.iter().any(|&dancer| dancer != self.0[0])
    }

    /// The same line-up with each player's dancer replaced by `follow` of it.
    #[must_use]
    pub(crate) fn followed(&self, follow: impl Fn(TrackId) -> TrackId) -> Self {
        Self(self.0.iter().map(|&dancer| follow(dancer)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: &[u32]) -> Vec<TrackId> {
        values.iter().copied().map(TrackId::new).collect()
    }

    #[test]
    fn gives_each_player_their_dancer_from_player_one() {
        let lineup = DancerLineup::new(ids(&[4, 2])).unwrap();
        assert_eq!(lineup.dancers(), ids(&[4, 2]).as_slice());
        assert_eq!(lineup.player_count(), 2);
        assert_eq!(lineup.dancer_of(0), Some(TrackId::new(4)));
        assert_eq!(lineup.dancer_of(1), Some(TrackId::new(2)));
        assert!(lineup.differs());
    }

    #[test]
    fn lets_several_players_follow_the_same_dancer() {
        let lineup = DancerLineup::new(ids(&[3, 3, 5, 5])).unwrap();
        assert_eq!(lineup.player_count(), 4);
        assert!(lineup.differs());
        let together = DancerLineup::new(ids(&[3, 3, 3])).unwrap();
        assert!(!together.differs(), "everyone follows dancer 3");
    }

    #[test]
    fn a_single_player_follows_one_dancer_and_nobody_differs() {
        let lineup = DancerLineup::new(ids(&[7])).unwrap();
        assert_eq!(lineup.player_count(), 1);
        assert!(!lineup.differs());
        assert_eq!(lineup.dancer_of(1), None, "past the line-up");
    }

    #[test]
    fn refuses_a_line_up_without_players_or_with_too_many() {
        assert_eq!(DancerLineup::new(Vec::new()), Err(DancerLineupError::Empty));
        assert_eq!(
            DancerLineup::new(ids(&[1, 2, 3, 4, 5])),
            Err(DancerLineupError::TooManyPlayers(5))
        );
        assert!(
            DancerLineup::new(ids(&[1, 2, 3, 4])).is_ok(),
            "four is the most"
        );
        assert!(
            DancerLineupError::TooManyPlayers(5)
                .to_string()
                .contains("at most 4")
        );
        assert!(
            DancerLineupError::Empty
                .to_string()
                .contains("at least one")
        );
    }

    #[test]
    fn follows_each_dancer_to_where_they_went() {
        let lineup = DancerLineup::new(ids(&[1, 3, 1])).unwrap();
        let followed = lineup.followed(|id| {
            if id == TrackId::new(3) {
                TrackId::new(2)
            } else {
                id
            }
        });
        assert_eq!(followed.dancers(), ids(&[1, 2, 1]).as_slice());
        assert_eq!(
            lineup.followed(|_| TrackId::new(9)).dancers(),
            ids(&[9, 9, 9]).as_slice()
        );
    }
}
