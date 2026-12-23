//! Player assignment by bib colour: live tracks, colour evidence and the zone fallback.

use core::time::Duration;

use body::{BodyBox, MostProminentPerson, Pose};

use crate::player_zones::body_centre;
use crate::{
    BibColours, BibPalette, BibReading, FrameAspect, LivePoses, MonotonicInstant, Player,
    PlayerAssignment, PlayerCount, PlayerZones,
};

/// How far a person may be from where a live track was last seen and still be its person, in
/// body sizes, when no time has passed.
const MATCH_DISTANCE: f32 = 0.5;
/// How much farther a person may be for each second since the track was last seen, in body
/// sizes: players walk about 2 body sizes a second at most while dancing.
const MATCH_SPEED: f32 = 2.0;
/// How much farther, in body sizes, a person counts for a live track when their bib reading,
/// at full confidence, names another player than the one the track recognised.
const CONTRADICTION: f32 = 1.0;
/// How long a live track waits for its person to be seen again.
const TRACK_MEMORY: Duration = Duration::from_secs(1);
/// After this long, half of the colour evidence comes from the newer readings.
const EVIDENCE_HALF_LIFE_SECS: f32 = 0.3;
/// The colour evidence at which a live track recognises a player…
const RECOGNISE: f32 = 0.5;
/// …when it leads every other player's by this much…
const LEAD: f32 = 0.2;
/// …and below which it forgets them.
const FORGET: f32 = 0.25;
/// The most live tracks kept: everyone a webcam films in a gym, players and bystanders.
const MAX_TRACKS: usize = 12;

/// A person followed from one camera frame to the next, with the colour evidence of their bib
/// readings and the player they are recognised as, if any.
#[derive(Debug, Clone, PartialEq)]
struct LiveTrack {
    /// Where their body centre was last seen, in normalized image coordinates.
    centre: (f32, f32),
    /// How fast their body centre moved lately, in normalized image coordinates per second.
    velocity: (f32, f32),
    /// Their body size when last seen.
    size: f32,
    last_seen: MonotonicInstant,
    /// How many bib readings were made of them.
    readings: u32,
    /// The colour evidence of each player, by player index.
    evidence: [f32; PlayerCount::MAX.get() as usize],
    recognised: Option<Player>,
}

impl LiveTrack {
    fn new(seen: &Seen, now: MonotonicInstant) -> Self {
        Self {
            centre: seen.centre,
            velocity: (0.0, 0.0),
            size: seen.size,
            last_seen: now,
            readings: 0,
            evidence: [0.0; PlayerCount::MAX.get() as usize],
            recognised: None,
        }
    }

    /// The time since the track was last seen, in seconds.
    fn since(&self, now: MonotonicInstant) -> f32 {
        now.checked_duration_since(self.last_seen)
            .unwrap_or_default()
            .as_secs_f32()
    }

    /// How far `seen` counts from where the track would be now, moved on at its own velocity,
    /// in body sizes, or `None` when it is beyond the match distance.
    fn cost(&self, seen: &Seen, now: MonotonicInstant) -> Option<f32> {
        let since = self.since(now);
        let expected = (
            self.centre.0 + self.velocity.0 * since,
            self.centre.1 + self.velocity.1 * since,
        );
        let size = self.size.max(seen.size);
        let distance = (seen.centre.0 - expected.0).hypot(seen.centre.1 - expected.1) / size;
        // NaN, from an absurd keypoint, is never near.
        if distance.is_nan() || distance > MATCH_DISTANCE + MATCH_SPEED * since {
            return None;
        }
        let contradiction = match (self.recognised, seen.reading) {
            (Some(player), Some(reading)) if reading.player() != player => {
                CONTRADICTION * reading.confidence()
            }
            _ => 0.0,
        };
        Some(distance + contradiction)
    }

    /// Moves the track to where `seen` is, and weighs its bib reading into the colour evidence.
    fn see(&mut self, seen: &Seen, now: MonotonicInstant, players: PlayerCount) {
        let since = self.since(now);
        if since > 0.0 {
            // Half the velocity of this step and half of the ones before, no faster than a
            // player walks.
            let step = (
                (seen.centre.0 - self.centre.0) / since,
                (seen.centre.1 - self.centre.1) / since,
            );
            let velocity = (
                f32::midpoint(self.velocity.0, step.0),
                f32::midpoint(self.velocity.1, step.1),
            );
            let fastest = MATCH_SPEED * seen.size;
            let speed = velocity.0.hypot(velocity.1);
            let scale = if speed > fastest {
                fastest / speed
            } else {
                1.0
            };
            self.velocity = (velocity.0 * scale, velocity.1 * scale);
        }
        self.centre = seen.centre;
        self.size = seen.size;
        self.last_seen = now;
        let Some(reading) = seen.reading else {
            return;
        };
        self.readings = self.readings.saturating_add(1);
        #[expect(
            clippy::cast_precision_loss,
            reason = "only the first few readings matter here"
        )]
        let first_readings = 1.0 / self.readings as f32;
        let recent = 1.0 - (-since / EVIDENCE_HALF_LIFE_SECS).exp2();
        let weight = reading.confidence() * first_readings.max(recent);
        for player in players.players() {
            let target = if player == reading.player() { 1.0 } else { 0.0 };
            let evidence = &mut self.evidence[usize::from(player.index())];
            *evidence += weight * (target - *evidence);
        }
        self.recognise(players);
    }

    /// Recognises the player whose colour evidence clearly leads, with hysteresis: a recognised
    /// player is kept until their evidence falls below [`FORGET`] or another one is recognised.
    fn recognise(&mut self, players: PlayerCount) {
        let evidence = |player: Player| self.evidence[usize::from(player.index())];
        let leader = players
            .players()
            .max_by(|a, b| evidence(*a).total_cmp(&evidence(*b)))
            .unwrap_or(Player::FIRST);
        let runner_up = players
            .players()
            .filter(|player| *player != leader)
            .map(evidence)
            .fold(0.0_f32, f32::max);
        let clear = evidence(leader) >= RECOGNISE && evidence(leader) >= runner_up + LEAD;
        let keep = self
            .recognised
            .is_some_and(|player| evidence(player) >= FORGET && (player == leader || !clear));
        if !keep {
            self.recognised = clear.then_some(leader);
        }
    }
}

/// A person found in a frame, with a body box with an area.
#[derive(Debug, Clone, Copy)]
struct Seen {
    person: usize,
    centre: (f32, f32),
    size: f32,
    reading: Option<BibReading>,
}

/// Player assignment by bib colour, frame after frame.
///
/// Each person is followed by a live track. Their torso colour gives a bib reading, which adds
/// to their track's colour evidence; a track whose evidence clearly points to a player
/// recognises their bib, and keeps them through misread frames and a briefly hidden bib. Then:
/// - a player is the person of the live track that recognised their bib, when it is seen in the
///   frame (of two, the one with more colour evidence for them);
/// - a player whose recognised track is not seen in the frame has no pose, until the track is
///   forgotten after the live track memory;
/// - every other player gets a **zone fallback**: they are assigned by zone, as by
///   [`PlayerZones`], among the people whose live track recognises no bib.
///
/// So a player without a bib, or whose bib colour the camera cannot read, still dances in their
/// zone, and a player whose bib was recognised may dance anywhere.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerBibs {
    bibs: BibColours,
    palette: BibPalette,
    rule: MostProminentPerson,
    fallback: PlayerZones,
    tracks: Vec<LiveTrack>,
}

impl PlayerBibs {
    /// Assignment of the players wearing `bibs`, in camera frames of `aspect`, trusting the
    /// keypoints reliable under `rule`, with the default bib palette. Nobody was seen yet.
    #[must_use]
    pub fn new(bibs: BibColours, aspect: FrameAspect, rule: MostProminentPerson) -> Self {
        Self {
            bibs,
            palette: BibPalette::default(),
            rule,
            fallback: PlayerZones::new(bibs.players(), aspect, rule),
            tracks: Vec::new(),
        }
    }

    /// The same assignment with another bib palette.
    #[must_use]
    pub fn with_palette(self, palette: BibPalette) -> Self {
        Self { palette, ..self }
    }

    /// How many players there are.
    #[must_use]
    pub const fn players(&self) -> PlayerCount {
        self.bibs.players()
    }

    /// The bib colours of the players.
    #[must_use]
    pub const fn bibs(&self) -> &BibColours {
        &self.bibs
    }

    /// Assigns the people found in one camera frame to the players, by the bib colours of
    /// their torso colours and by zone for the players whose bib is not recognised.
    pub fn assign(&mut self, live: &LivePoses) -> PlayerAssignment {
        let now = live.captured_at();
        let players = self.players();
        self.tracks
            .retain(|track| track.since(now) <= TRACK_MEMORY.as_secs_f32());
        let seen = self.seen(live);
        let tracked = self.track(&seen, now);

        // The person of the seen track that recognised each player, with its evidence.
        let mut recognised: [Option<(f32, usize)>; PlayerCount::MAX.get() as usize] =
            [None; PlayerCount::MAX.get() as usize];
        let mut unrecognised = Vec::new();
        for (seen, track) in seen.iter().zip(&tracked) {
            let Some(track) = track.map(|index| &self.tracks[index]) else {
                unrecognised.push(seen.person);
                continue;
            };
            let Some(player) = track.recognised else {
                unrecognised.push(seen.person);
                continue;
            };
            let evidence = track.evidence[usize::from(player.index())];
            let best = &mut recognised[usize::from(player.index())];
            if best.is_none_or(|(most, _)| evidence > most) {
                *best = Some((evidence, seen.person));
            }
        }
        let mut assignment = PlayerAssignment::nobody(players);
        for player in players.players() {
            if let Some((_, person)) = recognised[usize::from(player.index())] {
                assignment.set(player, person);
            }
        }

        // The zone fallback, for the players no live track recognises.
        let candidates: Vec<Pose> = unrecognised
            .iter()
            .map(|&person| live.poses()[person].clone())
            .collect();
        let by_zone = self.fallback.assign(&candidates);
        for player in players.players() {
            let held = self
                .tracks
                .iter()
                .any(|track| track.recognised == Some(player));
            if let (false, Some(candidate)) = (held, by_zone.person_of(player)) {
                assignment.set(player, unrecognised[candidate]);
            }
        }
        assignment
    }

    /// The people of `live` with a body box with an area, with their bib readings.
    fn seen(&self, live: &LivePoses) -> Vec<Seen> {
        let threshold = self.rule.threshold();
        live.poses()
            .iter()
            .enumerate()
            .filter_map(|(person, pose)| {
                let body_box = BodyBox::of(pose, threshold)?;
                // NaN, from an absurd keypoint far outside the frame, is never above zero.
                if body_box.area().is_nan() || body_box.area() <= 0.0 {
                    return None;
                }
                Some(Seen {
                    person,
                    centre: body_centre(pose, threshold, body_box),
                    size: body_box.diagonal(),
                    reading: live
                        .torso_colour(person)
                        .and_then(|colour| self.palette.read(colour, &self.bibs)),
                })
            })
            .collect()
    }

    /// Matches the people seen to the live tracks, nearest first, starts a track for each
    /// person matched to none while there is room, and weighs in their bib readings. Gives the
    /// track of each person seen, if any.
    fn track(&mut self, seen: &[Seen], now: MonotonicInstant) -> Vec<Option<usize>> {
        let mut pairs: Vec<(f32, usize, usize)> = seen
            .iter()
            .enumerate()
            .flat_map(|(index, person)| {
                self.tracks
                    .iter()
                    .enumerate()
                    .filter_map(move |(track, live)| {
                        live.cost(person, now).map(|cost| (cost, index, track))
                    })
            })
            .collect();
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut tracked = vec![None; seen.len()];
        let mut taken = vec![false; self.tracks.len()];
        for (_, index, track) in pairs {
            if tracked[index].is_none() && !taken[track] {
                tracked[index] = Some(track);
                taken[track] = true;
            }
        }
        let players = self.players();
        for (index, person) in seen.iter().enumerate() {
            match tracked[index] {
                Some(track) => self.tracks[track].see(person, now, players),
                None if self.tracks.len() < MAX_TRACKS => {
                    let mut track = LiveTrack::new(person, now);
                    track.see(person, now, players);
                    tracked[index] = Some(self.tracks.len());
                    self.tracks.push(track);
                }
                None => {}
            }
        }
        tracked
    }
}

#[cfg(test)]
mod tests;
