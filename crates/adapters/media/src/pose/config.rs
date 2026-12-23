//! How the top-down pose estimator finds people: which person detector, how sure it must be,
//! and how many people it keeps.

use core::fmt;
use core::num::NonZeroUsize;

use crate::model_store::ModelArchive;

/// The model that finds the people in a frame before their poses are estimated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PersonDetector {
    /// YOLOX-nano: fast, for the live camera, where players stand close to it.
    YoloxNano,
    /// YOLOX-tiny: slower but finds small and partly hidden people, for reference videos.
    YoloxTiny,
}

impl PersonDetector {
    /// The model archive that holds the detector.
    #[must_use]
    pub const fn model(self) -> ModelArchive {
        match self {
            Self::YoloxNano => ModelArchive::YOLOX_NANO,
            Self::YoloxTiny => ModelArchive::YOLOX_TINY,
        }
    }
}

/// The minimum score, in (0, 1], for the person detector to report a person.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct DetectionThreshold(f32);

impl DetectionThreshold {
    /// Creates a detection threshold.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidDetectionThreshold`] when the value is NaN, zero, negative or above 1.
    /// A zero threshold would let every box of the detector through.
    pub fn new(value: f32) -> Result<Self, InvalidDetectionThreshold> {
        if value > 0.0 && value <= 1.0 {
            Ok(Self(value))
        } else {
            Err(InvalidDetectionThreshold(value))
        }
    }

    /// The threshold as a number in (0, 1].
    #[must_use]
    pub const fn value(self) -> f32 {
        self.0
    }

    /// Whether a detector score reaches the threshold. NaN never does.
    #[must_use]
    pub fn admits(self, score: f32) -> bool {
        score >= self.0
    }
}

/// The value given for a detection threshold was not in (0, 1].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InvalidDetectionThreshold(pub f32);

impl fmt::Display for InvalidDetectionThreshold {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a detection threshold must lie in (0, 1], got {}",
            self.0
        )
    }
}

impl std::error::Error for InvalidDetectionThreshold {}

/// The settings of the top-down pose estimator.
///
/// The pose model is always RTMPose-s, so that reference and player poses come from the same
/// model (ADR 0002). Only the person detector and its settings differ by use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoseEstimatorConfig {
    detector: PersonDetector,
    detection_threshold: DetectionThreshold,
    max_people: NonZeroUsize,
}

impl PoseEstimatorConfig {
    /// The most people the live preset keeps: up to 4 players plus a few bystanders, so that a
    /// teacher walking by does not push a player out.
    const LIVE_MAX_PEOPLE: NonZeroUsize = NonZeroUsize::new(8).unwrap();
    /// The most people the reference video preset keeps: wide shots of a competition show
    /// about 20 people, including the audience.
    const REFERENCE_MAX_PEOPLE: NonZeroUsize = NonZeroUsize::new(24).unwrap();

    /// Settings made of explicit parts.
    #[must_use]
    pub const fn new(
        detector: PersonDetector,
        detection_threshold: DetectionThreshold,
        max_people: NonZeroUsize,
    ) -> Self {
        Self {
            detector,
            detection_threshold,
            max_people,
        }
    }

    /// The preset for the live camera: the fast YOLOX-nano detector at threshold 0.5.
    #[must_use]
    pub const fn live() -> Self {
        Self::new(
            PersonDetector::YoloxNano,
            DetectionThreshold(0.5),
            Self::LIVE_MAX_PEOPLE,
        )
    }

    /// The preset for reference videos: the stronger YOLOX-tiny detector at the lower
    /// threshold 0.3, to find small and partly hidden dancers.
    #[must_use]
    pub const fn reference_video() -> Self {
        Self::new(
            PersonDetector::YoloxTiny,
            DetectionThreshold(0.3),
            Self::REFERENCE_MAX_PEOPLE,
        )
    }

    /// The person detector.
    #[must_use]
    pub const fn detector(&self) -> PersonDetector {
        self.detector
    }

    /// The minimum detector score for a person to be kept.
    #[must_use]
    pub const fn detection_threshold(&self) -> DetectionThreshold {
        self.detection_threshold
    }

    /// The most people kept in one frame, the most confident first.
    #[must_use]
    pub const fn max_people(&self) -> NonZeroUsize {
        self.max_people
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_typical_threshold() {
        let threshold = DetectionThreshold::new(0.5).unwrap();
        assert!((threshold.value() - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn accepts_a_threshold_of_one_but_not_zero() {
        assert!(DetectionThreshold::new(1.0).is_ok());
        assert!(DetectionThreshold::new(f32::MIN_POSITIVE).is_ok());
        assert_eq!(
            DetectionThreshold::new(0.0),
            Err(InvalidDetectionThreshold(0.0))
        );
    }

    #[test]
    fn rejects_thresholds_outside_the_unit_interval() {
        assert_eq!(
            DetectionThreshold::new(-0.1),
            Err(InvalidDetectionThreshold(-0.1))
        );
        assert_eq!(
            DetectionThreshold::new(1.01),
            Err(InvalidDetectionThreshold(1.01))
        );
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(DetectionThreshold::new(value).is_err());
        }
    }

    #[test]
    fn admits_scores_from_the_threshold_up() {
        let threshold = DetectionThreshold::new(0.5).unwrap();
        assert!(threshold.admits(0.5));
        assert!(threshold.admits(0.9));
        assert!(!threshold.admits(0.49));
        assert!(!threshold.admits(f32::NAN));
    }

    #[test]
    fn explains_an_invalid_threshold() {
        assert_eq!(
            InvalidDetectionThreshold(2.0).to_string(),
            "a detection threshold must lie in (0, 1], got 2"
        );
    }

    #[test]
    fn live_preset_uses_the_fast_detector() {
        let config = PoseEstimatorConfig::live();
        assert_eq!(config.detector(), PersonDetector::YoloxNano);
        assert!((config.detection_threshold().value() - 0.5).abs() < f32::EPSILON);
        assert_eq!(config.max_people().get(), 8);
    }

    #[test]
    fn reference_preset_uses_the_strong_detector_with_a_lower_threshold() {
        let live = PoseEstimatorConfig::live();
        let reference = PoseEstimatorConfig::reference_video();
        assert_eq!(reference.detector(), PersonDetector::YoloxTiny);
        assert!(reference.detection_threshold() < live.detection_threshold());
        assert!(reference.max_people() > live.max_people());
    }

    #[test]
    fn keeps_explicit_settings() {
        let threshold = DetectionThreshold::new(0.42).unwrap();
        let config =
            PoseEstimatorConfig::new(PersonDetector::YoloxTiny, threshold, NonZeroUsize::MIN);
        assert_eq!(config.detector(), PersonDetector::YoloxTiny);
        assert_eq!(config.detection_threshold(), threshold);
        assert_eq!(config.max_people(), NonZeroUsize::MIN);
    }

    #[test]
    fn each_detector_has_its_own_model() {
        assert_eq!(PersonDetector::YoloxNano.model(), ModelArchive::YOLOX_NANO);
        assert_eq!(PersonDetector::YoloxTiny.model(), ModelArchive::YOLOX_TINY);
        assert_ne!(
            PersonDetector::YoloxNano.model(),
            PersonDetector::YoloxTiny.model()
        );
    }
}
