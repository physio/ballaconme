//! Planar angles, wrapped to a single turn.

use core::f32::consts::{PI, TAU};

use crate::{BodyError, Position};

/// A planar angle, always finite and wrapped to (−180°, 180°].
///
/// In normalized image coordinates y points down, so positive angles turn clockwise as seen
/// in the image.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Angle(f32);

impl Angle {
    /// The zero angle.
    pub const ZERO: Self = Self(0.0);
    /// Half a turn, 180°.
    pub const STRAIGHT: Self = Self(PI);

    /// Creates an angle from radians, wrapping it to (−π, π].
    ///
    /// # Errors
    ///
    /// Returns [`BodyError::NonFiniteAngle`] when the value is NaN or infinite.
    pub fn from_radians(radians: f32) -> Result<Self, BodyError> {
        if radians.is_finite() {
            Ok(Self(wrap(radians)))
        } else {
            Err(BodyError::NonFiniteAngle)
        }
    }

    /// Creates an angle from degrees, wrapping it to (−180°, 180°].
    ///
    /// # Errors
    ///
    /// Returns [`BodyError::NonFiniteAngle`] when the value is NaN or infinite.
    pub fn from_degrees(degrees: f32) -> Result<Self, BodyError> {
        Self::from_radians(degrees.to_radians())
    }

    /// The direction from one position to another, or `None` when they are too close to
    /// define one (a zero-length segment).
    #[must_use]
    pub fn of_segment(from: Position, to: Position) -> Option<Self> {
        let (dx, dy) = (to.x() - from.x(), to.y() - from.y());
        if dx.hypot(dy) < MIN_SEGMENT_LENGTH {
            return None;
        }
        Self::from_radians(dy.atan2(dx)).ok()
    }

    /// The angle in radians, in (−π, π].
    #[must_use]
    pub const fn radians(self) -> f32 {
        self.0
    }

    /// The angle in degrees, in (−180°, 180°].
    #[must_use]
    pub fn degrees(self) -> f32 {
        self.0.to_degrees()
    }

    /// The shortest signed turn from `other` to `self`, in (−180°, 180°].
    ///
    /// It takes the wrap-around into account: from −170° to 170° is −20°, not 340°.
    #[must_use]
    pub fn difference(self, other: Self) -> Self {
        Self(wrap(self.0 - other.0))
    }

    /// The same turn in the opposite direction. Half a turn stays half a turn (180°).
    #[must_use]
    pub fn negated(self) -> Self {
        Self(wrap(-self.0))
    }
}

/// Segments shorter than this, in frame heights, have no direction.
///
/// It is far below one pixel, so only coincident keypoints are rejected.
const MIN_SEGMENT_LENGTH: f32 = 1e-6;

/// Wraps a finite angle in radians to (−π, π].
///
/// Angles already in range are returned unchanged, so wrapping never adds rounding errors to them.
fn wrap(radians: f32) -> f32 {
    if radians > -PI && radians <= PI {
        return radians;
    }
    let wrapped = (radians + PI).rem_euclid(TAU) - PI;
    if wrapped <= -PI {
        wrapped + TAU
    } else {
        wrapped
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::FRAC_PI_2;

    use super::*;
    use crate::test_support::assert_degrees;

    fn degrees(value: f32) -> Angle {
        Angle::from_degrees(value).unwrap()
    }

    fn position(x: f32, y: f32) -> Position {
        Position::new(x, y).unwrap()
    }

    #[test]
    fn keeps_an_angle_already_in_range() {
        assert_degrees(degrees(45.0), 45.0);
        assert_degrees(degrees(-135.0), -135.0);
    }

    #[test]
    fn converts_between_radians_and_degrees() {
        let angle = Angle::from_radians(PI / 2.0).unwrap();
        assert_degrees(angle, 90.0);
        assert!((degrees(90.0).radians() - PI / 2.0).abs() < 1e-6);
    }

    #[test]
    fn wraps_angles_beyond_half_a_turn() {
        assert_degrees(degrees(270.0), -90.0);
        assert_degrees(degrees(-270.0), 90.0);
        assert_degrees(degrees(720.0 + 30.0), 30.0);
    }

    #[test]
    fn keeps_half_a_turn_positive() {
        assert_eq!(Angle::from_radians(PI), Ok(Angle::STRAIGHT));
        assert_eq!(Angle::from_radians(-PI), Ok(Angle::STRAIGHT));
        assert_eq!(Angle::from_radians(PI + TAU), Ok(Angle::STRAIGHT));
    }

    #[test]
    fn keeps_in_range_radians_exactly() {
        for radians in [FRAC_PI_2, -FRAC_PI_2, 1e-30, -2.5, PI] {
            let kept = Angle::from_radians(radians).unwrap().radians();
            assert_eq!(kept.to_bits(), radians.to_bits());
        }
    }

    #[test]
    fn stays_in_range_for_extreme_finite_values() {
        for radians in [f32::MAX, f32::MIN, 1e20, -1e20, f32::MIN_POSITIVE] {
            let angle = Angle::from_radians(radians).unwrap();
            assert!(angle.radians() > -PI && angle.radians() <= PI, "{radians}");
        }
    }

    #[test]
    fn rejects_non_finite_values() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(Angle::from_radians(value), Err(BodyError::NonFiniteAngle));
            assert_eq!(Angle::from_degrees(value), Err(BodyError::NonFiniteAngle));
        }
    }

    #[test]
    fn wraps_extreme_degrees_into_range() {
        for value in [f32::MAX, f32::MIN] {
            let angle = Angle::from_degrees(value).unwrap();
            assert!(angle.radians() > -PI && angle.radians() <= PI, "{value}");
        }
    }

    #[test]
    fn measures_segment_directions_clockwise_from_the_right() {
        let origin = position(0.5, 0.5);
        assert_degrees(Angle::of_segment(origin, position(0.6, 0.5)).unwrap(), 0.0);
        assert_degrees(Angle::of_segment(origin, position(0.5, 0.6)).unwrap(), 90.0);
        assert_degrees(
            Angle::of_segment(origin, position(0.4, 0.5)).unwrap(),
            180.0,
        );
        assert_degrees(
            Angle::of_segment(origin, position(0.5, 0.4)).unwrap(),
            -90.0,
        );
    }

    #[test]
    fn has_no_direction_for_a_zero_length_segment() {
        let point = position(0.5, 0.5);
        assert_eq!(Angle::of_segment(point, point), None);
    }

    #[test]
    fn has_a_direction_for_a_one_pixel_segment() {
        let one_pixel_of_720p = 1.0 / 720.0;
        let segment = Angle::of_segment(position(0.5, 0.5), position(0.5 + one_pixel_of_720p, 0.5));
        assert_degrees(segment.unwrap(), 0.0);
    }

    #[test]
    fn has_a_direction_for_segments_spanning_extreme_coordinates() {
        let segment = Angle::of_segment(position(f32::MIN, 0.0), position(f32::MAX, 0.0));
        assert_degrees(segment.unwrap(), 0.0);
    }

    #[test]
    fn difference_is_the_signed_turn_between_angles() {
        assert_degrees(degrees(80.0).difference(degrees(30.0)), 50.0);
        assert_degrees(degrees(30.0).difference(degrees(80.0)), -50.0);
    }

    #[test]
    fn difference_takes_the_short_way_across_half_a_turn() {
        assert_degrees(degrees(170.0).difference(degrees(-170.0)), -20.0);
        assert_degrees(degrees(-170.0).difference(degrees(170.0)), 20.0);
    }

    #[test]
    fn difference_of_an_angle_with_itself_is_zero() {
        assert_eq!(Angle::STRAIGHT.difference(Angle::STRAIGHT), Angle::ZERO);
    }

    #[test]
    fn difference_of_opposite_directions_is_half_a_turn() {
        let up = Angle::from_radians(-FRAC_PI_2).unwrap();
        let down = Angle::from_radians(FRAC_PI_2).unwrap();
        assert_eq!(down.difference(up), Angle::STRAIGHT);
        assert_eq!(up.difference(down), Angle::STRAIGHT);
    }

    #[test]
    fn negating_turns_the_other_way() {
        assert_degrees(degrees(30.0).negated(), -30.0);
        assert_degrees(degrees(-135.0).negated(), 135.0);
    }

    #[test]
    fn negating_zero_gives_zero() {
        assert_eq!(Angle::ZERO.negated(), Angle::ZERO);
    }

    #[test]
    fn negating_half_a_turn_keeps_it_positive() {
        assert_eq!(Angle::STRAIGHT.negated(), Angle::STRAIGHT);
    }

    #[test]
    fn negating_twice_gives_the_angle_back_exactly() {
        for value in [0.5, -2.0, 3.0, -FRAC_PI_2, PI] {
            let angle = Angle::from_radians(value).unwrap();
            assert_eq!(angle.negated().negated(), angle);
        }
    }
}
