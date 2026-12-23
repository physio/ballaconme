use body::Keypoint;

use super::*;

/// Camera frames twice as wide as they are high, so that a share `s` of the players' view lies
/// at x = 2 (1 − s) in the camera image.
fn aspect() -> FrameAspect {
    FrameAspect::new(2.0).unwrap()
}

fn threshold() -> Confidence {
    Confidence::new(0.3).unwrap()
}

fn count(players: u8) -> PlayerCount {
    PlayerCount::new(players).unwrap()
}

fn player(index: u8) -> Player {
    PlayerCount::MAX.player(index).unwrap()
}

fn zones(players: u8) -> PlayerZones {
    PlayerZones::new(
        count(players),
        aspect(),
        MostProminentPerson::new(threshold()),
    )
}

/// The x in the camera image of a share of the players' view.
fn camera_x(share: f32) -> f32 {
    2.0 * (1.0 - share)
}

/// A person `height` tall whose torso and body box are centred at `share` of the players'
/// view, every keypoint at `confidence`.
fn person_with(share: f32, height: f32, confidence: f32) -> Pose {
    let x = camera_x(share);
    Pose::from_fn(|landmark| {
        #[expect(clippy::cast_precision_loss, reason = "a landmark index is below 17")]
        let down = landmark.index() as f32 / 16.0;
        let side = if landmark.index() % 2 == 0 { 0.1 } else { -0.1 };
        Keypoint::from_raw(x + side * height, down * height, confidence).unwrap()
    })
}

/// A person `height` tall centred at `share` of the players' view.
fn person(share: f32, height: f32) -> Pose {
    person_with(share, height, 0.9)
}

/// A person half the frame high centred at `share` of the players' view.
fn at(share: f32) -> Pose {
    person(share, 0.5)
}

/// The player of each person, in order.
fn players_of(assignment: &PlayerAssignment, people: usize) -> Vec<Option<u8>> {
    (0..people)
        .map(|person| assignment.player_of(person).map(Player::number))
        .collect()
}

/// The player each of `shares` is assigned to, frame after frame, for one person alone.
fn walk(zones: &mut PlayerZones, shares: &[f32]) -> Vec<Option<u8>> {
    shares
        .iter()
        .map(|&share| zones.assign(&[at(share)]).player_of(0).map(Player::number))
        .collect()
}

// Frame aspect and zone margin.

#[test]
fn measures_the_frame_aspect_from_the_camera_format() {
    let aspect = FrameAspect::of(1280, 720).unwrap();
    assert!((aspect.ratio() - 16.0 / 9.0).abs() < 1e-6);
    assert_eq!(FrameAspect::of(640, 640).unwrap().ratio(), 1.0);
}

#[test]
fn refuses_a_frame_without_width_or_height() {
    assert_eq!(FrameAspect::of(0, 720), Err(ZoneError::FrameAspect(0.0)));
    assert!(matches!(
        FrameAspect::of(1280, 0),
        Err(ZoneError::FrameAspect(ratio)) if ratio.is_infinite()
    ));
    assert!(FrameAspect::new(f32::NAN).is_err());
    assert!(FrameAspect::new(-1.0).is_err());
}

#[test]
fn accepts_a_zone_margin_from_none_to_the_widest() {
    assert_eq!(ZoneMargin::new(0.0), Ok(ZoneMargin::NONE));
    assert_eq!(ZoneMargin::new(0.1), Ok(ZoneMargin::MAX));
    assert_eq!(ZoneMargin::default().share(), 0.04);
}

#[test]
fn refuses_a_negative_too_wide_or_missing_zone_margin() {
    assert_eq!(ZoneMargin::new(-0.01), Err(ZoneError::Margin(-0.01)));
    assert_eq!(ZoneMargin::new(0.11), Err(ZoneError::Margin(0.11)));
    assert!(ZoneMargin::new(f32::NAN).is_err());
}

#[test]
fn explains_a_refused_aspect_or_margin() {
    assert_eq!(
        ZoneError::Margin(0.5).to_string(),
        "a zone margin must lie between 0 and 0.1 of the frame width, got 0.5"
    );
    assert!(
        ZoneError::FrameAspect(0.0)
            .to_string()
            .contains("aspect of 0")
    );
}

// Zones.

#[test]
fn splits_the_players_view_into_equal_columns_from_the_players_left() {
    let edges: Vec<_> = Zone::all(count(4))
        .map(|zone| (zone.player().number(), zone.left(), zone.right()))
        .collect();
    assert_eq!(
        edges,
        [
            (1, 0.0, 0.25),
            (2, 0.25, 0.5),
            (3, 0.5, 0.75),
            (4, 0.75, 1.0)
        ]
    );
    let halves: Vec<_> = Zone::all(count(2)).map(Zone::right).collect();
    assert_eq!(halves, [0.5, 1.0]);
}

#[test]
fn makes_the_whole_frame_the_zone_of_a_single_player() {
    let zone = Zone::of(Player::FIRST, PlayerCount::ONE).unwrap();
    assert_eq!((zone.left(), zone.right()), (0.0, 1.0));
    for share in [-3.0, 0.0, 0.5, 1.0, 7.0] {
        assert!(zone.contains(share), "{share}");
    }
}

#[test]
fn includes_the_left_edge_of_a_zone_and_excludes_its_right_edge() {
    let [first, second] = [0, 1].map(|index| Zone::of(player(index), count(2)).unwrap());
    assert!(!first.contains(0.5));
    assert!(second.contains(0.5));
    assert!(first.contains(0.499));
}

#[test]
fn stretches_the_outer_zones_beyond_the_frame() {
    let zones: Vec<_> = Zone::all(count(3)).collect();
    assert!(zones[0].contains(-0.2));
    assert!(zones[2].contains(1.2));
    assert!(!zones[1].contains(-0.2) && !zones[1].contains(1.2));
}

#[test]
fn has_no_zone_for_someone_who_is_not_a_player() {
    assert_eq!(Zone::of(player(2), count(2)), None);
    assert_eq!(
        Zone::of(player(1), count(2)).map(Zone::player),
        Some(player(1))
    );
}

// Player assignment.

#[test]
fn assigns_the_most_prominent_person_in_view_to_a_single_player() {
    let rule = MostProminentPerson::new(threshold());
    let crowds = [
        vec![at(0.1), person(0.9, 0.8), person(0.5, 0.3)],
        vec![person(0.02, 0.9), at(0.98)],
        vec![at(0.5)],
        vec![person_with(0.5, 1.0, 0.1), at(0.2)],
    ];
    for people in crowds {
        let assignment = zones(1).assign(&people);
        assert_eq!(
            assignment.person_of(Player::FIRST),
            rule.most_prominent(&people),
            "{people:?}"
        );
    }
}

#[test]
fn assigns_two_players_left_and_right_as_the_players_see_it() {
    // The person on the left of the camera image is on the players' right.
    let people = [
        person_with(0.8, 0.5, 0.9), // camera x = 0.4
        person_with(0.2, 0.5, 0.9), // camera x = 1.6
    ];
    assert!(people[0].keypoint(Landmark::Nose).position().x() < 1.0);
    let assignment = zones(2).assign(&people);
    assert_eq!(players_of(&assignment, 2), [Some(2), Some(1)]);
    assert_eq!(assignment.person_of(player(0)), Some(1));
    assert_eq!(assignment.person_of(player(1)), Some(0));
}

#[test]
fn assigns_three_and_four_players_to_their_columns() {
    let three = [at(0.9), at(0.1), at(0.5)];
    assert_eq!(
        players_of(&zones(3).assign(&three), 3),
        [Some(3), Some(1), Some(2)]
    );
    let four = [at(0.6), at(0.4), at(0.9), at(0.1)];
    assert_eq!(
        players_of(&zones(4).assign(&four), 4),
        [Some(3), Some(2), Some(4), Some(1)]
    );
}

#[test]
fn lists_the_assigned_players_in_order() {
    let assignment = zones(4).assign(&[at(0.9), at(0.1)]);
    let assigned: Vec<_> = assignment
        .assigned()
        .map(|(player, person)| (player.number(), person))
        .collect();
    assert_eq!(assigned, [(1, 1), (4, 0)]);
    assert_eq!(assignment.person_of(player(1)), None);
}

#[test]
fn assigns_a_person_on_a_boundary_to_the_zone_on_its_right_when_nobody_was_seen() {
    assert_eq!(walk(&mut zones(2), &[0.5]), [Some(2)]);
    assert_eq!(walk(&mut zones(4), &[0.25]), [Some(2)]);
}

#[test]
fn keeps_a_player_dancing_on_a_boundary_in_their_zone() {
    let mut zones = zones(2);
    let shares = [0.44, 0.47, 0.49, 0.51, 0.53, 0.51, 0.49, 0.52, 0.535];
    assert_eq!(walk(&mut zones, &shares), [Some(1); 9]);
}

#[test]
fn moves_a_player_to_the_next_zone_once_past_the_margin_and_back_only_past_it_again() {
    let mut zones = zones(2);
    let right = [0.45, 0.48, 0.51, 0.535, 0.545, 0.56];
    assert_eq!(
        walk(&mut zones, &right),
        [Some(1), Some(1), Some(1), Some(1), Some(2), Some(2)]
    );
    let back = [0.53, 0.5, 0.47, 0.465, 0.455, 0.45];
    assert_eq!(
        walk(&mut zones, &back),
        [Some(2), Some(2), Some(2), Some(2), Some(1), Some(1)]
    );
}

#[test]
fn switches_zone_at_the_boundary_without_a_margin() {
    let mut zones = zones(2).with_margin(ZoneMargin::NONE);
    assert_eq!(
        walk(&mut zones, &[0.48, 0.499, 0.5, 0.499]),
        [Some(1), Some(1), Some(2), Some(1)]
    );
}

#[test]
fn does_not_pull_a_newcomer_near_a_boundary_towards_a_player_seen_far_away() {
    let mut zones = zones(2);
    // Player 2 dances far right; someone new steps in just left of the boundary.
    zones.assign(&[at(0.9)]);
    let assignment = zones.assign(&[at(0.9), at(0.48)]);
    assert_eq!(players_of(&assignment, 2), [Some(2), Some(1)]);
}

#[test]
fn keeps_two_players_crowding_a_boundary_in_their_own_zones() {
    let mut zones = zones(2);
    let apart = zones.assign(&[at(0.465), at(0.535)]);
    assert_eq!(players_of(&apart, 2), [Some(1), Some(2)]);
    let closer = zones.assign(&[at(0.49), at(0.51)]);
    assert_eq!(players_of(&closer, 2), [Some(1), Some(2)]);
    // Reported in the other order, each stays with the player last seen nearest them.
    let swapped = zones.assign(&[at(0.505), at(0.495)]);
    assert_eq!(players_of(&swapped, 2), [Some(2), Some(1)]);
}

#[test]
fn forgets_where_a_player_was_once_someone_else_is_seen_there() {
    let mut zones = zones(2);
    // Player 1 walks into the zone of player 2 and becomes player 2 past the margin.
    assert_eq!(
        walk(&mut zones, &[0.45, 0.48, 0.51, 0.535, 0.545]),
        [Some(1), Some(1), Some(1), Some(1), Some(2)]
    );
    // Back within the margin, nearer to where player 1 was last seen than player 2: still
    // player 2, because player 1's last sighting was forgotten.
    assert_eq!(walk(&mut zones, &[0.538, 0.532]), [Some(2), Some(2)]);
}

#[test]
fn takes_the_most_prominent_of_two_people_in_one_zone() {
    // The smaller person stands right in the middle of the zone, the bigger one off-centre.
    let people = [person(0.25, 0.3), person(0.1, 0.8)];
    let assignment = zones(2).assign(&people);
    assert_eq!(players_of(&assignment, 2), [None, Some(1)]);
    assert_eq!(assignment.person_of(player(1)), None);
}

#[test]
fn gives_a_tie_in_one_zone_to_the_first_person_reported() {
    let assignment = zones(2).assign(&[at(0.6), at(0.9)]);
    assert_eq!(players_of(&assignment, 2), [Some(2), None]);
}

#[test]
fn assigns_nobody_to_a_player_who_left_the_frame_then_them_again_when_back() {
    let mut zones = zones(2);
    let both = zones.assign(&[at(0.2), at(0.8)]);
    assert_eq!(players_of(&both, 2), [Some(1), Some(2)]);
    let gone = zones.assign(&[at(0.8)]);
    assert_eq!(gone.person_of(player(0)), None);
    assert_eq!(gone.person_of(player(1)), Some(0));
    let back = zones.assign(&[at(0.8), at(0.15)]);
    assert_eq!(players_of(&back, 2), [Some(2), Some(1)]);
}

#[test]
fn assigns_nobody_in_an_empty_frame() {
    let assignment = zones(3).assign(&[]);
    assert_eq!(assignment, PlayerAssignment::nobody(count(3)));
    assert_eq!(assignment.assigned().count(), 0);
    assert_eq!(assignment.player_of(0), None);
}

#[test]
fn ignores_people_without_a_body_box_with_an_area() {
    let faint = person_with(0.2, 0.5, 0.1);
    let flat = Pose::from_fn(|_| Keypoint::from_raw(camera_x(0.8), 0.5, 0.9).unwrap());
    let assignment = zones(2).assign(&[faint, flat]);
    assert_eq!(assignment.assigned().count(), 0);
}

#[test]
fn ignores_a_person_whose_keypoints_are_absurdly_far_away() {
    let absurd = Pose::from_fn(|landmark| {
        let x = if landmark.index() == 0 { f32::MAX } else { 1.0 };
        Keypoint::from_raw(x, 0.1, 0.9).unwrap()
    });
    let assignment = zones(2).assign(&[absurd]);
    assert_eq!(assignment.assigned().count(), 0);
}

#[test]
fn assigns_someone_partly_outside_the_frame_to_the_outer_zone() {
    let assignment = zones(2).assign(&[at(-0.05), at(1.05)]);
    assert_eq!(players_of(&assignment, 2), [Some(1), Some(2)]);
}

#[test]
fn places_a_player_by_their_torso_not_by_an_outstretched_arm() {
    // The torso stands at 0.4 of the players' view; the left arm reaches far to the right.
    let reaching = Pose::from_fn(|landmark| {
        let (share, y) = match landmark {
            Landmark::LeftElbow => (0.6, 0.2),
            Landmark::LeftWrist => (0.8, 0.2),
            Landmark::LeftShoulder | Landmark::LeftHip => (0.38, 0.3),
            Landmark::RightShoulder | Landmark::RightHip => (0.42, 0.3),
            _ => (0.4, 0.5),
        };
        Keypoint::from_raw(camera_x(share), y, 0.9).unwrap()
    });
    let assignment = zones(2).assign(&[reaching]);
    assert_eq!(assignment.player_of(0), Some(player(0)));
}

#[test]
fn places_a_player_by_their_body_box_when_no_torso_keypoint_is_reliable() {
    let torso = [
        Landmark::LeftShoulder,
        Landmark::RightShoulder,
        Landmark::LeftHip,
        Landmark::RightHip,
    ];
    // Only the head and legs are seen, spanning 0.6 to 0.8 of the players' view.
    let legs = Pose::from_fn(|landmark| {
        let confidence = if torso.contains(&landmark) { 0.1 } else { 0.9 };
        let share = if landmark.index() % 2 == 0 { 0.6 } else { 0.8 };
        let y = if landmark.index() > 8 { 0.15 } else { 0.1 };
        Keypoint::from_raw(camera_x(share), y, confidence).unwrap()
    });
    let assignment = zones(3).assign(&[legs]);
    // The body box centre, 0.7, lies in the right zone.
    assert_eq!(assignment.player_of(0), Some(player(2)));
}

#[test]
fn remembers_nothing_from_a_zone_layout_of_another_round() {
    let mut first = zones(2);
    first.assign(&[at(0.49)]);
    let mut fresh = zones(2);
    assert_eq!(walk(&mut fresh, &[0.51]), [Some(2)]);
    assert_eq!(fresh.players(), count(2));
}
