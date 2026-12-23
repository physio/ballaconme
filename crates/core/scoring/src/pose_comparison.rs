//! Comparing a player's pose with the reference pose.

use body::{Angle, Confidence, Joint, JointAngles, Landmark, Limb, Pose};

use crate::{MismatchAngle, PoseSimilarity, SimilarityWeights};

/// Whether the reference is mirrored before comparing, because players copy it like a mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ReferenceMirroring {
    /// The players copy the reference as it is: its left side matches the players' left side.
    #[default]
    AsIs,
    /// The players copy the reference like a mirror: its left side matches the players'
    /// right side.
    Mirrored,
}

/// Measures the pose similarity between a reference pose and a player's pose.
///
/// The pose similarity is the mean match of the comparable angles, each weighted by its
/// similarity weight and, when comparing poses, by its angle confidence. Unknown angles are
/// left out. When no angle is comparable, or every comparable angle weighs zero, there is no
/// pose similarity (`None`): "cannot tell" is never reported as a score.
#[derive(Debug, Clone, PartialEq)]
pub struct PoseComparison {
    threshold: Confidence,
    weights: SimilarityWeights,
    mismatch_angle: MismatchAngle,
}

impl PoseComparison {
    /// Compares poses measured under the pose model's confidence threshold, with the default
    /// similarity weights and mismatch angle.
    #[must_use]
    pub fn new(threshold: Confidence) -> Self {
        Self {
            threshold,
            weights: SimilarityWeights::default(),
            mismatch_angle: MismatchAngle::default(),
        }
    }

    /// The same comparison with other similarity weights.
    #[must_use]
    pub fn with_weights(self, weights: SimilarityWeights) -> Self {
        Self { weights, ..self }
    }

    /// The same comparison with another mismatch angle.
    #[must_use]
    pub fn with_mismatch_angle(self, mismatch_angle: MismatchAngle) -> Self {
        Self {
            mismatch_angle,
            ..self
        }
    }

    /// The confidence threshold under which keypoints are not trusted when measuring poses.
    #[must_use]
    pub const fn threshold(&self) -> Confidence {
        self.threshold
    }

    /// How much each joint angle and limb orientation counts.
    #[must_use]
    pub const fn weights(&self) -> &SimilarityWeights {
        &self.weights
    }

    /// The angle gap at which two angles no longer match at all.
    #[must_use]
    pub const fn mismatch_angle(&self) -> MismatchAngle {
        self.mismatch_angle
    }

    /// The pose similarity between a reference pose and a player's pose, weighting each
    /// comparable angle by its similarity weight and by the lower of its two angle confidences.
    ///
    /// Returns `None` when no angle is comparable, for instance when the player was not
    /// detected, or when every comparable angle weighs zero.
    #[must_use]
    pub fn compare_poses(
        &self,
        reference: &Pose,
        player: &Pose,
        mirroring: ReferenceMirroring,
    ) -> Option<PoseSimilarity> {
        let mirrored;
        let reference = match mirroring {
            ReferenceMirroring::AsIs => reference,
            ReferenceMirroring::Mirrored => {
                mirrored = reference.mirrored();
                &mirrored
            }
        };
        self.similarity(
            &JointAngles::from_pose(reference, self.threshold),
            &JointAngles::from_pose(player, self.threshold),
            |measure| angle_confidence(reference, measure).min(angle_confidence(player, measure)),
        )
    }

    /// The pose similarity between the reference's joint angles and a player's, weighting
    /// each comparable angle by its similarity weight only: joint angles carry no confidence.
    ///
    /// Returns `None` when no angle is comparable, or when every comparable angle weighs zero.
    #[must_use]
    pub fn compare_angles(
        &self,
        reference: &JointAngles,
        player: &JointAngles,
        mirroring: ReferenceMirroring,
    ) -> Option<PoseSimilarity> {
        match mirroring {
            ReferenceMirroring::AsIs => self.similarity(reference, player, |_| 1.0),
            ReferenceMirroring::Mirrored => self.similarity(&reference.mirrored(), player, |_| 1.0),
        }
    }

    /// The weighted mean match of the comparable angles, or `None` when their weights add up
    /// to zero.
    fn similarity(
        &self,
        reference: &JointAngles,
        player: &JointAngles,
        confidence: impl Fn(Measure) -> f32,
    ) -> Option<PoseSimilarity> {
        let (mut matched, mut total) = (0.0_f32, 0.0_f32);
        for measure in Measure::all() {
            let (Some(expected), Some(actual)) = (measure.angle(reference), measure.angle(player))
            else {
                continue;
            };
            let weight = measure.weight(&self.weights) * confidence(measure);
            matched += weight * self.mismatch_angle.match_between(expected, actual);
            total += weight;
        }
        if total > 0.0 {
            PoseSimilarity::new((matched / total).clamp(0.0, 1.0)).ok()
        } else {
            None
        }
    }
}

/// The landmarks that define the torso axis, needed by every limb orientation.
const TORSO: [Landmark; 4] = [
    Landmark::LeftShoulder,
    Landmark::RightShoulder,
    Landmark::LeftHip,
    Landmark::RightHip,
];

/// One angle of the joint angles: a joint angle or a limb orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    Joint(Joint),
    Limb(Limb),
}

impl Measure {
    /// Every joint angle, then every limb orientation.
    fn all() -> impl Iterator<Item = Self> {
        Joint::ALL
            .into_iter()
            .map(Self::Joint)
            .chain(Limb::ALL.into_iter().map(Self::Limb))
    }

    fn angle(self, angles: &JointAngles) -> Option<Angle> {
        match self {
            Self::Joint(joint) => angles.joint(joint),
            Self::Limb(limb) => angles.limb_orientation(limb),
        }
    }

    fn weight(self, weights: &SimilarityWeights) -> f32 {
        match self {
            Self::Joint(joint) => weights.joint(joint),
            Self::Limb(limb) => weights.limb(limb),
        }
    }
}

/// The angle confidence of a measure in a pose: the lowest confidence among the keypoints it
/// needs, the torso's included for a limb orientation.
fn angle_confidence(pose: &Pose, measure: Measure) -> f32 {
    let lowest = |landmarks: &[Landmark]| {
        landmarks
            .iter()
            .map(|&landmark| pose.keypoint(landmark).confidence().value())
            .fold(1.0_f32, f32::min)
    };
    match measure {
        Measure::Joint(joint) => lowest(&joint.landmarks()),
        Measure::Limb(limb) => lowest(&limb.landmarks()).min(lowest(&TORSO)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        arms_up, left_arm_up, opposite_of_arms_up, right_arm_up, scaled_and_moved, t_pose,
        t_pose_moving, threshold, undetected_pose, with_confidence, with_uniform_confidence,
    };

    const TOLERANCE: f32 = 1e-4;

    fn comparison() -> PoseComparison {
        PoseComparison::new(threshold())
    }

    fn compare(reference: &Pose, player: &Pose) -> Option<PoseSimilarity> {
        comparison().compare_poses(reference, player, ReferenceMirroring::AsIs)
    }

    fn value(similarity: Option<PoseSimilarity>) -> f32 {
        similarity.expect("the poses should be comparable").value()
    }

    fn angles(pose: &Pose) -> JointAngles {
        JointAngles::from_pose(pose, threshold())
    }

    /// The left forearm pointing straight down instead of out to the side.
    fn left_forearm_down() -> Pose {
        t_pose_moving(&[(Landmark::LeftWrist, 0.75, 0.45)])
    }

    #[test]
    fn identical_poses_match_perfectly() {
        for pose in [t_pose(), arms_up(), opposite_of_arms_up()] {
            assert_eq!(compare(&pose, &pose), Some(PoseSimilarity::PERFECT));
        }
    }

    #[test]
    fn opposite_poses_do_not_match() {
        let similarity = value(compare(&arms_up(), &opposite_of_arms_up()));
        assert!(similarity < 1e-3, "{similarity}");
    }

    #[test]
    fn a_partly_different_pose_matches_partly() {
        let similarity = value(compare(&t_pose(), &arms_up()));
        assert!(similarity > 0.1 && similarity < 0.9, "{similarity}");
    }

    #[test]
    fn a_closer_pose_matches_more() {
        let reference = t_pose();
        let slightly_off = t_pose_moving(&[(Landmark::LeftWrist, 0.89, 0.27)]);
        let far_off = left_forearm_down();
        assert!(value(compare(&reference, &slightly_off)) > value(compare(&reference, &far_off)));
    }

    #[test]
    fn similarity_does_not_depend_on_which_pose_is_the_reference() {
        let (a, b) = (t_pose(), left_forearm_down());
        assert!((value(compare(&a, &b)) - value(compare(&b, &a))).abs() < TOLERANCE);
    }

    #[test]
    fn has_no_similarity_when_the_player_was_not_detected() {
        assert_eq!(compare(&t_pose(), &undetected_pose()), None);
    }

    #[test]
    fn has_no_similarity_when_the_reference_was_not_detected() {
        assert_eq!(compare(&undetected_pose(), &t_pose()), None);
    }

    #[test]
    fn has_no_similarity_when_every_keypoint_is_below_the_threshold() {
        let faint = with_uniform_confidence(&t_pose(), 0.49);
        assert_eq!(compare(&t_pose(), &faint), None);
    }

    #[test]
    fn has_no_similarity_when_the_known_angles_do_not_overlap() {
        // Without the hips, no limb orientation and no shoulder, hip or knee angle is known:
        // only the elbows are. The reference shows only its left elbow, the player only the right.
        let hidden = |pose: &Pose, wrist| {
            with_confidence(
                pose,
                &[
                    (Landmark::LeftHip, 0.0),
                    (Landmark::RightHip, 0.0),
                    (wrist, 0.0),
                ],
            )
        };
        let reference = hidden(&t_pose(), Landmark::RightWrist);
        let player = hidden(&t_pose(), Landmark::LeftWrist);
        assert!(angles(&reference).joint(Joint::LeftElbow).is_some());
        assert!(angles(&player).joint(Joint::RightElbow).is_some());
        assert_eq!(compare(&reference, &player), None);
    }

    #[test]
    fn has_no_similarity_when_every_comparable_angle_weighs_zero() {
        let legs_only = SimilarityWeights::from_fn(
            |joint| {
                f32::from(u8::from(matches!(
                    joint,
                    Joint::LeftKnee | Joint::RightKnee
                )))
            },
            |_| 0.0,
        )
        .unwrap();
        let comparison = comparison().with_weights(legs_only);
        let player = with_confidence(
            &t_pose(),
            &[(Landmark::LeftAnkle, 0.0), (Landmark::RightAnkle, 0.0)],
        );
        assert_eq!(
            comparison.compare_poses(&t_pose(), &player, ReferenceMirroring::AsIs),
            None
        );
    }

    #[test]
    fn does_not_depend_on_body_size_or_place_in_the_frame() {
        let reference = left_forearm_down();
        let player = arms_up();
        let expected = value(compare(&reference, &player));
        for (scale, dx, dy) in [(2.0, 3.0, -1.0), (0.25, 0.1, 0.4), (1.0, -0.5, 0.0)] {
            let moved = scaled_and_moved(&player, scale, dx, dy);
            assert!(
                (value(compare(&reference, &moved)) - expected).abs() < TOLERANCE,
                "{scale} {dx} {dy}"
            );
            let moved_identical = scaled_and_moved(&reference, scale, dx, dy);
            assert!((value(compare(&reference, &moved_identical)) - 1.0).abs() < TOLERANCE);
        }
    }

    #[test]
    fn compares_only_the_arm_the_player_shows() {
        let reference = arms_up();
        let hide_right_arm = |pose: &Pose| {
            with_confidence(
                pose,
                &[(Landmark::RightElbow, 0.0), (Landmark::RightWrist, 0.0)],
            )
        };
        let matching_left_arm = hide_right_arm(&arms_up());
        assert!((value(compare(&reference, &matching_left_arm)) - 1.0).abs() < TOLERANCE);

        let wrong_left_arm = hide_right_arm(&right_arm_up());
        let similarity = value(compare(&reference, &wrong_left_arm));
        assert!(similarity < 1.0 - TOLERANCE, "{similarity}");
    }

    #[test]
    fn ignores_angles_unknown_in_the_reference() {
        let reference = with_confidence(&arms_up(), &[(Landmark::LeftWrist, 0.0)]);
        let player = t_pose_moving(&[
            (Landmark::LeftElbow, 0.60, 0.15),
            (Landmark::RightElbow, 0.40, 0.15),
            (Landmark::RightWrist, 0.40, 0.00),
        ]);
        assert!((value(compare(&reference, &player)) - 1.0).abs() < TOLERANCE);
    }

    #[test]
    fn angles_near_half_a_turn_stay_close() {
        // The left forearm points almost straight up, just right of vertical in the reference
        // and just left of it for the player: its orientations are near 176° and −176°.
        let reference = t_pose_moving(&[(Landmark::LeftWrist, 0.76, 0.15)]);
        let player = t_pose_moving(&[(Landmark::LeftWrist, 0.74, 0.15)]);
        let (expected, actual) = (
            angles(&reference)
                .limb_orientation(Limb::LeftForearm)
                .unwrap(),
            angles(&player).limb_orientation(Limb::LeftForearm).unwrap(),
        );
        assert!(expected.degrees() < -170.0 && actual.degrees() > 170.0);
        let similarity = value(compare(&reference, &player));
        assert!(similarity > 0.98, "{similarity}");
    }

    #[test]
    fn a_limb_pointing_straight_up_matches_itself() {
        let pose = t_pose_moving(&[(Landmark::LeftWrist, 0.75, 0.15)]);
        assert_eq!(
            angles(&pose).limb_orientation(Limb::LeftForearm),
            Some(Angle::STRAIGHT)
        );
        assert_eq!(compare(&pose, &pose), Some(PoseSimilarity::PERFECT));
    }

    #[test]
    fn mirrors_the_reference_when_asked() {
        let (reference, player) = (left_arm_up(), right_arm_up());
        let as_is = comparison().compare_poses(&reference, &player, ReferenceMirroring::AsIs);
        let mirrored =
            comparison().compare_poses(&reference, &player, ReferenceMirroring::Mirrored);
        assert!(value(as_is) < 0.9, "{as_is:?}");
        assert!((value(mirrored) - 1.0).abs() < TOLERANCE, "{mirrored:?}");
    }

    #[test]
    fn mirroring_a_symmetric_reference_changes_nothing() {
        let (reference, player) = (arms_up(), left_forearm_down());
        let as_is =
            value(comparison().compare_poses(&reference, &player, ReferenceMirroring::AsIs));
        let mirrored =
            value(comparison().compare_poses(&reference, &player, ReferenceMirroring::Mirrored));
        assert!((as_is - mirrored).abs() < TOLERANCE);
    }

    #[test]
    fn mirroring_does_not_invent_comparable_angles() {
        let player = undetected_pose();
        assert_eq!(
            comparison().compare_poses(&t_pose(), &player, ReferenceMirroring::Mirrored),
            None
        );
    }

    #[test]
    fn a_less_confident_mismatch_counts_less() {
        let reference = t_pose();
        let sure = left_forearm_down();
        let unsure = with_confidence(&sure, &[(Landmark::LeftWrist, 0.6)]);
        assert!(value(compare(&reference, &unsure)) > value(compare(&reference, &sure)));
    }

    #[test]
    fn the_reference_confidence_counts_too() {
        let player = left_forearm_down();
        let sure = t_pose();
        let unsure = with_confidence(&sure, &[(Landmark::LeftWrist, 0.6)]);
        assert!(value(compare(&unsure, &player)) > value(compare(&sure, &player)));
    }

    #[test]
    fn an_unreliable_mismatch_does_not_count_at_all() {
        let player = with_confidence(&left_forearm_down(), &[(Landmark::LeftWrist, 0.4)]);
        assert!((value(compare(&t_pose(), &player)) - 1.0).abs() < TOLERANCE);
    }

    #[test]
    fn uniform_confidence_does_not_change_the_similarity() {
        let (reference, player) = (t_pose(), left_forearm_down());
        let expected = value(compare(&reference, &player));
        let faint = |pose: &Pose| with_uniform_confidence(pose, 0.5);
        let actual = value(compare(&faint(&reference), &faint(&player)));
        assert!((actual - expected).abs() < TOLERANCE);
    }

    #[test]
    fn weights_decide_what_counts() {
        let legs_only = SimilarityWeights::from_fn(
            |joint| {
                f32::from(u8::from(matches!(
                    joint,
                    Joint::LeftKnee | Joint::RightKnee
                )))
            },
            |limb| f32::from(u8::from(matches!(limb, Limb::LeftShin | Limb::RightShin))),
        )
        .unwrap();
        let comparison = comparison().with_weights(legs_only);
        let similarity = comparison.compare_poses(&t_pose(), &arms_up(), ReferenceMirroring::AsIs);
        assert_eq!(similarity, Some(PoseSimilarity::PERFECT));
    }

    #[test]
    fn a_wider_mismatch_angle_is_more_forgiving() {
        let (reference, player) = (t_pose(), left_forearm_down());
        let strict = value(compare(&reference, &player));
        let forgiving = value(
            comparison()
                .with_mismatch_angle(MismatchAngle::MAX)
                .compare_poses(&reference, &player, ReferenceMirroring::AsIs),
        );
        assert!(forgiving > strict, "{forgiving} {strict}");
    }

    #[test]
    fn keeps_its_settings() {
        let weights = SimilarityWeights::from_fn(|_| 2.0, |_| 3.0).unwrap();
        let comparison = comparison()
            .with_weights(weights.clone())
            .with_mismatch_angle(MismatchAngle::MAX);
        assert_eq!(comparison.threshold(), threshold());
        assert_eq!(comparison.weights(), &weights);
        assert_eq!(comparison.mismatch_angle(), MismatchAngle::MAX);
    }

    #[test]
    fn uses_the_default_settings_unless_told_otherwise() {
        let comparison = comparison();
        assert_eq!(comparison.weights(), &SimilarityWeights::default());
        assert_eq!(comparison.mismatch_angle(), MismatchAngle::default());
    }

    #[test]
    fn compares_joint_angles_like_poses_at_uniform_confidence() {
        let (reference, player) = (left_arm_up(), left_forearm_down());
        for mirroring in [ReferenceMirroring::AsIs, ReferenceMirroring::Mirrored] {
            let from_poses = value(comparison().compare_poses(&reference, &player, mirroring));
            let from_angles = value(comparison().compare_angles(
                &angles(&reference),
                &angles(&player),
                mirroring,
            ));
            assert!(
                (from_poses - from_angles).abs() < TOLERANCE,
                "{mirroring:?}"
            );
        }
    }

    #[test]
    fn compares_identical_joint_angles_perfectly() {
        let angles = angles(&arms_up());
        assert_eq!(
            comparison().compare_angles(&angles, &angles, ReferenceMirroring::AsIs),
            Some(PoseSimilarity::PERFECT)
        );
    }

    #[test]
    fn mirrors_reference_joint_angles_when_asked() {
        let (reference, player) = (angles(&left_arm_up()), angles(&right_arm_up()));
        let mirrored =
            comparison().compare_angles(&reference, &player, ReferenceMirroring::Mirrored);
        assert!((value(mirrored) - 1.0).abs() < TOLERANCE, "{mirrored:?}");
    }

    #[test]
    fn has_no_similarity_between_unknown_joint_angles() {
        let unknown = angles(&undetected_pose());
        assert_eq!(
            comparison().compare_angles(&angles(&t_pose()), &unknown, ReferenceMirroring::AsIs),
            None
        );
    }

    #[test]
    fn similarity_always_lies_in_the_unit_interval() {
        let poses = [
            t_pose(),
            arms_up(),
            left_arm_up(),
            right_arm_up(),
            opposite_of_arms_up(),
            left_forearm_down(),
        ];
        for reference in &poses {
            for player in &poses {
                for mirroring in [ReferenceMirroring::AsIs, ReferenceMirroring::Mirrored] {
                    let similarity =
                        value(comparison().compare_poses(reference, player, mirroring));
                    assert!((0.0..=1.0).contains(&similarity));
                }
            }
        }
    }

    #[test]
    fn does_not_mirror_by_default() {
        assert_eq!(ReferenceMirroring::default(), ReferenceMirroring::AsIs);
    }

    #[test]
    fn lists_every_joint_angle_and_limb_orientation_once() {
        let measures: Vec<Measure> = Measure::all().collect();
        assert_eq!(measures.len(), Joint::COUNT + Limb::COUNT);
        for (index, measure) in measures.iter().enumerate() {
            assert!(!measures[index + 1..].contains(measure), "{measure:?}");
        }
    }

    #[test]
    fn a_joint_angle_is_as_confident_as_its_weakest_keypoint() {
        let pose = with_confidence(&t_pose(), &[(Landmark::LeftWrist, 0.6)]);
        let elbow = angle_confidence(&pose, Measure::Joint(Joint::LeftElbow));
        let shoulder = angle_confidence(&pose, Measure::Joint(Joint::LeftShoulder));
        assert!((elbow - 0.6).abs() < TOLERANCE);
        assert!((shoulder - 0.9).abs() < TOLERANCE);
    }

    #[test]
    fn a_limb_orientation_is_only_as_confident_as_the_torso() {
        let pose = with_confidence(&t_pose(), &[(Landmark::RightHip, 0.55)]);
        let forearm = angle_confidence(&pose, Measure::Limb(Limb::LeftForearm));
        let elbow = angle_confidence(&pose, Measure::Joint(Joint::LeftElbow));
        assert!((forearm - 0.55).abs() < TOLERANCE);
        assert!((elbow - 0.9).abs() < TOLERANCE);
    }

    #[test]
    fn an_undetected_keypoint_gives_zero_confidence() {
        let pose = undetected_pose();
        assert!(angle_confidence(&pose, Measure::Limb(Limb::RightShin)).abs() < f32::EPSILON);
    }
}
