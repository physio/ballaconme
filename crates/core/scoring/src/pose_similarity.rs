//! How closely a player's pose matches the reference pose.

use core::fmt;

/// A score in [0, 1] comparing a player's joint angles with the reference ones: 1 is a perfect
/// match, 0 no match at all.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct PoseSimilarity(f32);

impl PoseSimilarity {
    /// No similarity at all.
    pub const NONE: Self = Self(0.0);
    /// A perfect match.
    pub const PERFECT: Self = Self(1.0);

    /// Creates a pose similarity from a value in [0, 1].
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPoseSimilarity`] when the value is NaN or outside [0, 1].
    pub fn new(value: f32) -> Result<Self, InvalidPoseSimilarity> {
        if (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidPoseSimilarity(value))
        }
    }

    /// The similarity as a number in [0, 1].
    #[must_use]
    pub const fn value(self) -> f32 {
        self.0
    }
}

/// A pose similarity was NaN or outside [0, 1]. Holds the rejected value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidPoseSimilarity(pub f32);

impl fmt::Display for InvalidPoseSimilarity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "pose similarity must lie in [0, 1], got {}", self.0)
    }
}

impl std::error::Error for InvalidPoseSimilarity {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_typical_similarity() {
        let similarity = PoseSimilarity::new(0.75).unwrap();
        assert!((similarity.value() - 0.75).abs() < f32::EPSILON);
    }

    #[test]
    fn accepts_both_bounds() {
        assert_eq!(PoseSimilarity::new(0.0), Ok(PoseSimilarity::NONE));
        assert_eq!(PoseSimilarity::new(1.0), Ok(PoseSimilarity::PERFECT));
    }

    #[test]
    fn rejects_values_outside_the_unit_interval() {
        for value in [-0.001, 1.001, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(
                PoseSimilarity::new(value).is_err(),
                "{value} should be rejected"
            );
        }
    }

    #[test]
    fn orders_similarities_by_value() {
        assert!(PoseSimilarity::NONE < PoseSimilarity::new(0.5).unwrap());
        assert!(PoseSimilarity::new(0.5).unwrap() < PoseSimilarity::PERFECT);
    }

    #[test]
    fn reports_the_rejected_value() {
        assert_eq!(
            InvalidPoseSimilarity(1.5).to_string(),
            "pose similarity must lie in [0, 1], got 1.5"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &InvalidPoseSimilarity(f32::NAN);
        assert!(error.source().is_none());
    }
}
