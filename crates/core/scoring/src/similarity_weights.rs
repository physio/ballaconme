//! How much each joint angle and limb orientation counts in a pose similarity.

use core::fmt;

use body::{Joint, Limb};

/// How much each joint angle and limb orientation counts in a pose similarity.
///
/// Every weight is finite and not negative, and at least one is positive, so that some angle
/// can always count. A zero weight leaves its angle out of the comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct SimilarityWeights {
    joints: [f32; Joint::COUNT],
    limbs: [f32; Limb::COUNT],
}

impl SimilarityWeights {
    /// Creates similarity weights from the weight of each joint angle and each limb orientation.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidSimilarityWeights::InvalidWeight`] when a weight is NaN, infinite or
    /// negative, and [`InvalidSimilarityWeights::AllZero`] when every weight is zero.
    pub fn from_fn(
        mut joint_weight: impl FnMut(Joint) -> f32,
        mut limb_weight: impl FnMut(Limb) -> f32,
    ) -> Result<Self, InvalidSimilarityWeights> {
        let joints = Joint::ALL.map(&mut joint_weight);
        let limbs = Limb::ALL.map(&mut limb_weight);
        if let Some(&weight) = joints.iter().chain(&limbs).find(|w| !is_valid_weight(**w)) {
            return Err(InvalidSimilarityWeights::InvalidWeight(weight));
        }
        if joints.iter().chain(&limbs).all(|&weight| weight <= 0.0) {
            return Err(InvalidSimilarityWeights::AllZero);
        }
        Ok(Self { joints, limbs })
    }

    /// The weight of a joint angle.
    #[must_use]
    pub const fn joint(&self, joint: Joint) -> f32 {
        self.joints[joint_slot(joint)]
    }

    /// The weight of a limb orientation.
    #[must_use]
    pub const fn limb(&self, limb: Limb) -> f32 {
        self.limbs[limb_slot(limb)]
    }
}

impl Default for SimilarityWeights {
    /// Limb orientations count most, because they say where the arms and legs point, which is
    /// what a dance move shows; arms count more than legs. Elbow and knee angles say how much a
    /// limb is bent. Shoulder and hip angles are measured against the torso and repeat much of
    /// what the upper arm and thigh orientations say, so they count least.
    fn default() -> Self {
        Self {
            joints: Joint::ALL.map(|joint| match joint {
                Joint::LeftElbow | Joint::RightElbow => 1.0,
                Joint::LeftKnee | Joint::RightKnee => 0.75,
                Joint::LeftShoulder | Joint::RightShoulder | Joint::LeftHip | Joint::RightHip => {
                    0.5
                }
            }),
            limbs: Limb::ALL.map(|limb| match limb {
                Limb::LeftUpperArm
                | Limb::RightUpperArm
                | Limb::LeftForearm
                | Limb::RightForearm => 2.0,
                Limb::LeftThigh | Limb::RightThigh | Limb::LeftShin | Limb::RightShin => 1.5,
            }),
        }
    }
}

/// Similarity weights could not be created.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InvalidSimilarityWeights {
    /// A weight was NaN, infinite or negative. Holds the rejected weight.
    InvalidWeight(f32),
    /// Every weight was zero, so no angle could ever count.
    AllZero,
}

impl fmt::Display for InvalidSimilarityWeights {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWeight(weight) => {
                write!(
                    f,
                    "a similarity weight must be finite and not negative, got {weight}"
                )
            }
            Self::AllZero => write!(f, "at least one similarity weight must be positive"),
        }
    }
}

impl std::error::Error for InvalidSimilarityWeights {}

fn is_valid_weight(weight: f32) -> bool {
    weight.is_finite() && weight >= 0.0
}

/// The position of a joint in [`Joint::ALL`].
const fn joint_slot(joint: Joint) -> usize {
    joint as usize
}

/// The position of a limb in [`Limb::ALL`].
const fn limb_slot(limb: Limb) -> usize {
    limb as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uniform(weight: f32) -> Result<SimilarityWeights, InvalidSimilarityWeights> {
        SimilarityWeights::from_fn(|_| weight, |_| weight)
    }

    #[test]
    fn keeps_each_weight_where_it_was_given() {
        let weights = SimilarityWeights::from_fn(
            |joint| if joint == Joint::RightKnee { 3.0 } else { 1.0 },
            |limb| if limb == Limb::LeftForearm { 0.25 } else { 1.0 },
        )
        .unwrap();
        assert!((weights.joint(Joint::RightKnee) - 3.0).abs() < f32::EPSILON);
        assert!((weights.joint(Joint::LeftKnee) - 1.0).abs() < f32::EPSILON);
        assert!((weights.limb(Limb::LeftForearm) - 0.25).abs() < f32::EPSILON);
        assert!((weights.limb(Limb::RightForearm) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn slots_follow_the_order_of_all_joints_and_limbs() {
        for (position, joint) in Joint::ALL.into_iter().enumerate() {
            assert_eq!(joint_slot(joint), position, "{joint:?}");
        }
        for (position, limb) in Limb::ALL.into_iter().enumerate() {
            assert_eq!(limb_slot(limb), position, "{limb:?}");
        }
    }

    #[test]
    fn accepts_zero_weights_when_one_is_positive() {
        let weights =
            SimilarityWeights::from_fn(|_| 0.0, |limb| f32::from(u8::from(limb == Limb::LeftShin)))
                .unwrap();
        assert!(weights.joint(Joint::LeftElbow).abs() < f32::EPSILON);
        assert!((weights.limb(Limb::LeftShin) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn accepts_tiny_and_huge_finite_weights() {
        assert!(uniform(f32::MIN_POSITIVE).is_ok());
        assert!(uniform(f32::MAX).is_ok());
    }

    #[test]
    fn rejects_negative_and_non_finite_weights() {
        for weight in [-0.001, -1.0, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(
                uniform(weight),
                Err(InvalidSimilarityWeights::InvalidWeight(weight)),
                "{weight}"
            );
        }
    }

    #[test]
    fn rejects_a_nan_weight_even_among_valid_ones() {
        let result = SimilarityWeights::from_fn(
            |_| 1.0,
            |limb| {
                if limb == Limb::RightShin {
                    f32::NAN
                } else {
                    1.0
                }
            },
        );
        assert!(matches!(
            result,
            Err(InvalidSimilarityWeights::InvalidWeight(weight)) if weight.is_nan()
        ));
    }

    #[test]
    fn rejects_weights_that_are_all_zero() {
        assert_eq!(uniform(0.0), Err(InvalidSimilarityWeights::AllZero));
        assert_eq!(uniform(-0.0), Err(InvalidSimilarityWeights::AllZero));
    }

    #[test]
    fn default_weights_are_valid() {
        let default = SimilarityWeights::default();
        let rebuilt =
            SimilarityWeights::from_fn(|joint| default.joint(joint), |limb| default.limb(limb));
        assert_eq!(rebuilt, Ok(default));
    }

    #[test]
    fn default_weights_count_limbs_more_than_the_torso() {
        let weights = SimilarityWeights::default();
        let torso = [
            Joint::LeftShoulder,
            Joint::RightShoulder,
            Joint::LeftHip,
            Joint::RightHip,
        ];
        for torso_joint in torso {
            for limb in Limb::ALL {
                assert!(weights.limb(limb) > weights.joint(torso_joint));
            }
            assert!(weights.joint(Joint::LeftElbow) > weights.joint(torso_joint));
            assert!(weights.joint(Joint::LeftKnee) > weights.joint(torso_joint));
        }
    }

    #[test]
    fn default_weights_count_arms_more_than_legs() {
        let weights = SimilarityWeights::default();
        assert!(weights.limb(Limb::LeftForearm) > weights.limb(Limb::LeftShin));
        assert!(weights.limb(Limb::RightUpperArm) > weights.limb(Limb::RightThigh));
        assert!(weights.joint(Joint::LeftElbow) > weights.joint(Joint::LeftKnee));
    }

    #[test]
    fn default_weights_treat_both_sides_alike() {
        let weights = SimilarityWeights::default();
        for joint in Joint::ALL {
            assert!((weights.joint(joint) - weights.joint(joint.mirrored())).abs() < f32::EPSILON);
        }
        for limb in Limb::ALL {
            assert!((weights.limb(limb) - weights.limb(limb.mirrored())).abs() < f32::EPSILON);
        }
    }

    #[test]
    fn explains_why_weights_are_invalid() {
        assert_eq!(
            InvalidSimilarityWeights::InvalidWeight(-2.0).to_string(),
            "a similarity weight must be finite and not negative, got -2"
        );
        assert_eq!(
            InvalidSimilarityWeights::AllZero.to_string(),
            "at least one similarity weight must be positive"
        );
    }
}
