//! The parts of a round: what each player dances, when the players follow different dancers.

use core::time::Duration;

use choreography::{Choreography, DanceSegments, Move, Timestamp, VideoInfo};

use crate::{Player, PlayerCount, RoundError};

/// What a player dances in a round: the choreography of their player's dancer, with that
/// dancer's own dance segments, the dance trim applied to them.
///
/// Invariant, checked on construction: the dance segments belong to the choreography's video.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    choreography: Choreography,
    segments: DanceSegments,
}

impl Part {
    /// The part of dancing the dance `segments` of `choreography`.
    ///
    /// # Errors
    ///
    /// Returns [`RoundError::SegmentsOfAnotherVideo`] when `segments` belong to a video of
    /// another duration than the choreography's.
    pub fn new(choreography: Choreography, segments: DanceSegments) -> Result<Self, RoundError> {
        let video = choreography.video().duration();
        if segments.video_duration() != video {
            return Err(RoundError::SegmentsOfAnotherVideo {
                segments: segments.video_duration(),
                choreography: video,
            });
        }
        Ok(Self {
            choreography,
            segments,
        })
    }

    /// The choreography of the player's dancer.
    #[must_use]
    pub const fn choreography(&self) -> &Choreography {
        &self.choreography
    }

    /// The dance segments of the part, the dance trim applied. May be empty: that dancer never
    /// dances.
    #[must_use]
    pub const fn segments(&self) -> &DanceSegments {
        &self.segments
    }

    /// Whether `dance_move` is in the part: its middle lies inside one of the part's dance
    /// segments. A move of the round that is not is a resting move for the player.
    #[must_use]
    pub fn includes(&self, dance_move: Move) -> bool {
        let middle = dance_move.start().offset() + dance_move.duration() / 2;
        self.segments.contains(Timestamp::from_offset(middle))
    }

    const fn video(&self) -> VideoInfo {
        self.choreography.video()
    }
}

// A dancer line-up gives a dancer to as many players as a round can have.
const _: () = assert!(PlayerCount::MAX.get() as usize == choreography::DancerLineup::MAX_PLAYERS);

/// The parts of the players of a round, one per player, from player 1, all of one video, and
/// the round segments: the dance segments of all the parts taken together.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerParts {
    parts: Vec<Part>,
    segments: DanceSegments,
}

impl PlayerParts {
    /// Every one of `players` dancing `part`: they all follow the same dancer.
    #[must_use]
    pub fn same(players: PlayerCount, part: Part) -> Self {
        let segments = part.segments.clone();
        Self {
            parts: vec![part; usize::from(players.get())],
            segments,
        }
    }

    /// Each of `players` dancing their own part, `part_of` them.
    ///
    /// # Errors
    ///
    /// Returns [`RoundError::PartsOfAnotherVideo`] when two parts belong to videos of different
    /// durations.
    pub fn new(
        players: PlayerCount,
        part_of: impl FnMut(Player) -> Part,
    ) -> Result<Self, RoundError> {
        let parts: Vec<Part> = players.players().map(part_of).collect();
        let first = &parts[0];
        let mut segments = first.segments.clone();
        for part in &parts[1..] {
            // A part's segments belong to its choreography's video: checked on construction.
            segments =
                segments
                    .union(&part.segments)
                    .ok_or_else(|| RoundError::PartsOfAnotherVideo {
                        first: first.video().duration(),
                        other: part.video().duration(),
                    })?;
        }
        Ok(Self { parts, segments })
    }

    /// How many players have a part.
    #[must_use]
    pub fn players(&self) -> PlayerCount {
        // One part per player, 1 to 4 of them: made from a player count.
        u8::try_from(self.parts.len())
            .ok()
            .and_then(|count| PlayerCount::new(count).ok())
            .unwrap_or(PlayerCount::ONE)
    }

    /// The part of `player`, or `None` when they do not dance the round.
    #[must_use]
    pub fn part_of(&self, player: Player) -> Option<&Part> {
        self.parts.get(usize::from(player.index()))
    }

    /// The round segments: the dance segments of every part taken together, where any player's
    /// dancer dances.
    #[must_use]
    pub const fn segments(&self) -> &DanceSegments {
        &self.segments
    }

    /// The video of the parts.
    pub(crate) fn video(&self) -> VideoInfo {
        self.parts[0].video()
    }

    /// The length of the video of the parts.
    #[must_use]
    pub fn video_duration(&self) -> Duration {
        self.video().duration()
    }
}

#[cfg(test)]
mod tests {
    use body::{Keypoint, Pose};
    use choreography::{DanceSegment, FrameRate, MoveLength, PoseSample};

    use super::*;

    fn at(millis: u64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    fn video(seconds: u64) -> VideoInfo {
        VideoInfo::new(Duration::from_secs(seconds), FrameRate::new(25.0).unwrap())
    }

    fn choreography(seconds: u64) -> Choreography {
        let pose = Pose::from_fn(|_| Keypoint::from_raw(0.5, 0.5, 0.9).unwrap());
        let samples = (0..seconds * 10)
            .map(|index| PoseSample::found(at(index * 100), pose.clone()))
            .collect();
        Choreography::new(video(seconds), FrameRate::new(10.0).unwrap(), samples).unwrap()
    }

    fn segments(seconds: u64, ranges: &[(u64, u64)]) -> DanceSegments {
        DanceSegments::new(
            video(seconds),
            ranges
                .iter()
                .map(|&(start, end)| DanceSegment::new(at(start), at(end)).unwrap())
                .collect(),
        )
        .unwrap()
    }

    fn part(ranges: &[(u64, u64)]) -> Part {
        Part::new(choreography(10), segments(10, ranges)).unwrap()
    }

    fn spans(segments: &DanceSegments) -> Vec<(u128, u128)> {
        segments
            .as_slice()
            .iter()
            .map(|segment| {
                (
                    segment.start().offset().as_millis(),
                    segment.end().offset().as_millis(),
                )
            })
            .collect()
    }

    fn players(count: u8) -> PlayerCount {
        PlayerCount::new(count).unwrap()
    }

    #[test]
    fn every_player_dances_the_same_part_by_default() {
        let parts = PlayerParts::same(players(3), part(&[(1000, 5000)]));
        assert_eq!(parts.players(), players(3));
        for player in players(3).players() {
            assert_eq!(parts.part_of(player), Some(&part(&[(1000, 5000)])));
        }
        assert_eq!(spans(parts.segments()), [(1000, 5000)]);
        assert_eq!(parts.video_duration(), Duration::from_secs(10));
        assert_eq!(parts.part_of(players(4).player(3).unwrap()), None);
    }

    #[test]
    fn takes_the_segments_of_every_part_together_for_the_round() {
        let parts = PlayerParts::new(players(2), |player| {
            if player.index() == 0 {
                part(&[(1000, 4000)])
            } else {
                part(&[(3000, 6000), (8000, 9000)])
            }
        })
        .unwrap();
        assert_eq!(spans(parts.segments()), [(1000, 6000), (8000, 9000)]);
        assert_eq!(
            parts
                .part_of(players(2).player(1).unwrap())
                .unwrap()
                .segments(),
            &segments(10, &[(3000, 6000), (8000, 9000)])
        );
    }

    #[test]
    fn a_part_whose_dancer_never_dances_adds_nothing() {
        let parts = PlayerParts::new(players(2), |player| {
            if player.index() == 0 {
                part(&[(1000, 4000)])
            } else {
                part(&[])
            }
        })
        .unwrap();
        assert_eq!(spans(parts.segments()), [(1000, 4000)]);
        let empty = PlayerParts::new(players(1), |_| part(&[])).unwrap();
        assert!(empty.segments().is_empty());
    }

    #[test]
    fn refuses_parts_of_videos_of_different_lengths() {
        let other = Part::new(choreography(20), segments(20, &[(1000, 2000)])).unwrap();
        let error = PlayerParts::new(players(2), |player| {
            if player.index() == 0 {
                part(&[(1000, 4000)])
            } else {
                other.clone()
            }
        })
        .unwrap_err();
        assert_eq!(
            error,
            RoundError::PartsOfAnotherVideo {
                first: Duration::from_secs(10),
                other: Duration::from_secs(20),
            }
        );
        let silent = Part::new(choreography(20), segments(20, &[])).unwrap();
        assert!(
            PlayerParts::new(players(2), |player| if player.index() == 0 {
                part(&[])
            } else {
                silent.clone()
            })
            .is_err(),
            "even without segments"
        );
    }

    #[test]
    fn refuses_segments_of_another_video_than_the_choreography() {
        assert_eq!(
            Part::new(choreography(10), segments(20, &[(1000, 2000)])),
            Err(RoundError::SegmentsOfAnotherVideo {
                segments: Duration::from_secs(20),
                choreography: Duration::from_secs(10),
            })
        );
    }

    #[test]
    fn a_move_is_in_a_part_when_its_middle_is_danced_in_it() {
        let round = segments(10, &[(1000, 5000)]);
        let moves = round.moves(MoveLength::default());
        let part = part(&[(2000, 3600)]);
        let included: Vec<bool> = moves
            .iter()
            .map(|&dance_move| part.includes(dance_move))
            .collect();
        // Moves 1–2, 2–3, 3–4 and 4–5 s: the middles at 1.5, 2.5, 3.5 and 4.5 s.
        assert_eq!(included, [false, true, true, false]);
        assert_eq!(part.choreography(), &choreography(10));
    }

    #[test]
    fn a_part_without_segments_includes_no_move() {
        let round = segments(10, &[(1000, 3000)]);
        let part = part(&[]);
        assert!(
            round
                .moves(MoveLength::default())
                .into_iter()
                .all(|dance_move| !part.includes(dance_move))
        );
    }
}
