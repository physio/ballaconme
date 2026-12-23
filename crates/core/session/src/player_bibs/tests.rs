use body::{Confidence, Frame, Keypoint, Landmark};

use super::*;
use crate::{BibColour, Hue, TorsoColour};

/// Camera frames are twice as wide as high: x runs from 0 to 2. The players' view is the
/// camera image mirrored, so player 1's zone, on the players' left, is x from 1 to 2.
fn aspect() -> FrameAspect {
    FrameAspect::new(2.0).unwrap()
}

fn threshold() -> Confidence {
    Confidence::new(0.3).unwrap()
}

fn player(index: u8) -> Player {
    PlayerCount::MAX.player(index).unwrap()
}

fn bibs(colours: &[BibColour]) -> PlayerBibs {
    PlayerBibs::new(
        BibColours::new(colours).unwrap(),
        aspect(),
        MostProminentPerson::new(threshold()),
    )
}

/// The torso colour a bib of `colour` shows under the default palette.
#[expect(
    clippy::unnecessary_wraps,
    reason = "people wear a bib or not: both are passed alike"
)]
fn wearing(colour: BibColour) -> Option<TorsoColour> {
    Some(TorsoColour::new(BibPalette::default().hue(colour), 0.8).unwrap())
}

/// Where each landmark of a person standing `height` tall at camera x = 0 lies, from y = 0.1.
fn body(landmark: Landmark, height: f32) -> (f32, f32) {
    let (x, y) = match landmark {
        Landmark::Nose | Landmark::LeftEye | Landmark::RightEye => (0.0, 0.08),
        Landmark::LeftEar => (0.04, 0.08),
        Landmark::RightEar => (-0.04, 0.08),
        // The person faces the camera: their left is the right of the image.
        Landmark::LeftShoulder => (0.125, 0.2),
        Landmark::RightShoulder => (-0.125, 0.2),
        Landmark::LeftElbow => (0.2, 0.35),
        Landmark::RightElbow => (-0.2, 0.35),
        Landmark::LeftWrist => (0.25, 0.5),
        Landmark::RightWrist => (-0.25, 0.5),
        Landmark::LeftHip => (0.1, 0.55),
        Landmark::RightHip => (-0.1, 0.55),
        Landmark::LeftKnee => (0.1, 0.8),
        Landmark::RightKnee => (-0.1, 0.8),
        Landmark::LeftAnkle => (0.1, 1.0),
        Landmark::RightAnkle => (-0.1, 1.0),
    };
    (x * height, 0.1 + y * height)
}

/// A person `height` tall standing at camera x, every keypoint reliable.
fn person_sized(x: f32, height: f32) -> Pose {
    Pose::from_fn(|landmark| {
        let (dx, y) = body(landmark, height);
        Keypoint::from_raw(x + dx, y, 0.9).unwrap()
    })
}

/// A person 0.6 of the frame high standing at camera x.
fn person(x: f32) -> Pose {
    person_sized(x, 0.6)
}

/// The live poses of a frame captured at `millis`, with each person's torso colour.
fn frame(millis: u64, people: &[(Pose, Option<TorsoColour>)]) -> LivePoses {
    let mut colours = people.iter().map(|(_, colour)| *colour);
    LivePoses::new(
        MonotonicInstant::from_millis(millis),
        None,
        people.iter().map(|(pose, _)| pose.clone()).collect(),
    )
    .with_torso_colours(|_| colours.next().flatten())
}

/// The player number of each person, in order.
fn players_of(assignment: &PlayerAssignment, people: usize) -> Vec<Option<u8>> {
    (0..people)
        .map(|person| assignment.player_of(person).map(Player::number))
        .collect()
}

/// Assigns one frame and gives the player number of each person.
fn assign(
    bibs: &mut PlayerBibs,
    millis: u64,
    people: &[(Pose, Option<TorsoColour>)],
) -> Vec<Option<u8>> {
    players_of(&bibs.assign(&frame(millis, people)), people.len())
}

/// Frames come every 66 ms, as from a camera estimated at 15 frames a second.
const FRAME_MILLIS: u64 = 66;

// Recognition.

#[test]
fn recognises_each_player_by_bib_wherever_they_stand() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    // Red stands in zone 2 (camera left), blue in zone 1 (camera right).
    let people = [
        (person(0.5), wearing(BibColour::Red)),
        (person(1.5), wearing(BibColour::Blue)),
    ];
    assert_eq!(assign(&mut players, 0, &people), [Some(1), Some(2)]);
    assert_eq!(players.players().get(), 2);
    assert_eq!(players.bibs().colour_of(player(1)), Some(BibColour::Blue));
}

#[test]
fn recognises_four_players_in_any_order() {
    let colours = [
        BibColour::Yellow,
        BibColour::Green,
        BibColour::Blue,
        BibColour::Red,
    ];
    let mut players = bibs(&colours);
    let people = [
        (person(0.2), wearing(BibColour::Red)),
        (person(0.7), wearing(BibColour::Green)),
        (person(1.2), wearing(BibColour::Yellow)),
        (person(1.7), wearing(BibColour::Blue)),
    ];
    for frame in 0..3 {
        assert_eq!(
            assign(&mut players, frame * FRAME_MILLIS, &people),
            [Some(4), Some(2), Some(1), Some(3)]
        );
    }
}

#[test]
fn keeps_a_single_player_by_bib_even_behind_a_bigger_bystander() {
    let mut players = bibs(&[BibColour::Orange]);
    let people = [
        (person_sized(0.5, 0.9), None),
        (person(1.5), wearing(BibColour::Orange)),
    ];
    assert_eq!(assign(&mut players, 0, &people), [None, Some(1)]);
}

#[test]
fn trusts_a_matching_reading_more_the_closer_it_is() {
    // A hue between red and orange is read too doubtfully to recognise anyone at once.
    let mut players = bibs(&[BibColour::Red, BibColour::Orange]);
    let doubtful = TorsoColour::new(Hue::new(8.0).unwrap(), 0.8).ok();
    let people = [(person(1.5), doubtful)];
    let assignment = players.assign(&frame(0, &people));
    // Nobody is recognised, so the person falls back to zone 1, which is player 1's.
    assert_eq!(players_of(&assignment, 1), [Some(1)]);
    assert!(
        players
            .tracks
            .iter()
            .all(|track| track.recognised.is_none())
    );
}

// Tracking and hysteresis.

#[test]
fn keeps_the_players_through_a_misread_frame() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    let red_at = person(0.5);
    let blue_at = person(1.5);
    for frame in 0..10 {
        // In frames 4 to 6 the red player's torso is read as blue: a shadow, a turn.
        let red_reads = if (4..=6).contains(&frame) {
            wearing(BibColour::Blue)
        } else {
            wearing(BibColour::Red)
        };
        let people = [
            (red_at.clone(), red_reads),
            (blue_at.clone(), wearing(BibColour::Blue)),
        ];
        assert_eq!(
            assign(&mut players, frame * FRAME_MILLIS, &people),
            [Some(1), Some(2)],
            "frame {frame}"
        );
    }
}

#[test]
fn changes_player_only_after_a_lasting_contrary_reading() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    let at = person(1.0);
    for frame in 0..5 {
        let people = [(at.clone(), wearing(BibColour::Red))];
        assert_eq!(
            assign(&mut players, frame * FRAME_MILLIS, &people),
            [Some(1)]
        );
    }
    // The student swaps bibs: about half a second later they are player 2.
    let mut changed_at = None;
    for frame in 5..30 {
        let people = [(at.clone(), wearing(BibColour::Blue))];
        let assigned = assign(&mut players, frame * FRAME_MILLIS, &people);
        if assigned == [Some(2)] && changed_at.is_none() {
            changed_at = Some(frame);
        }
    }
    let frames = changed_at.expect("the player should change") - 5;
    assert!((4..=10).contains(&frames), "changed after {frames} frames");
}

#[test]
fn follows_two_players_crossing() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    // Red walks from x = 1.6 to 0.4 and blue, a step nearer the camera, the other way: they
    // pass each other at x = 1.
    for frame in 0..=36_u16 {
        let step = f32::from(frame) / 36.0;
        let people = [
            (person(1.6 - 1.2 * step), wearing(BibColour::Red)),
            (
                person_sized(0.4 + 1.2 * step, 0.66),
                wearing(BibColour::Blue),
            ),
        ];
        assert_eq!(
            assign(&mut players, u64::from(frame) * FRAME_MILLIS, &people),
            [Some(1), Some(2)],
            "frame {frame}"
        );
    }
}

#[test]
fn follows_two_players_crossing_with_their_torsos_unread_while_passing() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    for frame in 0..=36_u16 {
        let step = f32::from(frame) / 36.0;
        // Near the crossing neither bib can be read: arms, overlap.
        let passing = (14..=22).contains(&frame);
        let read = |colour| if passing { None } else { wearing(colour) };
        let people = [
            (person(1.6 - 1.2 * step), read(BibColour::Red)),
            (person_sized(0.4 + 1.2 * step, 0.66), read(BibColour::Blue)),
        ];
        let assigned = assign(&mut players, u64::from(frame) * FRAME_MILLIS, &people);
        // Their tracks follow them by position; each keeps their player.
        assert_eq!(assigned, [Some(1), Some(2)], "frame {frame}");
    }
}

#[test]
fn keeps_a_hidden_player_out_until_their_track_is_forgotten() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    let red = (person(1.5), wearing(BibColour::Red));
    let blue = (person(0.7), wearing(BibColour::Blue));
    assert_eq!(
        assign(&mut players, 0, &[red.clone(), blue]),
        [Some(1), Some(2)]
    );
    // Blue leaves the frame; a classmate without a bib stands in zone 2, at the edge.
    let classmate = (person(0.05), None);
    for millis in (FRAME_MILLIS..=1_200).step_by(66) {
        let expected = if millis <= 1_000 { None } else { Some(2) };
        assert_eq!(
            assign(&mut players, millis, &[red.clone(), classmate.clone()]),
            // Once blue's track is forgotten, zone 2 falls back to whoever stands there.
            [Some(1), expected],
            "at {millis} ms"
        );
    }
}

#[test]
fn recognises_a_player_again_when_they_come_back() {
    let mut players = bibs(&[BibColour::Green]);
    assert_eq!(
        assign(&mut players, 0, &[(person(1.0), wearing(BibColour::Green))]),
        [Some(1)]
    );
    assert_eq!(assign(&mut players, 66, &[]), Vec::<Option<u8>>::new());
    // Back three seconds later at the other side of the frame.
    assert_eq!(
        assign(
            &mut players,
            3_000,
            &[(person(0.2), wearing(BibColour::Green))]
        ),
        [Some(1)]
    );
}

#[test]
fn gives_a_bib_to_the_most_convinced_of_two_tracks() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    let red = (person(1.5), wearing(BibColour::Red));
    for frame in 0..5 {
        assign(
            &mut players,
            frame * FRAME_MILLIS,
            core::slice::from_ref(&red),
        );
    }
    // A bystander in a pale red bib walks in.
    let pale = TorsoColour::new(BibPalette::default().hue(BibColour::Red), 0.3).ok();
    let people = [red, (person(0.5), pale)];
    assert_eq!(
        assign(&mut players, 5 * FRAME_MILLIS, &people),
        [Some(1), None]
    );
}

// Zone fallback.

#[test]
fn falls_back_to_zones_for_a_player_without_a_bib() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    // Player 1 has a red bib and dances in zone 2; player 2 forgot their bib, in zone 2 too…
    let red = (person(0.3), wearing(BibColour::Red));
    let no_bib = (person(0.7), None);
    assert_eq!(
        assign(&mut players, 0, &[red.clone(), no_bib.clone()]),
        [Some(1), Some(2)]
    );
    // …but not in zone 1, which is player 1's zone: player 2 then has nobody.
    let wrong_zone = (person(1.5), None);
    assert_eq!(
        assign(&mut players, 66, &[red, wrong_zone]),
        [Some(1), None]
    );
}

#[test]
fn treats_an_unknown_colour_like_no_bib() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    let red = (person(1.5), wearing(BibColour::Red));
    let blue = (person(1.2), wearing(BibColour::Blue));
    // A classmate in a green bib, not one of the round, in zone 2.
    let green = (person(0.5), wearing(BibColour::Green));
    assert_eq!(
        assign(&mut players, 0, &[red.clone(), blue, green.clone()]),
        [Some(1), Some(2), None]
    );
    // Once blue is gone and forgotten, zone 2 falls back to them.
    assert_eq!(
        assign(&mut players, 2_000, &[red, green]),
        [Some(1), Some(2)]
    );
}

#[test]
fn assigns_by_zone_alone_when_no_torso_colour_was_sampled() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    let live = LivePoses::new(
        MonotonicInstant::START,
        None,
        vec![person(0.5), person(1.5)],
    );
    let mut zones = PlayerZones::new(
        players.players(),
        aspect(),
        MostProminentPerson::new(threshold()),
    );
    assert_eq!(players.assign(&live), zones.assign(live.poses()));
    assert_eq!(players_of(&players.assign(&live), 2), [Some(2), Some(1)]);
}

// Worst and edge cases.

#[test]
fn assigns_nobody_in_an_empty_frame() {
    let mut players = bibs(&[BibColour::Red]);
    assert_eq!(
        players.assign(&frame(0, &[])),
        PlayerAssignment::nobody(PlayerCount::ONE)
    );
}

#[test]
fn ignores_people_without_a_body_box() {
    let mut players = bibs(&[BibColour::Red]);
    let unseen = Pose::from_fn(|_| Keypoint::from_raw(1.0, 0.5, 0.1).unwrap());
    let people = [(unseen, wearing(BibColour::Red))];
    assert_eq!(assign(&mut players, 0, &people), [None]);
    assert_eq!(players.tracks, []);
}

#[test]
fn keeps_a_bounded_number_of_tracks_in_a_crowd() {
    let mut players = bibs(&[BibColour::Red, BibColour::Blue]);
    #[expect(clippy::cast_precision_loss, reason = "a few people")]
    let crowd: Vec<_> = (0..20)
        .map(|index| (person_sized(0.05 + index as f32 * 0.1, 0.3), None))
        .collect();
    for frame in 0..3 {
        let mut people = vec![
            (person(1.5), wearing(BibColour::Red)),
            (person(0.5), wearing(BibColour::Blue)),
        ];
        people.extend(crowd.iter().cloned());
        let assigned = assign(&mut players, frame * FRAME_MILLIS, &people);
        assert_eq!(assigned[..2], [Some(1), Some(2)]);
    }
    assert_eq!(players.tracks.len(), MAX_TRACKS);
}

#[test]
fn copes_with_frames_out_of_order() {
    let mut players = bibs(&[BibColour::Red]);
    let red = (person(1.0), wearing(BibColour::Red));
    assert_eq!(
        assign(&mut players, 1_000, core::slice::from_ref(&red)),
        [Some(1)]
    );
    assert_eq!(assign(&mut players, 900, &[red]), [Some(1)]);
}

#[test]
fn can_use_a_calibrated_palette() {
    // In this gym the green bibs look teal.
    let palette = BibPalette::default().with_hue(BibColour::Green, Hue::new(170.0).unwrap());
    let mut players = bibs(&[BibColour::Green, BibColour::Blue]).with_palette(palette);
    let teal = TorsoColour::new(Hue::new(172.0).unwrap(), 0.7).ok();
    assert_eq!(assign(&mut players, 0, &[(person(0.3), teal)]), [Some(1)]);
}

// From camera frames.

const WIDTH: u32 = 320;
const HEIGHT: u32 = 160;

/// A camera frame of a grey gym wall with each person's torso painted in their colour, and
/// the live poses of those people with the torso colours sampled from it.
#[expect(
    clippy::cast_precision_loss,
    reason = "test frames are 320 pixels wide"
)]
fn filmed(millis: u64, people: &[(f32, [u8; 3])]) -> LivePoses {
    let poses: Vec<Pose> = people.iter().map(|&(x, _)| person(x)).collect();
    let torso = |pose: &Pose| {
        let h = HEIGHT as f32;
        let top_left = pose.keypoint(Landmark::RightShoulder).position();
        let bottom_right = pose.keypoint(Landmark::LeftHip).position();
        // The torso is a little wider than the hips, like a bib.
        (
            top_left.x() * h,
            top_left.y() * h,
            (bottom_right.x() + 0.025) * h,
            bottom_right.y() * h,
        )
    };
    let rects: Vec<_> = poses.iter().map(torso).collect();
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let colour = rects
                .iter()
                .zip(people)
                .find(|((left, top, right, bottom), _)| {
                    fx >= *left && fx < *right && fy >= *top && fy < *bottom
                })
                .map_or([120, 120, 120], |(_, &(_, colour))| colour);
            pixels.extend(colour);
        }
    }
    let frame = Frame::new(WIDTH, HEIGHT, pixels).unwrap();
    LivePoses::new(MonotonicInstant::from_millis(millis), None, poses)
        .with_torso_colours(|pose| TorsoColour::sample(&frame, pose, threshold()))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a dimmed channel stays in 0..=255"
)]
fn dimmed([r, g, b]: [u8; 3], factor: f32) -> [u8; 3] {
    let dim = |channel: u8| (f32::from(channel) * factor).round() as u8;
    [dim(r), dim(g), dim(b)]
}

#[test]
fn identifies_players_from_frames_under_changing_light() {
    let mut players = bibs(&[BibColour::Blue, BibColour::Yellow, BibColour::Red]);
    let (red, yellow, blue) = ([200, 25, 35], [230, 200, 30], [25, 70, 190]);
    // The light dims as clouds pass over the gym's windows, and the players move around.
    for (frame, factor) in (0_u16..).zip([1.0, 0.7, 0.45, 0.3, 0.6, 1.0]) {
        let shift = f32::from(frame) * 0.05;
        let live = filmed(
            u64::from(frame) * FRAME_MILLIS,
            &[
                (0.3 + shift, dimmed(red, factor)),
                (1.0 - shift, dimmed(yellow, factor)),
                (1.7, dimmed(blue, factor)),
            ],
        );
        assert_eq!(
            players_of(&players.assign(&live), 3),
            [Some(3), Some(2), Some(1)],
            "light {factor}"
        );
    }
}

#[test]
fn falls_back_to_zones_from_frames_of_a_player_in_a_white_shirt() {
    let mut players = bibs(&[BibColour::Red, BibColour::Green]);
    // Player 1 wears red in zone 1; player 2 has no bib over a white shirt, in zone 2.
    let live = filmed(0, &[(1.5, [200, 25, 35]), (0.5, [235, 235, 230])]);
    assert_eq!(live.torso_colour(1), None);
    assert_eq!(players_of(&players.assign(&live), 2), [Some(1), Some(2)]);
}
