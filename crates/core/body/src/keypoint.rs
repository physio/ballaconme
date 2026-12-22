//! A landmark's position and the pose model's confidence in it.

use crate::{BodyError, Confidence, Position};

/// A landmark's position in normalized image coordinates, with the pose model's confidence.
///
/// The landmark itself is given by the keypoint's place in a [`Pose`](crate::Pose).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keypoint {
    position: Position,
    confidence: Confidence,
}

impl Keypoint {
    /// Creates a keypoint from validated parts.
    #[must_use]
    pub const fn new(position: Position, confidence: Confidence) -> Self {
        Self {
            position,
            confidence,
        }
    }

    /// Creates a keypoint from raw numbers, as a pose model reports them.
    ///
    /// # Errors
    ///
    /// Returns [`BodyError::NonFiniteCoordinate`] when a coordinate is NaN or infinite, and
    /// [`BodyError::InvalidConfidence`] when the confidence is NaN or outside [0, 1].
    pub fn from_raw(x: f32, y: f32, confidence: f32) -> Result<Self, BodyError> {
        Ok(Self::new(
            Position::new(x, y)?,
            Confidence::new(confidence)?,
        ))
    }

    /// Where the landmark lies.
    #[must_use]
    pub const fn position(self) -> Position {
        self.position
    }

    /// How sure the pose model is about the position.
    #[must_use]
    pub const fn confidence(self) -> Confidence {
        self.confidence
    }

    /// Whether the keypoint can be trusted under a confidence threshold.
    ///
    /// A keypoint is reliable when its confidence is positive and reaches the threshold.
    /// A keypoint with zero confidence is never reliable, whatever the threshold.
    #[must_use]
    pub fn is_reliable(self, threshold: Confidence) -> bool {
        self.confidence > Confidence::ZERO && self.confidence >= threshold
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn confidence(value: f32) -> Confidence {
        Confidence::new(value).unwrap()
    }

    #[test]
    fn keeps_its_position_and_confidence() {
        let position = Position::new(0.5, 0.25).unwrap();
        let keypoint = Keypoint::new(position, confidence(0.9));
        assert_eq!(keypoint.position(), position);
        assert_eq!(keypoint.confidence(), confidence(0.9));
    }

    #[test]
    fn builds_from_raw_model_output() {
        let keypoint = Keypoint::from_raw(0.5, 0.25, 0.9).unwrap();
        assert_eq!(keypoint.position(), Position::new(0.5, 0.25).unwrap());
        assert_eq!(keypoint.confidence(), confidence(0.9));
    }

    #[test]
    fn rejects_raw_output_with_a_non_finite_coordinate() {
        assert_eq!(
            Keypoint::from_raw(f32::NAN, 0.25, 0.9),
            Err(BodyError::NonFiniteCoordinate)
        );
        assert_eq!(
            Keypoint::from_raw(0.5, f32::INFINITY, 0.9),
            Err(BodyError::NonFiniteCoordinate)
        );
    }

    #[test]
    fn rejects_raw_output_with_an_invalid_confidence() {
        assert_eq!(
            Keypoint::from_raw(0.5, 0.25, 1.2),
            Err(BodyError::InvalidConfidence(1.2))
        );
        assert!(matches!(
            Keypoint::from_raw(0.5, 0.25, f32::NAN),
            Err(BodyError::InvalidConfidence(_))
        ));
    }

    #[test]
    fn is_reliable_above_the_threshold() {
        let keypoint = Keypoint::from_raw(0.5, 0.5, 0.8).unwrap();
        assert!(keypoint.is_reliable(confidence(0.5)));
    }

    #[test]
    fn is_unreliable_below_the_threshold() {
        let keypoint = Keypoint::from_raw(0.5, 0.5, 0.3).unwrap();
        assert!(!keypoint.is_reliable(confidence(0.5)));
    }

    #[test]
    fn is_reliable_exactly_at_the_threshold() {
        let keypoint = Keypoint::from_raw(0.5, 0.5, 0.5).unwrap();
        assert!(keypoint.is_reliable(confidence(0.5)));
    }

    #[test]
    fn is_never_reliable_with_zero_confidence() {
        let keypoint = Keypoint::from_raw(0.5, 0.5, 0.0).unwrap();
        assert!(!keypoint.is_reliable(Confidence::ZERO));
    }

    #[test]
    fn is_reliable_at_full_confidence_under_the_strictest_threshold() {
        let keypoint = Keypoint::from_raw(0.5, 0.5, 1.0).unwrap();
        assert!(keypoint.is_reliable(Confidence::FULL));
    }
}
