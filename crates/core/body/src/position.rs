//! Where a keypoint lies in the frame.

use crate::BodyError;

/// A 2D position in normalized image coordinates.
///
/// Both axes are divided by the frame height, so a step of 0.1 has the same length horizontally
/// and vertically and angles are not distorted. The origin is the top-left corner of the frame
/// and y points down. A position may lie outside the frame, but its coordinates are always finite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    x: f32,
    y: f32,
}

impl Position {
    /// The top-left corner of the frame.
    pub const ORIGIN: Self = Self { x: 0.0, y: 0.0 };

    /// Creates a position from its coordinates.
    ///
    /// # Errors
    ///
    /// Returns [`BodyError::NonFiniteCoordinate`] when either coordinate is NaN or infinite.
    pub fn new(x: f32, y: f32) -> Result<Self, BodyError> {
        if x.is_finite() && y.is_finite() {
            Ok(Self { x, y })
        } else {
            Err(BodyError::NonFiniteCoordinate)
        }
    }

    /// The horizontal coordinate, growing to the right of the image.
    #[must_use]
    pub const fn x(self) -> f32 {
        self.x
    }

    /// The vertical coordinate, growing towards the bottom of the image.
    #[must_use]
    pub const fn y(self) -> f32 {
        self.y
    }

    /// The point halfway between two positions.
    ///
    /// Halves each coordinate before adding them, so the result stays finite even for
    /// extreme coordinates.
    #[must_use]
    pub fn midpoint(self, other: Self) -> Self {
        Self {
            x: self.x / 2.0 + other.x / 2.0,
            y: self.y / 2.0 + other.y / 2.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn keeps_its_coordinates() {
        let position = Position::new(0.75, 0.3).unwrap();
        assert_close(position.x(), 0.75);
        assert_close(position.y(), 0.3);
    }

    #[test]
    fn accepts_positions_outside_the_frame() {
        let position = Position::new(-0.2, 1.4).unwrap();
        assert_close(position.x(), -0.2);
        assert_close(position.y(), 1.4);
    }

    #[test]
    fn accepts_the_origin() {
        assert_eq!(Position::new(0.0, 0.0), Ok(Position::ORIGIN));
    }

    #[test]
    fn rejects_nan_coordinates() {
        assert_eq!(
            Position::new(f32::NAN, 0.5),
            Err(BodyError::NonFiniteCoordinate)
        );
        assert_eq!(
            Position::new(0.5, f32::NAN),
            Err(BodyError::NonFiniteCoordinate)
        );
    }

    #[test]
    fn rejects_infinite_coordinates() {
        assert_eq!(
            Position::new(f32::INFINITY, 0.5),
            Err(BodyError::NonFiniteCoordinate)
        );
        assert_eq!(
            Position::new(0.5, f32::NEG_INFINITY),
            Err(BodyError::NonFiniteCoordinate)
        );
    }

    #[test]
    fn midpoint_lies_halfway() {
        let a = Position::new(0.4, 0.3).unwrap();
        let b = Position::new(0.6, 0.7).unwrap();
        let mid = a.midpoint(b);
        assert_close(mid.x(), 0.5);
        assert_close(mid.y(), 0.5);
    }

    #[test]
    fn midpoint_of_a_position_with_itself_is_that_position() {
        let a = Position::new(0.4, 0.3).unwrap();
        assert_eq!(a.midpoint(a), a);
    }

    #[test]
    fn midpoint_stays_finite_for_extreme_coordinates() {
        let a = Position::new(f32::MAX, f32::MAX).unwrap();
        let mid = a.midpoint(a);
        assert!(mid.x().is_finite() && mid.y().is_finite());
        assert_eq!(mid, a);
    }
}
