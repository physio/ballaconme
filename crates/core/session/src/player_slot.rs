//! Player slots and player identification: by zone or by bib colour, the same for every player
//! of a round.

use body::MostProminentPerson;

use crate::{
    BibColour, BibColours, FrameAspect, LivePoses, Player, PlayerAssignment, PlayerBibs,
    PlayerCount, PlayerZones, Zone,
};

/// How a player is identified in the camera frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerSlot {
    /// By where they stand.
    Zone(Zone),
    /// By the colour of their bib.
    Bib(BibColour),
}

/// The player slots of a round: how many players there are and how each one is identified,
/// the same way for all of them. Each player's slot is their own: player `n` has zone `n`, or
/// a bib colour no other player has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerSlots {
    /// Each player is identified by their zone.
    Zones(PlayerCount),
    /// Each player is identified by their bib colour, with a zone fallback.
    Bibs(BibColours),
}

impl PlayerSlots {
    /// How many players there are.
    #[must_use]
    pub const fn players(&self) -> PlayerCount {
        match self {
            Self::Zones(players) => *players,
            Self::Bibs(bibs) => bibs.players(),
        }
    }

    /// The player slot of `player`, or `None` when they are not one of the players.
    #[must_use]
    pub fn slot(&self, player: Player) -> Option<PlayerSlot> {
        match self {
            Self::Zones(players) => Zone::of(player, *players).map(PlayerSlot::Zone),
            Self::Bibs(bibs) => bibs.colour_of(player).map(PlayerSlot::Bib),
        }
    }

    /// The bib colours of the players, or `None` when they are identified by zone.
    #[must_use]
    pub const fn bib_colours(&self) -> Option<&BibColours> {
        match self {
            Self::Zones(_) => None,
            Self::Bibs(bibs) => Some(bibs),
        }
    }
}

impl Default for PlayerSlots {
    /// One player, identified by zone: the whole frame.
    fn default() -> Self {
        Self::Zones(PlayerCount::ONE)
    }
}

/// Player assignment as the player slots of a round say: by zone, or by bib colour with a zone
/// fallback.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerIdentification {
    /// Players identified by zone.
    Zones(PlayerZones),
    /// Players identified by bib colour.
    Bibs(PlayerBibs),
}

impl PlayerIdentification {
    /// The player identification of `slots`, in camera frames of `aspect`, trusting the
    /// keypoints reliable under `rule`. Nobody was seen yet.
    #[must_use]
    pub fn new(slots: &PlayerSlots, aspect: FrameAspect, rule: MostProminentPerson) -> Self {
        match slots {
            PlayerSlots::Zones(players) => Self::Zones(PlayerZones::new(*players, aspect, rule)),
            PlayerSlots::Bibs(bibs) => Self::Bibs(PlayerBibs::new(*bibs, aspect, rule)),
        }
    }

    /// How many players there are.
    #[must_use]
    pub const fn players(&self) -> PlayerCount {
        match self {
            Self::Zones(zones) => zones.players(),
            Self::Bibs(bibs) => bibs.players(),
        }
    }

    /// Whether the live poses must carry each person's torso colour: by bib colour.
    #[must_use]
    pub const fn needs_torso_colours(&self) -> bool {
        matches!(self, Self::Bibs(_))
    }

    /// Assigns the people of one camera frame to the players.
    pub fn assign(&mut self, live: &LivePoses) -> PlayerAssignment {
        match self {
            Self::Zones(zones) => zones.assign(live.poses()),
            Self::Bibs(bibs) => bibs.assign(live),
        }
    }
}

#[cfg(test)]
mod tests {
    use body::{Confidence, Keypoint, Pose};

    use super::*;
    use crate::{Hue, MonotonicInstant, TorsoColour};

    fn count(players: u8) -> PlayerCount {
        PlayerCount::new(players).unwrap()
    }

    fn player(index: u8) -> Player {
        PlayerCount::MAX.player(index).unwrap()
    }

    fn bibs(colours: &[BibColour]) -> PlayerSlots {
        PlayerSlots::Bibs(BibColours::new(colours).unwrap())
    }

    fn rule() -> MostProminentPerson {
        MostProminentPerson::new(Confidence::new(0.3).unwrap())
    }

    /// A person half the frame high, standing at camera x.
    fn person(x: f32) -> Pose {
        Pose::from_fn(|landmark| {
            #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
            let down = landmark.index() as f32 / 32.0;
            let side = if landmark.index() % 2 == 0 {
                0.05
            } else {
                -0.05
            };
            Keypoint::from_raw(x + side, 0.2 + down, 0.9).unwrap()
        })
    }

    #[test]
    fn gives_player_n_zone_n_by_zone() {
        let slots = PlayerSlots::Zones(count(3));
        assert_eq!(slots.players(), count(3));
        assert_eq!(
            slots.slot(player(1)),
            Some(PlayerSlot::Zone(Zone::of(player(1), count(3)).unwrap()))
        );
        assert_eq!(slots.slot(player(3)), None);
        assert_eq!(slots.bib_colours(), None);
    }

    #[test]
    fn gives_each_player_their_bib_colour_by_bib() {
        let slots = bibs(&[BibColour::Green, BibColour::Orange]);
        assert_eq!(slots.players(), count(2));
        assert_eq!(
            slots.slot(player(1)),
            Some(PlayerSlot::Bib(BibColour::Orange))
        );
        assert_eq!(slots.slot(player(2)), None);
        assert_eq!(slots.bib_colours().map(BibColours::players), Some(count(2)));
    }

    #[test]
    fn has_one_player_in_the_whole_frame_by_default() {
        assert_eq!(PlayerSlots::default(), PlayerSlots::Zones(PlayerCount::ONE));
        assert_eq!(PlayerSlots::default().players(), PlayerCount::ONE);
    }

    #[test]
    fn identifies_by_zone_without_torso_colours() {
        let mut identification = PlayerIdentification::new(
            &PlayerSlots::Zones(count(2)),
            FrameAspect::new(2.0).unwrap(),
            rule(),
        );
        assert_eq!(identification.players(), count(2));
        assert!(!identification.needs_torso_colours());
        // Player 1 dances on the players' left, the right of the camera image.
        let live = LivePoses::new(
            MonotonicInstant::START,
            None,
            vec![person(0.5), person(1.5)],
        );
        let assignment = identification.assign(&live);
        assert_eq!(assignment.player_of(0), Some(player(1)));
        assert_eq!(assignment.player_of(1), Some(player(0)));
    }

    #[test]
    fn identifies_by_bib_colour_with_torso_colours() {
        let mut identification = PlayerIdentification::new(
            &bibs(&[BibColour::Red, BibColour::Blue]),
            FrameAspect::new(2.0).unwrap(),
            rule(),
        );
        assert_eq!(identification.players(), count(2));
        assert!(identification.needs_torso_colours());
        // The red bib stands where the blue one's zone is: the colour decides.
        let red = TorsoColour::new(Hue::new(355.0).unwrap(), 0.8).unwrap();
        let blue = TorsoColour::new(Hue::new(220.0).unwrap(), 0.8).unwrap();
        let mut colours = [Some(blue), Some(red)].into_iter();
        let live = LivePoses::new(
            MonotonicInstant::START,
            None,
            vec![person(1.5), person(0.5)],
        )
        .with_torso_colours(|_| colours.next().flatten());
        let assignment = identification.assign(&live);
        assert_eq!(assignment.player_of(0), Some(player(1)));
        assert_eq!(assignment.player_of(1), Some(player(0)));
    }
}
