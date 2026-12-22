//! Joint angles and limb orientations: how a body is bent, whatever its size or place in the frame.

use crate::{Angle, Confidence, Landmark, Pose, Position};

/// A joint where two body segments meet and bend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[allow(missing_docs)] // The variant names are self-explanatory.
pub enum Joint {
    LeftShoulder,
    RightShoulder,
    LeftElbow,
    RightElbow,
    LeftHip,
    RightHip,
    LeftKnee,
    RightKnee,
}

impl Joint {
    /// The number of joints.
    pub const COUNT: usize = 8;

    /// All joints.
    pub const ALL: [Self; Self::COUNT] = [
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::LeftElbow,
        Self::RightElbow,
        Self::LeftHip,
        Self::RightHip,
        Self::LeftKnee,
        Self::RightKnee,
    ];

    /// The three landmarks that define the joint angle: one segment end, the joint itself,
    /// and the other segment end.
    #[must_use]
    pub const fn landmarks(self) -> [Landmark; 3] {
        use Landmark as L;
        match self {
            Self::LeftShoulder => [L::LeftHip, L::LeftShoulder, L::LeftElbow],
            Self::RightShoulder => [L::RightHip, L::RightShoulder, L::RightElbow],
            Self::LeftElbow => [L::LeftShoulder, L::LeftElbow, L::LeftWrist],
            Self::RightElbow => [L::RightShoulder, L::RightElbow, L::RightWrist],
            Self::LeftHip => [L::LeftShoulder, L::LeftHip, L::LeftKnee],
            Self::RightHip => [L::RightShoulder, L::RightHip, L::RightKnee],
            Self::LeftKnee => [L::LeftHip, L::LeftKnee, L::LeftAnkle],
            Self::RightKnee => [L::RightHip, L::RightKnee, L::RightAnkle],
        }
    }

    /// The same joint on the other side of the body.
    #[must_use]
    pub const fn mirrored(self) -> Self {
        match self {
            Self::LeftShoulder => Self::RightShoulder,
            Self::RightShoulder => Self::LeftShoulder,
            Self::LeftElbow => Self::RightElbow,
            Self::RightElbow => Self::LeftElbow,
            Self::LeftHip => Self::RightHip,
            Self::RightHip => Self::LeftHip,
            Self::LeftKnee => Self::RightKnee,
            Self::RightKnee => Self::LeftKnee,
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// A limb segment whose orientation is measured relative to the torso axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[allow(missing_docs)] // The variant names are self-explanatory.
pub enum Limb {
    LeftUpperArm,
    RightUpperArm,
    LeftForearm,
    RightForearm,
    LeftThigh,
    RightThigh,
    LeftShin,
    RightShin,
}

impl Limb {
    /// The number of limb segments.
    pub const COUNT: usize = 8;

    /// All limb segments.
    pub const ALL: [Self; Self::COUNT] = [
        Self::LeftUpperArm,
        Self::RightUpperArm,
        Self::LeftForearm,
        Self::RightForearm,
        Self::LeftThigh,
        Self::RightThigh,
        Self::LeftShin,
        Self::RightShin,
    ];

    /// The landmarks at the two ends of the segment, the one closer to the torso first.
    #[must_use]
    pub const fn landmarks(self) -> [Landmark; 2] {
        use Landmark as L;
        match self {
            Self::LeftUpperArm => [L::LeftShoulder, L::LeftElbow],
            Self::RightUpperArm => [L::RightShoulder, L::RightElbow],
            Self::LeftForearm => [L::LeftElbow, L::LeftWrist],
            Self::RightForearm => [L::RightElbow, L::RightWrist],
            Self::LeftThigh => [L::LeftHip, L::LeftKnee],
            Self::RightThigh => [L::RightHip, L::RightKnee],
            Self::LeftShin => [L::LeftKnee, L::LeftAnkle],
            Self::RightShin => [L::RightKnee, L::RightAnkle],
        }
    }

    /// The same limb segment on the other side of the body.
    #[must_use]
    pub const fn mirrored(self) -> Self {
        match self {
            Self::LeftUpperArm => Self::RightUpperArm,
            Self::RightUpperArm => Self::LeftUpperArm,
            Self::LeftForearm => Self::RightForearm,
            Self::RightForearm => Self::LeftForearm,
            Self::LeftThigh => Self::RightThigh,
            Self::RightThigh => Self::LeftThigh,
            Self::LeftShin => Self::RightShin,
            Self::RightShin => Self::LeftShin,
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// All joint angles and limb orientations of a pose.
///
/// They do not depend on body size, distance or position in the frame. An angle that needs
/// an unreliable keypoint, or a segment of zero length, is unknown (`None`): it is never guessed.
#[derive(Debug, Clone, PartialEq)]
pub struct JointAngles {
    joints: [Option<Angle>; Joint::COUNT],
    limbs: [Option<Angle>; Limb::COUNT],
}

impl JointAngles {
    /// Measures a pose, trusting only keypoints that are reliable under the confidence threshold.
    #[must_use]
    pub fn from_pose(pose: &Pose, threshold: Confidence) -> Self {
        let at = |landmark| pose.reliable_position(landmark, threshold);
        let joints = Joint::ALL.map(|joint| {
            let [end, vertex, other_end] = joint.landmarks();
            joint_angle(at(end)?, at(vertex)?, at(other_end)?)
        });
        let torso = torso_axis(pose, threshold);
        let limbs = Limb::ALL.map(|limb| {
            let [proximal, distal] = limb.landmarks();
            let direction = Angle::of_segment(at(proximal)?, at(distal)?)?;
            Some(direction.difference(torso?))
        });
        Self { joints, limbs }
    }

    /// The angle at a joint, in [0°, 180°] (180° is a straight limb), or `None` when unknown.
    #[must_use]
    pub const fn joint(&self, joint: Joint) -> Option<Angle> {
        self.joints[joint.index()]
    }

    /// The signed orientation of a limb segment relative to the torso axis, in (−180°, 180°],
    /// positive clockwise as seen in the image, or `None` when unknown.
    ///
    /// A limb hanging along the torso is at 0°.
    #[must_use]
    pub const fn limb_orientation(&self, limb: Limb) -> Option<Angle> {
        self.limbs[limb.index()]
    }

    /// The joint angles of the mirrored pose: joint angles change sides, and limb orientations
    /// change sides and sign. Unknown angles stay unknown.
    ///
    /// It gives the same result as measuring [`Pose::mirrored`], up to rounding, without
    /// measuring again. Mirroring twice gives back the original exactly.
    #[must_use]
    pub fn mirrored(&self) -> Self {
        Self {
            joints: Joint::ALL.map(|joint| self.joint(joint.mirrored())),
            limbs: Limb::ALL.map(|limb| self.limb_orientation(limb.mirrored()).map(Angle::negated)),
        }
    }
}

/// The unsigned angle at `vertex` between the segments towards `end` and `other_end`, in [0, π].
fn joint_angle(end: Position, vertex: Position, other_end: Position) -> Option<Angle> {
    let towards_end = Angle::of_segment(vertex, end)?;
    let towards_other_end = Angle::of_segment(vertex, other_end)?;
    Angle::from_radians(towards_other_end.difference(towards_end).radians().abs()).ok()
}

/// The direction from the midpoint of the shoulders to the midpoint of the hips.
///
/// It needs all four keypoints: one side alone would tilt the axis and give wrong angles.
fn torso_axis(pose: &Pose, threshold: Confidence) -> Option<Angle> {
    let at = |landmark| pose.reliable_position(landmark, threshold);
    let shoulders = at(Landmark::LeftShoulder)?.midpoint(at(Landmark::RightShoulder)?);
    let hips = at(Landmark::LeftHip)?.midpoint(at(Landmark::RightHip)?);
    Angle::of_segment(shoulders, hips)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Keypoint;
    use crate::test_support::{
        assert_known_degrees, t_pose, t_pose_position, t_pose_with, threshold,
    };

    fn angles(pose: &Pose) -> JointAngles {
        JointAngles::from_pose(pose, threshold())
    }

    fn position(x: f32, y: f32) -> Position {
        Position::new(x, y).unwrap()
    }

    /// A T-pose where some landmarks move to new positions, at confidence 0.9.
    fn t_pose_moving(moves: &[(Landmark, f32, f32)]) -> Pose {
        t_pose_with(|landmark| {
            moves
                .iter()
                .find(|(moved, _, _)| *moved == landmark)
                .map(|&(_, x, y)| (x, y, 0.9))
        })
    }

    /// A T-pose where some landmarks drop to a new confidence, in place.
    fn t_pose_with_confidence(changes: &[(Landmark, f32)]) -> Pose {
        t_pose_with(|landmark| {
            changes
                .iter()
                .find(|(changed, _)| *changed == landmark)
                .map(|&(_, confidence)| {
                    let (x, y) = t_pose_position(landmark);
                    (x, y, confidence)
                })
        })
    }

    #[test]
    fn lists_each_joint_once_at_its_own_index() {
        for (position, joint) in Joint::ALL.iter().enumerate() {
            assert_eq!(joint.index(), position);
        }
    }

    #[test]
    fn puts_each_joint_at_the_middle_of_its_landmarks() {
        assert_eq!(
            Joint::LeftElbow.landmarks(),
            [
                Landmark::LeftShoulder,
                Landmark::LeftElbow,
                Landmark::LeftWrist
            ]
        );
        assert_eq!(
            Joint::RightKnee.landmarks(),
            [
                Landmark::RightHip,
                Landmark::RightKnee,
                Landmark::RightAnkle
            ]
        );
    }

    #[test]
    fn lists_each_limb_once_at_its_own_index() {
        for (position, limb) in Limb::ALL.iter().enumerate() {
            assert_eq!(limb.index(), position);
        }
    }

    #[test]
    fn orients_each_limb_away_from_the_torso() {
        assert_eq!(
            Limb::LeftUpperArm.landmarks(),
            [Landmark::LeftShoulder, Landmark::LeftElbow]
        );
        assert_eq!(
            Limb::RightShin.landmarks(),
            [Landmark::RightKnee, Landmark::RightAnkle]
        );
    }

    #[test]
    fn measures_every_joint_of_a_t_pose() {
        let angles = angles(&t_pose());
        for (joint, expected) in [
            (Joint::LeftShoulder, 90.0),
            (Joint::RightShoulder, 90.0),
            (Joint::LeftElbow, 180.0),
            (Joint::RightElbow, 180.0),
            (Joint::LeftHip, 180.0),
            (Joint::RightHip, 180.0),
            (Joint::LeftKnee, 180.0),
            (Joint::RightKnee, 180.0),
        ] {
            assert_known_degrees(angles.joint(joint), expected);
        }
    }

    #[test]
    fn orients_every_limb_of_a_t_pose() {
        let angles = angles(&t_pose());
        for (limb, expected) in [
            (Limb::LeftUpperArm, -90.0),
            (Limb::LeftForearm, -90.0),
            (Limb::RightUpperArm, 90.0),
            (Limb::RightForearm, 90.0),
            (Limb::LeftThigh, 0.0),
            (Limb::RightThigh, 0.0),
            (Limb::LeftShin, 0.0),
            (Limb::RightShin, 0.0),
        ] {
            assert_known_degrees(angles.limb_orientation(limb), expected);
        }
    }

    #[test]
    fn measures_a_right_angle_at_a_bent_elbow() {
        let pose = t_pose_moving(&[(Landmark::LeftWrist, 0.75, 0.15)]);
        let angles = angles(&pose);
        assert_known_degrees(angles.joint(Joint::LeftElbow), 90.0);
        assert_known_degrees(angles.limb_orientation(Limb::LeftForearm), 180.0);
        assert_known_degrees(angles.joint(Joint::RightElbow), 180.0);
    }

    #[test]
    fn measures_a_raised_knee() {
        let pose = t_pose_moving(&[
            (Landmark::LeftKnee, 0.80, 0.60),
            (Landmark::LeftAnkle, 0.80, 0.80),
        ]);
        let angles = angles(&pose);
        assert_known_degrees(angles.joint(Joint::LeftHip), 90.0);
        assert_known_degrees(angles.joint(Joint::LeftKnee), 90.0);
        assert_known_degrees(angles.limb_orientation(Limb::LeftThigh), -90.0);
        assert_known_degrees(angles.limb_orientation(Limb::LeftShin), 0.0);
    }

    #[test]
    fn knows_nothing_when_no_keypoint_was_detected() {
        let pose = Pose::from_fn(|_| Keypoint::new(Position::ORIGIN, Confidence::ZERO));
        let angles = JointAngles::from_pose(&pose, Confidence::ZERO);
        for joint in Joint::ALL {
            assert_eq!(angles.joint(joint), None, "{joint:?}");
        }
        for limb in Limb::ALL {
            assert_eq!(angles.limb_orientation(limb), None, "{limb:?}");
        }
    }

    #[test]
    fn knows_nothing_when_every_keypoint_is_below_the_threshold() {
        let pose = t_pose_with(|landmark| {
            let (x, y) = t_pose_position(landmark);
            Some((x, y, 0.2))
        });
        let angles = angles(&pose);
        assert!(
            Joint::ALL
                .iter()
                .all(|&joint| angles.joint(joint).is_none())
        );
        assert!(
            Limb::ALL
                .iter()
                .all(|&limb| angles.limb_orientation(limb).is_none())
        );
    }

    #[test]
    fn leaves_angles_needing_an_unreliable_wrist_unknown() {
        let pose = t_pose_with_confidence(&[(Landmark::LeftWrist, 0.1)]);
        let angles = angles(&pose);
        assert_eq!(angles.joint(Joint::LeftElbow), None);
        assert_eq!(angles.limb_orientation(Limb::LeftForearm), None);
        assert_known_degrees(angles.joint(Joint::LeftShoulder), 90.0);
        assert_known_degrees(angles.limb_orientation(Limb::LeftUpperArm), -90.0);
        assert_known_degrees(angles.joint(Joint::RightElbow), 180.0);
    }

    #[test]
    fn leaves_every_limb_orientation_unknown_without_the_whole_torso() {
        let pose = t_pose_with_confidence(&[(Landmark::LeftHip, 0.1)]);
        let angles = angles(&pose);
        for limb in Limb::ALL {
            assert_eq!(angles.limb_orientation(limb), None, "{limb:?}");
        }
        assert_eq!(angles.joint(Joint::LeftShoulder), None);
        assert_eq!(angles.joint(Joint::LeftHip), None);
        assert_eq!(angles.joint(Joint::LeftKnee), None);
        assert_known_degrees(angles.joint(Joint::LeftElbow), 180.0);
        assert_known_degrees(angles.joint(Joint::RightHip), 180.0);
    }

    #[test]
    fn ignores_unreliable_landmarks_no_angle_needs() {
        let pose = t_pose_with_confidence(&[
            (Landmark::Nose, 0.0),
            (Landmark::LeftEye, 0.0),
            (Landmark::RightEar, 0.0),
        ]);
        assert_eq!(angles(&pose), angles(&t_pose()));
    }

    #[test]
    fn trusts_keypoints_exactly_at_the_threshold() {
        let pose = t_pose_with_confidence(&[(Landmark::LeftWrist, 0.5)]);
        assert_known_degrees(angles(&pose).joint(Joint::LeftElbow), 180.0);
    }

    #[test]
    fn measures_zero_at_a_fully_folded_elbow() {
        let pose = t_pose_moving(&[(Landmark::LeftWrist, 0.65, 0.30)]);
        assert_known_degrees(angles(&pose).joint(Joint::LeftElbow), 0.0);
    }

    #[test]
    fn leaves_angles_on_a_zero_length_limb_unknown() {
        let pose = t_pose_moving(&[(Landmark::LeftWrist, 0.75, 0.30)]);
        let angles = angles(&pose);
        assert_eq!(angles.joint(Joint::LeftElbow), None);
        assert_eq!(angles.limb_orientation(Limb::LeftForearm), None);
        assert_known_degrees(angles.limb_orientation(Limb::LeftUpperArm), -90.0);
    }

    #[test]
    fn leaves_limb_orientations_unknown_on_a_zero_length_torso() {
        let pose = t_pose_moving(&[
            (Landmark::LeftHip, 0.60, 0.30),
            (Landmark::RightHip, 0.40, 0.30),
        ]);
        let angles = angles(&pose);
        assert!(
            Limb::ALL
                .iter()
                .all(|&limb| angles.limb_orientation(limb).is_none())
        );
        assert_known_degrees(angles.joint(Joint::LeftElbow), 180.0);
    }

    #[test]
    fn keeps_nearby_orientations_close_across_half_a_turn() {
        let tilted_right = t_pose_moving(&[(Landmark::LeftWrist, 0.76, 0.15)]);
        let tilted_left = t_pose_moving(&[(Landmark::LeftWrist, 0.74, 0.15)]);
        let right = angles(&tilted_right)
            .limb_orientation(Limb::LeftForearm)
            .unwrap();
        let left = angles(&tilted_left)
            .limb_orientation(Limb::LeftForearm)
            .unwrap();
        assert!(right.degrees() < -170.0 && left.degrees() > 170.0);
        assert!(right.difference(left).degrees().abs() < 10.0);
    }

    #[test]
    fn does_not_depend_on_body_size_or_place_in_the_frame() {
        let original = t_pose_moving(&[
            (Landmark::LeftWrist, 0.80, 0.20),
            (Landmark::RightKnee, 0.30, 0.75),
        ]);
        let moved_and_scaled = Pose::from_fn(|landmark| {
            let keypoint = original.keypoint(landmark);
            let (x, y) = (keypoint.position().x(), keypoint.position().y());
            Keypoint::new(
                position(2.0 * x + 3.0, 2.0 * y - 1.0),
                keypoint.confidence(),
            )
        });
        let (expected, actual) = (angles(&original), angles(&moved_and_scaled));
        for joint in Joint::ALL {
            let gap = actual
                .joint(joint)
                .unwrap()
                .difference(expected.joint(joint).unwrap());
            assert!(gap.degrees().abs() < 1e-3, "{joint:?}");
        }
        for limb in Limb::ALL {
            let gap = actual
                .limb_orientation(limb)
                .unwrap()
                .difference(expected.limb_orientation(limb).unwrap());
            assert!(gap.degrees().abs() < 1e-3, "{limb:?}");
        }
    }

    #[test]
    fn joint_angle_is_unsigned() {
        let vertex = position(0.5, 0.5);
        let right = position(0.6, 0.5);
        let down = position(0.5, 0.6);
        assert_known_degrees(joint_angle(right, vertex, down), 90.0);
        assert_known_degrees(joint_angle(down, vertex, right), 90.0);
    }

    #[test]
    fn joint_angle_is_unknown_when_an_end_meets_the_vertex() {
        let vertex = position(0.5, 0.5);
        assert_eq!(joint_angle(vertex, vertex, position(0.6, 0.5)), None);
        assert_eq!(joint_angle(position(0.6, 0.5), vertex, vertex), None);
    }

    #[test]
    fn torso_axis_points_from_shoulders_to_hips() {
        assert_known_degrees(torso_axis(&t_pose(), threshold()), 90.0);
    }

    #[test]
    fn torso_axis_follows_a_leaning_body() {
        let pose = t_pose_moving(&[
            (Landmark::LeftHip, 0.90, 0.60),
            (Landmark::RightHip, 0.70, 0.60),
        ]);
        assert_known_degrees(torso_axis(&pose, threshold()), 45.0);
    }

    #[test]
    fn torso_axis_is_unknown_without_a_reliable_shoulder() {
        let pose = t_pose_with_confidence(&[(Landmark::RightShoulder, 0.0)]);
        assert_eq!(torso_axis(&pose, threshold()), None);
    }

    #[test]
    fn mirrors_each_joint_to_the_other_side() {
        assert_eq!(Joint::LeftElbow.mirrored(), Joint::RightElbow);
        assert_eq!(Joint::RightKnee.mirrored(), Joint::LeftKnee);
        for joint in Joint::ALL {
            assert_ne!(joint.mirrored(), joint);
            assert_eq!(joint.mirrored().mirrored(), joint);
        }
    }

    #[test]
    fn mirrored_joints_sit_on_mirrored_landmarks() {
        for joint in Joint::ALL {
            assert_eq!(
                joint.mirrored().landmarks(),
                joint.landmarks().map(Landmark::mirrored)
            );
        }
    }

    #[test]
    fn mirrors_each_limb_to_the_other_side() {
        assert_eq!(Limb::LeftForearm.mirrored(), Limb::RightForearm);
        assert_eq!(Limb::RightThigh.mirrored(), Limb::LeftThigh);
        for limb in Limb::ALL {
            assert_ne!(limb.mirrored(), limb);
            assert_eq!(limb.mirrored().mirrored(), limb);
            assert_eq!(
                limb.mirrored().landmarks(),
                limb.landmarks().map(Landmark::mirrored)
            );
        }
    }

    #[test]
    fn mirroring_swaps_joint_angles_and_negates_limb_orientations() {
        let pose = t_pose_moving(&[(Landmark::LeftWrist, 0.90, 0.15)]);
        let mirrored = angles(&pose).mirrored();
        assert_known_degrees(mirrored.joint(Joint::RightElbow), 135.0);
        assert_known_degrees(mirrored.joint(Joint::LeftElbow), 180.0);
        assert_known_degrees(mirrored.limb_orientation(Limb::RightForearm), 135.0);
        assert_known_degrees(mirrored.limb_orientation(Limb::LeftForearm), -90.0);
        assert_known_degrees(mirrored.limb_orientation(Limb::RightUpperArm), 90.0);
    }

    #[test]
    fn mirroring_the_angles_matches_measuring_the_mirrored_pose() {
        let pose = t_pose_moving(&[
            (Landmark::LeftWrist, 0.90, 0.15),
            (Landmark::RightKnee, 0.30, 0.75),
            (Landmark::LeftHip, 0.65, 0.60),
        ]);
        let expected = angles(&pose.mirrored());
        let actual = angles(&pose).mirrored();
        for joint in Joint::ALL {
            let gap = actual
                .joint(joint)
                .unwrap()
                .difference(expected.joint(joint).unwrap());
            assert!(gap.degrees().abs() < 1e-3, "{joint:?}");
        }
        for limb in Limb::ALL {
            let gap = actual
                .limb_orientation(limb)
                .unwrap()
                .difference(expected.limb_orientation(limb).unwrap());
            assert!(gap.degrees().abs() < 1e-3, "{limb:?}");
        }
    }

    #[test]
    fn mirroring_moves_unknown_angles_to_the_other_side() {
        let pose = t_pose_with_confidence(&[(Landmark::LeftWrist, 0.1)]);
        let mirrored = angles(&pose).mirrored();
        assert_eq!(mirrored.joint(Joint::RightElbow), None);
        assert_eq!(mirrored.limb_orientation(Limb::RightForearm), None);
        assert_known_degrees(mirrored.joint(Joint::LeftElbow), 180.0);
    }

    #[test]
    fn mirroring_keeps_everything_unknown_when_nothing_is_known() {
        let pose = Pose::from_fn(|_| Keypoint::new(Position::ORIGIN, Confidence::ZERO));
        let angles = JointAngles::from_pose(&pose, Confidence::ZERO);
        assert_eq!(angles.mirrored(), angles);
    }

    #[test]
    fn mirroring_keeps_a_limb_pointing_straight_up_at_half_a_turn() {
        let pose = t_pose_moving(&[(Landmark::LeftWrist, 0.75, 0.15)]);
        let mirrored = angles(&pose).mirrored();
        assert_eq!(
            mirrored.limb_orientation(Limb::RightForearm),
            Some(Angle::STRAIGHT)
        );
    }

    #[test]
    fn mirroring_the_angles_twice_gives_them_back_exactly() {
        let pose = t_pose_moving(&[
            (Landmark::LeftWrist, 0.90, 0.15),
            (Landmark::RightKnee, 0.30, 0.75),
        ]);
        let angles = angles(&pose);
        assert_eq!(angles.mirrored().mirrored(), angles);
    }
}
