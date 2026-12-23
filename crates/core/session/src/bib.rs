//! Bib colours: the palette of PE bibs, the bib colours of a round's players, and bib readings.

use core::fmt;

use crate::{Player, PlayerCount, TorsoColour};

/// Which colour a pixel shows, whatever its brightness: an angle in [0°, 360°), red at 0°,
/// yellow at 60°, green at 120°, blue at 240°.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Hue(f32);

impl Hue {
    /// The hue `degrees` round the colour circle, brought into [0°, 360°): −5° is 355°.
    ///
    /// # Errors
    ///
    /// Returns [`BibError::Hue`] when `degrees` is not finite.
    pub fn new(degrees: f32) -> Result<Self, BibError> {
        if degrees.is_finite() {
            Ok(Self::wrapped(degrees))
        } else {
            Err(BibError::Hue(degrees))
        }
    }

    /// `degrees`, finite, brought into [0°, 360°).
    pub(crate) fn wrapped(degrees: f32) -> Self {
        let wrapped = degrees.rem_euclid(360.0);
        // rem_euclid may round up to exactly 360 for tiny negative angles.
        Self(if wrapped >= 360.0 { 0.0 } else { wrapped })
    }

    /// The hue in degrees, in [0°, 360°).
    #[must_use]
    pub const fn degrees(self) -> f32 {
        self.0
    }

    /// How far apart two hues are, the short way round the circle: from 0° to 180°.
    #[must_use]
    pub fn distance(self, other: Self) -> f32 {
        let gap = (self.0 - other.0).abs();
        gap.min(360.0 - gap)
    }
}

/// The colour of a PE bib, one of the bib palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BibColour {
    /// A red bib.
    Red,
    /// An orange bib.
    Orange,
    /// A yellow bib.
    Yellow,
    /// A green bib.
    Green,
    /// A blue bib.
    Blue,
}

impl BibColour {
    /// Every bib colour of the palette, in the order of the colour circle from red.
    pub const ALL: [Self; 5] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
    ];

    /// The place of the colour in [`BibColour::ALL`].
    const fn index(self) -> usize {
        match self {
            Self::Red => 0,
            Self::Orange => 1,
            Self::Yellow => 2,
            Self::Green => 3,
            Self::Blue => 4,
        }
    }
}

impl fmt::Display for BibColour {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
        })
    }
}

/// How far from a bib colour's hue a torso colour may lie and still be that bib colour, in
/// (0°, 90°].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct HueTolerance(f32);

impl HueTolerance {
    /// The default tolerance: 30°, so that neighbouring bib colours of the palette, 30° to 85°
    /// apart, stay apart.
    pub const DEFAULT: Self = Self(30.0);
    /// The widest tolerance: a quarter of the colour circle.
    pub const MAX: Self = Self(90.0);

    /// A tolerance of `degrees`.
    ///
    /// # Errors
    ///
    /// Returns [`BibError::Tolerance`] unless `degrees` lies in (0°, 90°].
    pub fn new(degrees: f32) -> Result<Self, BibError> {
        if degrees > 0.0 && degrees <= Self::MAX.0 {
            Ok(Self(degrees))
        } else {
            Err(BibError::Tolerance(degrees))
        }
    }

    /// The tolerance in degrees.
    #[must_use]
    pub const fn degrees(self) -> f32 {
        self.0
    }
}

impl Default for HueTolerance {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The hue each bib colour shows on camera, and the hue tolerance of bib readings.
///
/// The default hues are those of common PE bibs filmed by a webcam under gym lights. They are
/// values, not constants, so that they can be calibrated for a gym later.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BibPalette {
    hues: [Hue; BibColour::ALL.len()],
    tolerance: HueTolerance,
}

impl BibPalette {
    /// How saturated a torso colour must be for a bib reading to count fully: a paler one,
    /// washed out by glare, counts less.
    const FULL_SATURATION: f32 = 0.5;

    /// The palette with `colour` showing `hue` on camera.
    #[must_use]
    pub const fn with_hue(mut self, colour: BibColour, hue: Hue) -> Self {
        self.hues[colour.index()] = hue;
        self
    }

    /// The palette with another hue tolerance.
    #[must_use]
    pub const fn with_tolerance(self, tolerance: HueTolerance) -> Self {
        Self { tolerance, ..self }
    }

    /// The hue `colour` shows on camera.
    #[must_use]
    pub const fn hue(&self, colour: BibColour) -> Hue {
        self.hues[colour.index()]
    }

    /// The hue tolerance.
    #[must_use]
    pub const fn tolerance(&self) -> HueTolerance {
        self.tolerance
    }

    /// Which player of `bibs` the torso colour `torso` shows the bib colour of, with the
    /// reading's confidence, or `None` when it is too far from every bib colour of the round or
    /// halfway between two of them.
    ///
    /// With `d` the hue distance to the nearest bib colour of the round and `d′` to the next
    /// nearest, the confidence is the lower of `1 − d / tolerance` and `(d′ − d) / tolerance`,
    /// times the saturation over [`BibPalette::FULL_SATURATION`] (at most 1).
    #[must_use]
    pub fn read(&self, torso: TorsoColour, bibs: &BibColours) -> Option<BibReading> {
        let tolerance = self.tolerance.degrees();
        let mut nearest: Option<(Player, f32)> = None;
        let mut next = f32::INFINITY;
        for (player, colour) in bibs.iter() {
            let distance = self.hue(colour).distance(torso.hue());
            match nearest {
                Some((_, best)) if distance >= best => next = next.min(distance),
                Some((_, best)) => {
                    next = best;
                    nearest = Some((player, distance));
                }
                None => nearest = Some((player, distance)),
            }
        }
        let (player, distance) = nearest?;
        let closeness = 1.0 - distance / tolerance;
        let separation = (next - distance) / tolerance;
        let saturation = (torso.saturation() / Self::FULL_SATURATION).min(1.0);
        let confidence = closeness.min(separation).min(1.0) * saturation;
        (confidence > 0.0).then_some(BibReading { player, confidence })
    }
}

impl Default for BibPalette {
    fn default() -> Self {
        Self {
            hues: [Hue(355.0), Hue(25.0), Hue(58.0), Hue(135.0), Hue(220.0)],
            tolerance: HueTolerance::DEFAULT,
        }
    }
}

/// The bib colour of each player of a round: one per player, from player 1, all different.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BibColours {
    players: PlayerCount,
    colours: [BibColour; PlayerCount::MAX.get() as usize],
}

impl BibColours {
    /// The bib colours of `colours.len()` players: player 1 wears the first.
    ///
    /// # Errors
    ///
    /// Returns [`BibError::PlayerCount`] when there is no colour or more than
    /// [`PlayerCount::MAX`], and [`BibError::Repeated`] when two players would wear the same
    /// colour.
    pub fn new(colours: &[BibColour]) -> Result<Self, BibError> {
        let count = u8::try_from(colours.len()).unwrap_or(u8::MAX);
        let players = PlayerCount::new(count).map_err(|_| BibError::PlayerCount(colours.len()))?;
        let mut stored = [BibColour::Red; PlayerCount::MAX.get() as usize];
        for (index, &colour) in colours.iter().enumerate() {
            if colours[..index].contains(&colour) {
                return Err(BibError::Repeated(colour));
            }
            stored[index] = colour;
        }
        Ok(Self {
            players,
            colours: stored,
        })
    }

    /// How many players wear a bib.
    #[must_use]
    pub const fn players(&self) -> PlayerCount {
        self.players
    }

    /// The bib colour of `player`, or `None` when they are not one of the players.
    #[must_use]
    pub fn colour_of(&self, player: Player) -> Option<BibColour> {
        self.players
            .includes(player)
            .then(|| self.colours[usize::from(player.index())])
    }

    /// Each player with their bib colour, from player 1 on.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (Player, BibColour)> + '_ {
        self.players.players().zip(self.colours.iter().copied())
    }
}

/// Which player's bib colour a torso colour shows in one frame, and how sure that is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BibReading {
    player: Player,
    confidence: f32,
}

impl BibReading {
    /// The player whose bib colour was read.
    #[must_use]
    pub const fn player(self) -> Player {
        self.player
    }

    /// How sure the reading is, in (0, 1].
    #[must_use]
    pub const fn confidence(self) -> f32 {
        self.confidence
    }
}

/// A bib colour value was not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BibError {
    /// A hue was not a finite angle.
    Hue(f32),
    /// A hue tolerance was not in (0°, 90°].
    Tolerance(f32),
    /// The bib colours were for no player, or for more than four.
    PlayerCount(usize),
    /// Two players were given the same bib colour.
    Repeated(BibColour),
    /// A torso colour's saturation was not in (0, 1].
    Saturation(f32),
}

impl fmt::Display for BibError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Hue(degrees) => write!(f, "a hue must be a finite angle, got {degrees}"),
            Self::Tolerance(degrees) => write!(
                f,
                "a hue tolerance must lie above 0° and at most {}°, got {degrees}°",
                HueTolerance::MAX.0
            ),
            Self::PlayerCount(count) => write!(
                f,
                "bib colours are for 1 to {} players, got {count}",
                PlayerCount::MAX.get()
            ),
            Self::Repeated(colour) => {
                write!(
                    f,
                    "each player needs a bib colour of their own, {colour} is given twice"
                )
            }
            Self::Saturation(saturation) => write!(
                f,
                "a torso colour's saturation must lie above 0 and at most 1, got {saturation}"
            ),
        }
    }
}

impl std::error::Error for BibError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn hue(degrees: f32) -> Hue {
        Hue::new(degrees).unwrap()
    }

    fn torso(degrees: f32) -> TorsoColour {
        TorsoColour::new(hue(degrees), 0.8).unwrap()
    }

    fn bibs(colours: &[BibColour]) -> BibColours {
        BibColours::new(colours).unwrap()
    }

    fn player(index: u8) -> Player {
        PlayerCount::MAX.player(index).unwrap()
    }

    // Hue.

    #[test]
    fn wraps_a_hue_round_the_colour_circle() {
        assert_eq!(hue(120.0).degrees(), 120.0);
        assert_eq!(hue(-5.0).degrees(), 355.0);
        assert_eq!(hue(360.0).degrees(), 0.0);
        assert_eq!(hue(725.0).degrees(), 5.0);
        assert_eq!(hue(-1e-9).degrees(), 0.0);
    }

    #[test]
    fn refuses_a_hue_that_is_not_a_number() {
        assert!(matches!(Hue::new(f32::NAN), Err(BibError::Hue(_))));
        assert_eq!(Hue::new(f32::INFINITY), Err(BibError::Hue(f32::INFINITY)));
    }

    #[test]
    fn measures_hue_distance_the_short_way_round() {
        assert_eq!(hue(10.0).distance(hue(350.0)), 20.0);
        assert_eq!(hue(350.0).distance(hue(10.0)), 20.0);
        assert_eq!(hue(0.0).distance(hue(180.0)), 180.0);
        assert_eq!(hue(42.0).distance(hue(42.0)), 0.0);
    }

    // Hue tolerance.

    #[test]
    fn accepts_a_tolerance_up_to_a_quarter_circle() {
        assert_eq!(HueTolerance::new(30.0).unwrap(), HueTolerance::DEFAULT);
        assert_eq!(HueTolerance::new(90.0).unwrap(), HueTolerance::MAX);
        assert_eq!(HueTolerance::default().degrees(), 30.0);
    }

    #[test]
    fn refuses_no_negative_too_wide_or_absurd_tolerance() {
        for degrees in [0.0, -1.0, 90.5, f32::NAN, f32::INFINITY] {
            assert!(HueTolerance::new(degrees).is_err(), "{degrees}");
        }
    }

    // Bib colours.

    #[test]
    fn names_every_colour_of_the_palette() {
        let names: Vec<_> = BibColour::ALL.iter().map(ToString::to_string).collect();
        assert_eq!(names, ["red", "orange", "yellow", "green", "blue"]);
    }

    #[test]
    fn gives_each_player_their_own_colour() {
        let colours = bibs(&[BibColour::Blue, BibColour::Red, BibColour::Yellow]);
        assert_eq!(colours.players().get(), 3);
        assert_eq!(colours.colour_of(player(0)), Some(BibColour::Blue));
        assert_eq!(colours.colour_of(player(2)), Some(BibColour::Yellow));
        assert_eq!(colours.colour_of(player(3)), None);
        let listed: Vec<_> = colours.iter().map(|(p, c)| (p.number(), c)).collect();
        assert_eq!(
            listed,
            [
                (1, BibColour::Blue),
                (2, BibColour::Red),
                (3, BibColour::Yellow)
            ]
        );
    }

    #[test]
    fn accepts_one_to_four_players() {
        for count in 1..=4 {
            assert_eq!(
                bibs(&BibColour::ALL[..count]).players().get(),
                u8::try_from(count).unwrap()
            );
        }
    }

    #[test]
    fn refuses_no_colour_and_more_than_four_players() {
        assert_eq!(BibColours::new(&[]), Err(BibError::PlayerCount(0)));
        assert_eq!(
            BibColours::new(&BibColour::ALL),
            Err(BibError::PlayerCount(5))
        );
    }

    #[test]
    fn refuses_two_players_in_the_same_colour() {
        assert_eq!(
            BibColours::new(&[BibColour::Red, BibColour::Blue, BibColour::Red]),
            Err(BibError::Repeated(BibColour::Red))
        );
    }

    #[test]
    fn explains_each_refusal() {
        assert_eq!(
            BibError::Repeated(BibColour::Green).to_string(),
            "each player needs a bib colour of their own, green is given twice"
        );
        assert_eq!(
            BibError::PlayerCount(5).to_string(),
            "bib colours are for 1 to 4 players, got 5"
        );
        assert_eq!(
            BibError::Tolerance(95.0).to_string(),
            "a hue tolerance must lie above 0° and at most 90°, got 95°"
        );
        assert_eq!(
            BibError::Hue(f32::INFINITY).to_string(),
            "a hue must be a finite angle, got inf"
        );
        assert_eq!(
            BibError::Saturation(0.0).to_string(),
            "a torso colour's saturation must lie above 0 and at most 1, got 0"
        );
    }

    // Palette and readings.

    #[test]
    fn has_the_common_bib_hues_by_default() {
        let palette = BibPalette::default();
        let hues: Vec<_> = BibColour::ALL
            .iter()
            .map(|&colour| palette.hue(colour).degrees())
            .collect();
        assert_eq!(hues, [355.0, 25.0, 58.0, 135.0, 220.0]);
        assert_eq!(palette.tolerance(), HueTolerance::DEFAULT);
    }

    #[test]
    fn can_be_calibrated() {
        let palette = BibPalette::default()
            .with_hue(BibColour::Green, hue(100.0))
            .with_tolerance(HueTolerance::new(20.0).unwrap());
        assert_eq!(palette.hue(BibColour::Green).degrees(), 100.0);
        assert_eq!(palette.hue(BibColour::Red).degrees(), 355.0);
        assert_eq!(palette.tolerance().degrees(), 20.0);
    }

    #[test]
    fn reads_the_bib_of_the_player_whose_colour_is_nearest() {
        let round = bibs(&[BibColour::Red, BibColour::Blue]);
        let red = BibPalette::default().read(torso(355.0), &round).unwrap();
        assert_eq!(red.player(), player(0));
        assert_eq!(red.confidence(), 1.0);
        let blue = BibPalette::default().read(torso(230.0), &round).unwrap();
        assert_eq!(blue.player(), player(1));
        assert!((blue.confidence() - 2.0 / 3.0).abs() < 1e-5);
    }

    #[test]
    fn reads_red_across_zero_degrees() {
        let round = bibs(&[BibColour::Blue, BibColour::Red]);
        let reading = BibPalette::default().read(torso(5.0), &round).unwrap();
        assert_eq!(reading.player(), player(1));
        assert!((reading.confidence() - 2.0 / 3.0).abs() < 1e-5);
    }

    #[test]
    fn reads_nothing_far_from_every_colour_of_the_round() {
        // Green is in the palette, but not in this round.
        let round = bibs(&[BibColour::Red, BibColour::Blue]);
        assert_eq!(BibPalette::default().read(torso(135.0), &round), None);
    }

    #[test]
    fn reads_nothing_halfway_between_two_colours() {
        let round = bibs(&[BibColour::Red, BibColour::Orange]);
        assert_eq!(BibPalette::default().read(torso(10.0), &round), None);
        let leaning = BibPalette::default().read(torso(15.0), &round).unwrap();
        assert_eq!(leaning.player(), player(1));
        assert!(leaning.confidence() < 0.5);
    }

    #[test]
    fn has_no_rival_with_a_single_player() {
        let round = bibs(&[BibColour::Yellow]);
        let reading = BibPalette::default().read(torso(73.0), &round).unwrap();
        assert_eq!(reading.player(), Player::FIRST);
        assert!((reading.confidence() - 0.5).abs() < 1e-5);
        assert_eq!(BibPalette::default().read(torso(88.0), &round), None);
    }

    #[test]
    fn trusts_a_washed_out_colour_less() {
        let round = bibs(&[BibColour::Green]);
        let pale = TorsoColour::new(hue(135.0), 0.25).unwrap();
        let reading = BibPalette::default().read(pale, &round).unwrap();
        assert!((reading.confidence() - 0.5).abs() < 1e-5);
    }
}
