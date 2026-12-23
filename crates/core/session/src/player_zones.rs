//! Player slots by zone, and player assignment by zone.
//!
//! The camera faces the players, so its image is their mirror image: a player's left is the
//! right of the camera image. Zones are laid out in the **players' view**, the camera image
//! mirrored left to right, as the projector shows the skeletons: player 1 dances on the left as
//! the players see it, which is the right of the camera image.

use core::fmt;

use body::{BodyBox, Confidence, Landmark, MostProminentPerson, Pose};

use crate::{Player, PlayerCount};

/// The width of the camera frames over their height. Keypoint x runs from 0 to it, because
/// normalized image coordinates divide both axes by the frame height.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct FrameAspect(f32);

impl FrameAspect {
    /// The aspect of `width` × `height` pixel frames.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::FrameAspect`] when a side is zero.
    pub fn of(width: u32, height: u32) -> Result<Self, ZoneError> {
        // Camera sides are a few thousand pixels at most: the ratio is exact enough in f64.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a ratio of camera sides fits an f32"
        )]
        let ratio = (f64::from(width) / f64::from(height)) as f32;
        Self::new(ratio)
    }

    /// A frame `ratio` times as wide as it is high.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::FrameAspect`] unless `ratio` is finite and positive.
    pub fn new(ratio: f32) -> Result<Self, ZoneError> {
        if ratio.is_finite() && ratio > 0.0 {
            Ok(Self(ratio))
        } else {
            Err(ZoneError::FrameAspect(ratio))
        }
    }

    /// The width over the height.
    #[must_use]
    pub const fn ratio(self) -> f32 {
        self.0
    }

    /// Where `x`, in normalized image coordinates, lies in the players' view, as a share of the
    /// frame width from the players' left: 0 at their left edge (the right edge of the camera
    /// image), 1 at their right edge. Outside [0, 1] beyond the frame.
    fn players_view(self, x: f32) -> f32 {
        1.0 - x / self.0
    }
}

/// How far past the boundary between two zones, as a share of the frame width, a player's body
/// centre may go before they change zone. It keeps a player who dances on a boundary from
/// flickering between two player slots.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct ZoneMargin(f32);

impl ZoneMargin {
    /// No margin: a player changes zone as soon as their body centre crosses a boundary.
    pub const NONE: Self = Self(0.0);
    /// The default margin: 4 % of the frame width, about 15 cm on each side of a boundary for
    /// players filmed 4 m wide.
    pub const DEFAULT: Self = Self(0.04);
    /// The widest margin: 10 % of the frame width, so that the margins of the two boundaries
    /// of the narrowest zone (a quarter of the frame) never meet.
    pub const MAX: Self = Self(0.1);

    /// A margin of `share` of the frame width.
    ///
    /// # Errors
    ///
    /// Returns [`ZoneError::Margin`] unless `share` lies in [0, [`ZoneMargin::MAX`]].
    pub fn new(share: f32) -> Result<Self, ZoneError> {
        if (0.0..=Self::MAX.0).contains(&share) {
            Ok(Self(share))
        } else {
            Err(ZoneError::Margin(share))
        }
    }

    /// The margin, as a share of the frame width.
    #[must_use]
    pub const fn share(self) -> f32 {
        self.0
    }
}

impl Default for ZoneMargin {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// A zone or its layout was not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoneError {
    /// The frame aspect was not a finite, positive ratio.
    FrameAspect(f32),
    /// The zone margin was not between 0 and [`ZoneMargin::MAX`].
    Margin(f32),
}

impl fmt::Display for ZoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrameAspect(ratio) => write!(
                f,
                "camera frames must be wider than nothing and finite, got an aspect of {ratio}"
            ),
            Self::Margin(share) => write!(
                f,
                "a zone margin must lie between 0 and {} of the frame width, got {share}",
                ZoneMargin::MAX.0
            ),
        }
    }
}

impl std::error::Error for ZoneError {}

/// The player slot of a player identified by where they stand: one of the equal vertical
/// strips of the players' view, one per player, numbered from the players' left.
///
/// With two players the zones are left and right; with three, left, centre and right; with
/// four, four columns. With one player the zone is the whole frame. The outer zones reach
/// beyond the edges of the frame, so that everyone in view is in a zone. Each player has their
/// own zone, so the player slots of a round are always distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Zone {
    player: Player,
    players: PlayerCount,
}

impl Zone {
    /// The zone of `player` among `players`, or `None` when they are not one of them.
    #[must_use]
    pub const fn of(player: Player, players: PlayerCount) -> Option<Self> {
        if players.includes(player) {
            Some(Self { player, players })
        } else {
            None
        }
    }

    /// The zones of `players`, from the players' left.
    pub fn all(players: PlayerCount) -> impl ExactSizeIterator<Item = Self> {
        players
            .players()
            .map(move |player| Self { player, players })
    }

    /// The player who dances in this zone.
    #[must_use]
    pub const fn player(self) -> Player {
        self.player
    }

    /// Where the zone begins, as a share of the frame width from the players' left.
    #[must_use]
    pub fn left(self) -> f32 {
        f32::from(self.player.index()) / f32::from(self.players.get())
    }

    /// Where the zone ends, as a share of the frame width from the players' left.
    #[must_use]
    pub fn right(self) -> f32 {
        f32::from(self.player.number()) / f32::from(self.players.get())
    }

    /// Whether `share`, a share of the frame width from the players' left, lies in the zone. A
    /// zone includes its left edge and excludes its right edge; the outer zones go on beyond
    /// the frame.
    #[must_use]
    pub fn contains(self, share: f32) -> bool {
        let first = self.player.index() == 0;
        let last = self.player.number() == self.players.get();
        (first || share >= self.left()) && (last || share < self.right())
    }
}

/// Which person in the live poses is which player: at most one person per player, and one
/// player per person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerAssignment {
    players: PlayerCount,
    persons: [Option<usize>; PlayerCount::MAX.get() as usize],
}

impl PlayerAssignment {
    /// Nobody is assigned to any of `players`.
    #[must_use]
    pub const fn nobody(players: PlayerCount) -> Self {
        Self {
            players,
            persons: [None; PlayerCount::MAX.get() as usize],
        }
    }

    /// The index of the person who is `player`, or `None` when nobody is.
    #[must_use]
    pub fn person_of(&self, player: Player) -> Option<usize> {
        if self.players.includes(player) {
            self.persons[usize::from(player.index())]
        } else {
            None
        }
    }

    /// The player that the person at `person` is, or `None` when they are no player.
    #[must_use]
    pub fn player_of(&self, person: usize) -> Option<Player> {
        self.assigned()
            .find_map(|(player, assigned)| (assigned == person).then_some(player))
    }

    /// Assigns the person at `person` to `player`. Ignored when they are not one of the
    /// players; the caller keeps persons and players one to one.
    pub(crate) fn set(&mut self, player: Player, person: usize) {
        if self.players.includes(player) {
            self.persons[usize::from(player.index())] = Some(person);
        }
    }

    /// The players who were assigned a person, with that person's index, from player 1 on.
    pub fn assigned(&self) -> impl Iterator<Item = (Player, usize)> + '_ {
        self.players
            .players()
            .filter_map(|player| self.person_of(player).map(|person| (player, person)))
    }
}

/// The zones of the players of a round and player assignment by zone, frame after frame.
///
/// Each frame, every person whose reliable keypoints span a body box with an area has a body
/// centre, and so a zone:
/// - a person is in the zone their body centre lies in;
/// - near a boundary, within the zone margin, a person stays in the zone, of the two, whose
///   player was last seen nearest to them, as long as that player was last seen within the
///   zone margin of them: a player dancing on a boundary keeps their zone until they cross it
///   by more than the margin (hysteresis), and someone else near a boundary is not pulled in
///   by a player last seen far away;
/// - a player not seen in a frame, last seen within the zone margin of where another player is
///   now, has walked into that player's zone: where they were last seen is forgotten;
/// - among the people in a zone, the most prominent person is the player; the others are no
///   player, and so is anyone without a body box with an area;
/// - a zone with nobody in it has no player this frame: their moves are judged without poses.
///
/// With one player the whole frame is the zone, so the player is the most prominent person in
/// view, as [`MostProminentPerson`] picks them.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerZones {
    players: PlayerCount,
    aspect: FrameAspect,
    margin: ZoneMargin,
    rule: MostProminentPerson,
    /// Where each player was last seen, as a share of the frame width from the players' left.
    last_seen: [Option<f32>; PlayerCount::MAX.get() as usize],
}

impl PlayerZones {
    /// The zones of `players` in camera frames of `aspect`, with the default zone margin,
    /// trusting the keypoints reliable under `rule`. Nobody was seen yet.
    #[must_use]
    pub fn new(players: PlayerCount, aspect: FrameAspect, rule: MostProminentPerson) -> Self {
        Self {
            players,
            aspect,
            margin: ZoneMargin::default(),
            rule,
            last_seen: [None; PlayerCount::MAX.get() as usize],
        }
    }

    /// The same zones with another zone margin.
    #[must_use]
    pub fn with_margin(self, margin: ZoneMargin) -> Self {
        Self { margin, ..self }
    }

    /// How many players, and so zones, there are.
    #[must_use]
    pub const fn players(&self) -> PlayerCount {
        self.players
    }

    /// Assigns the people found in one camera frame to the players, and remembers where each
    /// assigned player stands for the next frame.
    pub fn assign(&mut self, people: &[Pose]) -> PlayerAssignment {
        // The most prominent person of each zone so far: (prominence, person, share).
        let mut best: [Option<(f32, usize, f32)>; PlayerCount::MAX.get() as usize] =
            [None; PlayerCount::MAX.get() as usize];
        for (person, pose) in people.iter().enumerate() {
            let Some(body_box) = BodyBox::of(pose, self.rule.threshold()) else {
                continue;
            };
            let prominence = body_box.area();
            // NaN, from an absurd keypoint far outside the frame, is never above zero.
            if prominence.is_nan() || prominence <= 0.0 {
                continue;
            }
            let (centre, _) = body_centre(pose, self.rule.threshold(), body_box);
            let share = self.aspect.players_view(centre);
            let Some(zone) = self.zone_of(share) else {
                continue;
            };
            let slot = &mut best[usize::from(zone.player().index())];
            if slot.is_none_or(|(best_prominence, _, _)| prominence > best_prominence) {
                *slot = Some((prominence, person, share));
            }
        }
        let mut assignment = PlayerAssignment::nobody(self.players);
        for (index, best) in best.iter().enumerate() {
            if let Some((_, person, share)) = *best {
                assignment.persons[index] = Some(person);
                self.last_seen[index] = Some(share);
            }
        }
        // A player not seen in this frame, last seen where another player is now, has moved
        // into that player's zone: where they were last seen no longer tells anything.
        let margin = self.margin.share();
        let taken = |seen: f32| {
            best.iter()
                .flatten()
                .any(|&(_, _, share)| (share - seen).abs() < margin)
        };
        for (seen, assigned) in self.last_seen.iter_mut().zip(&best) {
            if assigned.is_none() && seen.is_some_and(taken) {
                *seen = None;
            }
        }
        assignment
    }

    /// The zone of a person standing at `share` of the frame width from the players' left,
    /// or `None` when `share` is not a number.
    fn zone_of(&self, share: f32) -> Option<Zone> {
        if !share.is_finite() {
            return None;
        }
        let plain = Zone::all(self.players).find(|zone| zone.contains(share))?;
        let margin = self.margin.share();
        // The two zones of the boundary within the margin of `share`, if any.
        let near = Zone::all(self.players)
            .zip(Zone::all(self.players).skip(1))
            .find(|(left, _)| (share - left.right()).abs() < margin);
        let Some((left, right)) = near else {
            return Some(plain);
        };
        let distance = |zone: Zone| {
            self.last_seen[usize::from(zone.player().index())]
                .map(|seen| (seen - share).abs())
                .filter(|distance| *distance < margin)
        };
        Some(match (distance(left), distance(right)) {
            (Some(to_left), Some(to_right)) if to_left < to_right => left,
            (Some(to_left), Some(to_right)) if to_right < to_left => right,
            (Some(_), None) => left,
            (None, Some(_)) => right,
            _ => plain,
        })
    }
}

/// A person's **body centre**, x and y: the mean of their reliable shoulders and hips, which
/// move less than the arms and legs while dancing, or the centre of their body box when none
/// of them is reliable.
pub(crate) fn body_centre(pose: &Pose, threshold: Confidence, body_box: BodyBox) -> (f32, f32) {
    const TORSO: [Landmark; 4] = [
        Landmark::LeftShoulder,
        Landmark::RightShoulder,
        Landmark::LeftHip,
        Landmark::RightHip,
    ];
    let (sum, count) = TORSO
        .iter()
        .filter_map(|&landmark| pose.reliable_position(landmark, threshold))
        .fold(((0.0_f32, 0.0_f32), 0_u8), |(sum, count), position| {
            ((sum.0 + position.x(), sum.1 + position.y()), count + 1)
        });
    if count == 0 {
        let centre = body_box.centre();
        (centre.x(), centre.y())
    } else {
        (sum.0 / f32::from(count), sum.1 / f32::from(count))
    }
}

#[cfg(test)]
mod tests;
