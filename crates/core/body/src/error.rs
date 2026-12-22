//! Errors raised when a body value object rejects its input.

use core::fmt;

/// Why a body value object could not be constructed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BodyError {
    /// A coordinate was NaN or infinite.
    NonFiniteCoordinate,
    /// A confidence was NaN or outside [0, 1].
    InvalidConfidence(f32),
    /// An angle was NaN or infinite.
    NonFiniteAngle,
}

impl fmt::Display for BodyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFiniteCoordinate => write!(f, "keypoint coordinates must be finite"),
            Self::InvalidConfidence(value) => {
                write!(f, "confidence must lie in [0, 1], got {value}")
            }
            Self::NonFiniteAngle => write!(f, "angles must be finite"),
        }
    }
}

impl std::error::Error for BodyError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_a_non_finite_coordinate() {
        assert_eq!(
            BodyError::NonFiniteCoordinate.to_string(),
            "keypoint coordinates must be finite"
        );
    }

    #[test]
    fn reports_the_rejected_confidence_value() {
        assert_eq!(
            BodyError::InvalidConfidence(1.5).to_string(),
            "confidence must lie in [0, 1], got 1.5"
        );
    }

    #[test]
    fn reports_a_nan_confidence_readably() {
        assert_eq!(
            BodyError::InvalidConfidence(f32::NAN).to_string(),
            "confidence must lie in [0, 1], got NaN"
        );
    }

    #[test]
    fn describes_a_non_finite_angle() {
        assert_eq!(
            BodyError::NonFiniteAngle.to_string(),
            "angles must be finite"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &BodyError::NonFiniteAngle;
        assert!(error.source().is_none());
    }
}
