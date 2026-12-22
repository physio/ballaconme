//! How sure the pose model is about a keypoint.

use crate::BodyError;

/// The pose model's confidence in a keypoint, in [0, 1].
///
/// Confidence values are only comparable between keypoints produced by the same pose model
/// (see ADR 0002), so a confidence threshold always belongs to one model.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Confidence(f32);

impl Confidence {
    /// No confidence at all: the keypoint was not detected.
    pub const ZERO: Self = Self(0.0);
    /// Full confidence.
    pub const FULL: Self = Self(1.0);

    /// Creates a confidence from a value in [0, 1].
    ///
    /// # Errors
    ///
    /// Returns [`BodyError::InvalidConfidence`] when the value is NaN or outside [0, 1].
    pub fn new(value: f32) -> Result<Self, BodyError> {
        if (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(BodyError::InvalidConfidence(value))
        }
    }

    /// The confidence as a number in [0, 1].
    #[must_use]
    pub const fn value(self) -> f32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_typical_confidence() {
        let confidence = Confidence::new(0.8).unwrap();
        assert!((confidence.value() - 0.8).abs() < f32::EPSILON);
    }

    #[test]
    fn accepts_both_bounds() {
        assert_eq!(Confidence::new(0.0), Ok(Confidence::ZERO));
        assert_eq!(Confidence::new(1.0), Ok(Confidence::FULL));
    }

    #[test]
    fn treats_negative_zero_as_zero() {
        assert_eq!(Confidence::new(-0.0), Ok(Confidence::ZERO));
    }

    #[test]
    fn rejects_values_outside_the_unit_interval() {
        assert_eq!(
            Confidence::new(-0.01),
            Err(BodyError::InvalidConfidence(-0.01))
        );
        assert_eq!(
            Confidence::new(1.0001),
            Err(BodyError::InvalidConfidence(1.0001))
        );
    }

    #[test]
    fn rejects_nan_and_infinities() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(matches!(
                Confidence::new(value),
                Err(BodyError::InvalidConfidence(_))
            ));
        }
    }

    #[test]
    fn orders_confidences_by_value() {
        let low = Confidence::new(0.3).unwrap();
        let high = Confidence::new(0.7).unwrap();
        assert!(low < high);
        assert!(Confidence::ZERO < low);
        assert!(high < Confidence::FULL);
    }
}
