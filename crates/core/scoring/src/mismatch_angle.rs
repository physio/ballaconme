//! The angle gap at which two angles no longer match at all.

use core::fmt;

use body::Angle;

/// The gap between a reference angle and a player's angle at which they no longer match at
/// all, in (0°, 180°].
///
/// Smaller gaps match linearly more: no gap is a full match, half the mismatch angle is a half
/// match.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct MismatchAngle(f32);

impl MismatchAngle {
    /// Half a turn: only opposite angles do not match at all.
    pub const MAX: Self = Self(180.0);

    /// Creates a mismatch angle from degrees in (0°, 180°].
    ///
    /// # Errors
    ///
    /// Returns [`InvalidMismatchAngle`] when the value is NaN, not positive or above 180°.
    pub fn from_degrees(degrees: f32) -> Result<Self, InvalidMismatchAngle> {
        if degrees > 0.0 && degrees <= 180.0 {
            Ok(Self(degrees))
        } else {
            Err(InvalidMismatchAngle(degrees))
        }
    }

    /// The mismatch angle in degrees, in (0°, 180°].
    #[must_use]
    pub const fn degrees(self) -> f32 {
        self.0
    }

    /// How well two angles match, in [0, 1]: 1 when they are equal, falling linearly to 0 as
    /// the gap between them, taken the short way round, grows to the mismatch angle.
    #[must_use]
    pub fn match_between(self, reference: Angle, player: Angle) -> f32 {
        let gap = player.difference(reference).degrees().abs();
        (1.0 - gap / self.0).clamp(0.0, 1.0)
    }
}

impl Default for MismatchAngle {
    /// A right angle: an arm raised sideways does not match an arm hanging down at all, while
    /// a gap of 30° still matches two thirds.
    fn default() -> Self {
        Self(90.0)
    }
}

/// A mismatch angle was NaN, not positive or above 180°. Holds the rejected degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidMismatchAngle(pub f32);

impl fmt::Display for InvalidMismatchAngle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a mismatch angle must lie in (0°, 180°], got {}°",
            self.0
        )
    }
}

impl std::error::Error for InvalidMismatchAngle {}

#[cfg(test)]
mod tests {
    use super::*;

    const TOLERANCE: f32 = 1e-4;

    fn degrees(value: f32) -> Angle {
        Angle::from_degrees(value).unwrap()
    }

    fn mismatch(value: f32) -> MismatchAngle {
        MismatchAngle::from_degrees(value).unwrap()
    }

    #[test]
    fn accepts_a_typical_mismatch_angle() {
        assert!((mismatch(45.0).degrees() - 45.0).abs() < f32::EPSILON);
    }

    #[test]
    fn accepts_half_a_turn_and_tiny_angles() {
        assert_eq!(MismatchAngle::from_degrees(180.0), Ok(MismatchAngle::MAX));
        assert!(MismatchAngle::from_degrees(f32::MIN_POSITIVE).is_ok());
    }

    #[test]
    fn rejects_angles_outside_the_range() {
        for value in [
            0.0,
            -0.0,
            -10.0,
            180.001,
            360.0,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert!(
                MismatchAngle::from_degrees(value).is_err(),
                "{value} should be rejected"
            );
        }
    }

    #[test]
    fn defaults_to_a_right_angle() {
        assert!((MismatchAngle::default().degrees() - 90.0).abs() < f32::EPSILON);
    }

    #[test]
    fn equal_angles_match_fully() {
        let angle = mismatch(90.0);
        for value in [0.0, 45.0, -120.0, 180.0] {
            let matched = angle.match_between(degrees(value), degrees(value));
            assert!((matched - 1.0).abs() < TOLERANCE, "{value}");
        }
    }

    #[test]
    fn match_falls_linearly_with_the_gap() {
        let angle = mismatch(90.0);
        assert!((angle.match_between(degrees(0.0), degrees(45.0)) - 0.5).abs() < TOLERANCE);
        assert!((angle.match_between(degrees(10.0), degrees(-20.0)) - 2.0 / 3.0).abs() < TOLERANCE);
    }

    #[test]
    fn match_does_not_depend_on_which_angle_is_the_reference() {
        let angle = mismatch(90.0);
        let (a, b) = (degrees(30.0), degrees(-15.0));
        assert!((angle.match_between(a, b) - angle.match_between(b, a)).abs() < TOLERANCE);
    }

    #[test]
    fn gaps_at_or_beyond_the_mismatch_angle_do_not_match() {
        let angle = mismatch(90.0);
        assert!(angle.match_between(degrees(0.0), degrees(90.0)).abs() < TOLERANCE);
        assert!(angle.match_between(degrees(0.0), degrees(150.0)).abs() < f32::EPSILON);
        assert!(angle.match_between(degrees(-90.0), degrees(90.0)).abs() < f32::EPSILON);
    }

    #[test]
    fn match_takes_the_short_way_across_half_a_turn() {
        let angle = mismatch(90.0);
        let matched = angle.match_between(degrees(179.0), degrees(-179.0));
        assert!((matched - (1.0 - 2.0 / 90.0)).abs() < TOLERANCE);
    }

    #[test]
    fn the_widest_mismatch_angle_only_rejects_opposite_angles() {
        let angle = MismatchAngle::MAX;
        assert!(angle.match_between(degrees(0.0), Angle::STRAIGHT).abs() < TOLERANCE);
        assert!((angle.match_between(degrees(0.0), degrees(90.0)) - 0.5).abs() < TOLERANCE);
    }

    #[test]
    fn a_tiny_mismatch_angle_only_accepts_equal_angles() {
        let angle = mismatch(f32::MIN_POSITIVE);
        assert!((angle.match_between(degrees(10.0), degrees(10.0)) - 1.0).abs() < TOLERANCE);
        assert!(angle.match_between(degrees(10.0), degrees(10.1)).abs() < f32::EPSILON);
    }

    #[test]
    fn reports_the_rejected_degrees() {
        assert_eq!(
            InvalidMismatchAngle(200.0).to_string(),
            "a mismatch angle must lie in (0°, 180°], got 200°"
        );
    }
}
