//! The parts of a round: what each player dances, when the players follow different dancers.

use core::time::Duration;

use choreography::{
    Choreography, DanceSegments, DanceTrim, DanceTrimError, Move, Timestamp, VideoInfo,
};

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

    /// The dance segments of the part, the dance trim applied once it is a player's part in a
    /// round. May be empty: that dancer does not dance, and their player rests for the whole
    /// round.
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
        Self::of(players.players().map(part_of).collect())
    }

    /// Each of `players` dancing their own part, `part_of` them with their dancer's detected
    /// dance segments, once the dance `trim` is applied to every part:
    /// - when every player follows the same dancer (every part is the same), the teacher's
    ///   trim overrides detection, as it always did for the reference dancer: the part's first
    ///   dance segment inside the trim begins at the trim's start and its last ends at the
    ///   trim's end, or, with none inside, the part dances the whole trim
    ///   ([`DanceSegments::trimmed`]);
    /// - when the players follow different dancers, a part keeps its dancer's dance segments
    ///   inside the trim as detected ([`DanceSegments::inside`]): it starts when its dancer
    ///   enters, ends when they leave, and the player rests before and after, as when their
    ///   dancer is off stage. A player whose dancer has no segment there rests for the whole
    ///   round (see [`PlayerParts::rests_throughout`]);
    /// - when no part has any dance segment inside the trim, the trim alone says where dancing
    ///   is: every part dances the whole trim ([`DanceSegments::trimmed`]), as the single
    ///   reference dancer always did, so that a teacher's trim never leaves a round with
    ///   nothing to dance nor favours one player over another.
    ///
    /// Without a trim, a part keeps its detected dance segments, possibly none.
    ///
    /// # Errors
    ///
    /// Returns [`RoundError::Trim`] when `trim` does not fit the video, and
    /// [`RoundError::PartsOfAnotherVideo`] when two parts belong to videos of different
    /// durations.
    pub fn trimmed(
        players: PlayerCount,
        trim: DanceTrim,
        part_of: impl FnMut(Player) -> Part,
    ) -> Result<Self, RoundError> {
        type TrimPart = fn(&DanceSegments, DanceTrim) -> Result<DanceSegments, DanceTrimError>;
        let detected: Vec<Part> = players.players().map(part_of).collect();
        let with_segments = |trim_part: TrimPart| {
            detected
                .iter()
                .map(|part| {
                    Ok(Part {
                        choreography: part.choreography.clone(),
                        segments: trim_part(&part.segments, trim).map_err(RoundError::Trim)?,
                    })
                })
                .collect::<Result<Vec<Part>, RoundError>>()
        };
        let one_dancer = detected.windows(2).all(|pair| pair[0] == pair[1]);
        if !one_dancer {
            let inside = with_segments(DanceSegments::inside)?;
            if inside.iter().any(|part| !part.segments.is_empty()) {
                return Self::of(inside);
            }
        }
        Self::of(with_segments(DanceSegments::trimmed)?)
    }

    /// `parts`, one per player from player 1, 1 to 4 of them, and their round segments.
    fn of(parts: Vec<Part>) -> Result<Self, RoundError> {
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

    /// Whether `player` rests for the whole round, a resting player: their part has no dance
    /// segment, their dancer does not dance in it, so every move of the round is a resting move
    /// for them. False for a player who does not dance the round.
    #[must_use]
    pub fn rests_throughout(&self, player: Player) -> bool {
        self.part_of(player)
            .is_some_and(|part| part.segments.is_empty())
    }

    /// The resting players, from player 1: those who rest for the whole round.
    pub fn resting_players(&self) -> impl Iterator<Item = Player> + '_ {
        self.players()
            .players()
            .filter(|&player| self.rests_throughout(player))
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

    fn trim(start: Option<u64>, end: Option<u64>) -> DanceTrim {
        DanceTrim::new(start.map(at), end.map(at)).unwrap()
    }

    /// The parts of two players with the detected dance segments `first` and `second`, once
    /// `trim` is applied.
    fn trimmed(
        first: &[(u64, u64)],
        second: &[(u64, u64)],
        trim: DanceTrim,
    ) -> Result<PlayerParts, RoundError> {
        PlayerParts::trimmed(players(2), trim, |player| {
            part(if player.index() == 0 { first } else { second })
        })
    }

    fn segments_of(parts: &PlayerParts, index: u8) -> Vec<(u128, u128)> {
        spans(
            parts
                .part_of(players(2).player(index).unwrap())
                .unwrap()
                .segments(),
        )
    }

    fn resting(parts: &PlayerParts) -> Vec<u8> {
        parts.resting_players().map(Player::index).collect()
    }

    #[test]
    fn rests_a_player_whose_dancer_has_no_segment_inside_the_trim() {
        let parts = trimmed(
            &[(1000, 4000)],
            &[(6000, 9000)],
            trim(Some(500), Some(5000)),
        )
        .unwrap();
        assert_eq!(segments_of(&parts, 0), [(1000, 4000)]);
        assert_eq!(segments_of(&parts, 1), []);
        assert_eq!(resting(&parts), [1]);
        assert!(parts.rests_throughout(players(2).player(1).unwrap()));
        assert!(!parts.rests_throughout(players(2).player(0).unwrap()));
        assert_eq!(spans(parts.segments()), [(1000, 4000)]);
    }

    #[test]
    fn rests_the_player_of_the_reference_dancer_like_any_other() {
        // Player 1 follows the reference dancer, who dances only before the trim.
        let parts = trimmed(&[(0, 2000)], &[(3000, 9000)], trim(Some(4000), None)).unwrap();
        assert_eq!(resting(&parts), [0]);
        assert_eq!(segments_of(&parts, 1), [(4000, 9000)]);
    }

    #[test]
    fn every_part_dances_the_whole_trim_when_no_dancer_dances_inside_it() {
        let parts = trimmed(&[(0, 1000)], &[(9000, 10000)], trim(Some(2000), Some(8000))).unwrap();
        assert_eq!(segments_of(&parts, 0), [(2000, 8000)]);
        assert_eq!(segments_of(&parts, 1), [(2000, 8000)]);
        assert_eq!(resting(&parts), []);
        let open = trimmed(&[(0, 1000)], &[], trim(Some(2000), None)).unwrap();
        assert_eq!(segments_of(&open, 0), [(2000, 10000)]);
        assert_eq!(segments_of(&open, 1), [(2000, 10000)]);
    }

    #[test]
    fn every_dancer_without_any_segment_dances_the_whole_trim() {
        let parts = trimmed(&[], &[], trim(None, Some(3000))).unwrap();
        assert_eq!(segments_of(&parts, 0), [(0, 3000)]);
        assert_eq!(segments_of(&parts, 1), [(0, 3000)]);
        assert_eq!(resting(&parts), []);
    }

    #[test]
    fn without_a_trim_a_dancer_who_never_dances_rests_and_nobody_dances_when_none_does() {
        let parts = trimmed(&[(1000, 4000)], &[], DanceTrim::NONE).unwrap();
        assert_eq!(segments_of(&parts, 0), [(1000, 4000)]);
        assert_eq!(resting(&parts), [1]);
        let silent = trimmed(&[], &[], DanceTrim::NONE).unwrap();
        assert_eq!(resting(&silent), [0, 1]);
        assert!(silent.segments().is_empty());
    }

    #[test]
    fn a_segment_touching_the_trim_from_outside_rests_its_player() {
        // Player 2's dancer stops exactly where the trim starts.
        let parts = trimmed(&[(3000, 6000)], &[(0, 2000)], trim(Some(2000), Some(7000))).unwrap();
        assert_eq!(resting(&parts), [1]);
        // And starts exactly where it ends.
        let after = trimmed(
            &[(3000, 6000)],
            &[(7000, 9000)],
            trim(Some(2000), Some(7000)),
        )
        .unwrap();
        assert_eq!(resting(&after), [1]);
    }

    #[test]
    fn a_segment_partly_inside_the_trim_is_cut_at_the_trim_and_not_stretched() {
        let parts = trimmed(&[(3000, 6000)], &[(0, 2500)], trim(Some(2000), Some(7000))).unwrap();
        assert_eq!(resting(&parts), []);
        // Player 2's dancer dances from before the trim to 2.5 s: their part is cut at the
        // trim's start and still ends when their dancer stops.
        assert_eq!(segments_of(&parts, 1), [(2000, 2500)]);
        assert_eq!(segments_of(&parts, 0), [(3000, 6000)]);
        assert_eq!(spans(parts.segments()), [(2000, 2500), (3000, 6000)]);
    }

    /// A one-minute video: the trims and dancers of a late entry.
    const MINUTE: u64 = 60;

    /// The parts of as many players as `dancers`, each with their dancer's detected dance
    /// segments over a one-minute video, once `trim` is applied.
    fn trimmed_minute(dancers: &[&[(u64, u64)]], trim: DanceTrim) -> PlayerParts {
        let count = players(u8::try_from(dancers.len()).unwrap());
        PlayerParts::trimmed(count, trim, |player| {
            Part::new(
                choreography(MINUTE),
                segments(MINUTE, dancers[usize::from(player.index())]),
            )
            .unwrap()
        })
        .unwrap()
    }

    fn part_spans(parts: &PlayerParts, index: u8) -> Vec<(u128, u128)> {
        spans(
            parts
                .part_of(parts.players().player(index).unwrap())
                .unwrap()
                .segments(),
        )
    }

    /// The start, in seconds, of the moves of the round that are in the part of player `index`.
    fn moves_danced_by(parts: &PlayerParts, index: u8) -> Vec<u64> {
        let part = parts
            .part_of(parts.players().player(index).unwrap())
            .unwrap();
        parts
            .segments()
            .moves(MoveLength::default())
            .into_iter()
            .filter(|&dance_move| part.includes(dance_move))
            .map(|dance_move| dance_move.start().offset().as_secs())
            .collect()
    }

    /// The trim of the late entries: from 5 to 55 s.
    fn late_trim() -> DanceTrim {
        trim(Some(5000), Some(55_000))
    }

    #[test]
    fn a_player_rests_until_their_dancer_enters_the_trim() {
        // Player 1's dancer dances all along; player 2's enters 20 s after the trim's start.
        let parts = trimmed_minute(&[&[(0, 60_000)], &[(25_000, 60_000)]], late_trim());
        assert_eq!(part_spans(&parts, 0), [(5000, 55_000)]);
        assert_eq!(part_spans(&parts, 1), [(25_000, 55_000)]);
        assert_eq!(spans(parts.segments()), [(5000, 55_000)]);
        assert_eq!(moves_danced_by(&parts, 0), (5..55).collect::<Vec<_>>());
        // The 20 moves from 5 to 25 s are resting moves for player 2.
        assert_eq!(moves_danced_by(&parts, 1), (25..55).collect::<Vec<_>>());
        assert_eq!(
            resting(&parts),
            [],
            "they rest for a while, not the whole round"
        );
    }

    #[test]
    fn a_player_rests_after_their_dancer_leaves_before_the_trim_ends() {
        let parts = trimmed_minute(&[&[(0, 60_000)], &[(0, 40_000)]], late_trim());
        assert_eq!(part_spans(&parts, 1), [(5000, 40_000)]);
        assert_eq!(moves_danced_by(&parts, 1), (5..40).collect::<Vec<_>>());
        assert_eq!(moves_danced_by(&parts, 0), (5..55).collect::<Vec<_>>());
    }

    #[test]
    fn the_round_starts_when_the_first_dancer_enters_when_every_dancer_enters_late() {
        // Neither dancer dances at the trim's start: the round does not stretch to it either.
        let parts = trimmed_minute(&[&[(15_000, 50_000)], &[(25_000, 45_000)]], late_trim());
        assert_eq!(part_spans(&parts, 0), [(15_000, 50_000)]);
        assert_eq!(part_spans(&parts, 1), [(25_000, 45_000)]);
        assert_eq!(spans(parts.segments()), [(15_000, 50_000)]);
    }

    #[test]
    fn a_dancer_followed_by_every_player_dances_the_whole_trim_as_before() {
        // Everyone follows one dancer who enters late and leaves early: the trim wins.
        let late: &[(u64, u64)] = &[(25_000, 40_000), (42_000, 50_000)];
        let parts = trimmed_minute(&[late, late, late], late_trim());
        for index in 0..3 {
            assert_eq!(
                part_spans(&parts, index),
                [(5000, 40_000), (42_000, 55_000)]
            );
        }
        assert_eq!(spans(parts.segments()), [(5000, 40_000), (42_000, 55_000)]);
        assert_eq!(resting(&parts), []);
        let alone = trimmed_minute(&[late], late_trim());
        assert_eq!(part_spans(&alone, 0), [(5000, 40_000), (42_000, 55_000)]);
    }

    #[test]
    fn two_players_on_the_same_late_dancer_both_rest_until_their_dancer_enters() {
        let late: &[(u64, u64)] = &[(25_000, 60_000)];
        let parts = trimmed_minute(&[late, &[(0, 60_000)], late], late_trim());
        assert_eq!(part_spans(&parts, 0), [(25_000, 55_000)]);
        assert_eq!(part_spans(&parts, 2), [(25_000, 55_000)]);
        assert_eq!(part_spans(&parts, 1), [(5000, 55_000)]);
        assert_eq!(moves_danced_by(&parts, 0), moves_danced_by(&parts, 2));
        assert_eq!(resting(&parts), []);
    }

    #[test]
    fn a_segment_touching_the_trim_from_inside_keeps_its_bounds() {
        // Player 2's dancer starts exactly at the trim's start and stops exactly at its end.
        let parts = trimmed_minute(&[&[(20_000, 30_000)], &[(5000, 55_000)]], late_trim());
        assert_eq!(part_spans(&parts, 1), [(5000, 55_000)]);
        assert_eq!(part_spans(&parts, 0), [(20_000, 30_000)]);
    }

    #[test]
    fn a_late_dancer_with_a_trim_of_one_side_keeps_the_other_as_detected() {
        let parts = trimmed_minute(
            &[&[(0, 50_000)], &[(25_000, 58_000)]],
            trim(Some(5000), None),
        );
        assert_eq!(part_spans(&parts, 0), [(5000, 50_000)]);
        assert_eq!(part_spans(&parts, 1), [(25_000, 58_000)]);
    }

    #[test]
    fn refuses_a_trim_beyond_the_video() {
        let bad = trim(Some(10_000), None);
        assert_eq!(
            trimmed(&[(1000, 2000)], &[], bad),
            Err(RoundError::Trim(DanceTrimError::BeyondVideo {
                trim: bad,
                duration: Duration::from_secs(10),
            }))
        );
    }

    #[test]
    fn a_player_who_does_not_dance_the_round_does_not_rest_in_it() {
        let parts = PlayerParts::trimmed(players(1), DanceTrim::NONE, |_| part(&[])).unwrap();
        assert!(!parts.rests_throughout(players(4).player(3).unwrap()));
        assert_eq!(resting(&parts), [0]);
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
