//! The top-down pose estimator (ADR 0002): a YOLOX person detector finds the people, then
//! RTMPose estimates the pose of each of them, all crops of a frame in one batch.
//!
//! Pre- and post-processing are pure functions in the submodules. This module only feeds them
//! to ONNX Runtime, on the CPU execution provider.

mod config;
mod crop;
mod detection;
mod image;
mod simcc;

use core::fmt::Display;
use core::num::NonZeroUsize;
use std::path::Path;
use std::sync::OnceLock;

use body::{Confidence, Frame, Pose, PoseEstimator, PoseEstimatorError};
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::{Session, SessionOutputs};
use ort::value::{PrimitiveTensorElementType, TensorRef, ValueType};

pub use config::{
    DetectionThreshold, InvalidDetectionThreshold, PersonDetector, PoseEstimatorConfig,
};

use crate::model_store::{HttpClient, ModelArchive, ModelStore};
use crop::{Crop, POSE_INPUT_HEIGHT, POSE_INPUT_LEN, POSE_INPUT_WIDTH};
use detection::{Detections, detector_input, select_people};
use image::Image;
use simcc::decode_poses;

/// The pose model shared by reference videos and the live camera (ADR 0002).
pub const POSE_MODEL: ModelArchive = ModelArchive::RTMPOSE_S;

/// The confidence threshold of [`POSE_MODEL`], as a number: a keypoint is reliable from this
/// confidence up. RTMPose-s gives 0.6 to 0.8 to the keypoints of a clearly visible person
/// (ADR 0002) and much less to hidden or guessed ones; 0.3 is also the threshold `MMPose`
/// draws its keypoints with.
const CONFIDENCE_THRESHOLD: f32 = 0.3;

/// The confidence threshold of the pose model: the minimum confidence for a keypoint to be
/// reliable. It belongs to [`POSE_MODEL`] and changes with it.
#[must_use]
pub fn confidence_threshold() -> Confidence {
    Confidence::new(CONFIDENCE_THRESHOLD).unwrap_or(Confidence::FULL)
}

/// Estimates poses with a YOLOX person detector and RTMPose, on ONNX Runtime's CPU provider.
///
/// Frames are only read while estimating and never kept.
pub struct OnnxPoseEstimator {
    detector: Session,
    detector_size: NonZeroUsize,
    pose_model: Session,
    config: PoseEstimatorConfig,
    detector_input: Vec<f32>,
    pose_input: Vec<f32>,
}

impl OnnxPoseEstimator {
    /// Loads the models that `config` needs from `store`, downloading them first when missing.
    ///
    /// # Errors
    ///
    /// Returns [`PoseEstimatorError::ModelUnavailable`] when a model cannot be downloaded or
    /// loaded.
    pub fn load<H: HttpClient>(
        store: &ModelStore<H>,
        config: PoseEstimatorConfig,
    ) -> Result<Self, PoseEstimatorError> {
        let detector = store.ensure(config.detector().model())?;
        let pose_model = store.ensure(POSE_MODEL)?;
        Self::from_files(&detector, &pose_model, config)
    }

    /// Loads a YOLOX detector and an RTMPose model from their ONNX files.
    ///
    /// # Errors
    ///
    /// Returns [`PoseEstimatorError::ModelUnavailable`] when a file cannot be loaded, or when
    /// the detector does not take a fixed square image.
    pub fn from_files(
        detector: &Path,
        pose_model: &Path,
        config: PoseEstimatorConfig,
    ) -> Result<Self, PoseEstimatorError> {
        let environment = environment()?;
        let detector = session(&environment, detector)?;
        let detector_size = detector
            .inputs()
            .first()
            .and_then(|input| match input.dtype() {
                ValueType::Tensor { shape, .. } => Some(square_image_size(shape)),
                _ => None,
            })
            .unwrap_or_else(|| Err("the detector has no tensor input".to_owned()))
            .map_err(PoseEstimatorError::ModelUnavailable)?;
        let pose_model = session(&environment, pose_model)?;
        Ok(Self {
            detector,
            detector_size,
            pose_model,
            config,
            detector_input: Vec::new(),
            pose_input: Vec::new(),
        })
    }

    /// The settings the estimator was loaded with.
    #[must_use]
    pub const fn config(&self) -> &PoseEstimatorConfig {
        &self.config
    }

    /// The people in `image`, as found by the detector.
    #[allow(clippy::cast_precision_loss)] // Frame sizes are exact in f32.
    fn detect(
        &mut self,
        image: Image<'_>,
    ) -> Result<Vec<detection::PersonBox>, PoseEstimatorError> {
        let scale = detector_input(image, self.detector_size, &mut self.detector_input);
        let size = self.detector_size.get();
        let tensor = TensorRef::from_array_view(([1, 3, size, size], &self.detector_input[..]))
            .map_err(failed)?;
        let outputs = self.detector.run(ort::inputs![tensor]).map_err(failed)?;
        let boxes = output_values::<f32>(&outputs, "dets")?;
        // Some exports give the labels as 32-bit integers.
        let labels: Vec<i64> = match output_values::<i64>(&outputs, "labels") {
            Ok(labels) => labels.to_vec(),
            Err(_) => output_values::<i32>(&outputs, "labels")?
                .iter()
                .map(|&label| i64::from(label))
                .collect(),
        };
        select_people(
            &Detections {
                boxes,
                labels: &labels,
                scale,
            },
            image.width() as f32,
            image.height() as f32,
            self.config.detection_threshold(),
            self.config.max_people(),
        )
    }
}

impl PoseEstimator for OnnxPoseEstimator {
    #[allow(clippy::cast_precision_loss)] // Frame sizes are exact in f32.
    fn estimate(&mut self, frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
        let image = Image::new(frame);
        let people = self.detect(image)?;
        if people.is_empty() {
            return Ok(Vec::new());
        }
        let crops: Vec<Crop> = people.iter().map(Crop::around).collect();
        self.pose_input.clear();
        self.pose_input.resize(crops.len() * POSE_INPUT_LEN, 0.0);
        for (crop, out) in crops
            .iter()
            .zip(self.pose_input.as_chunks_mut::<POSE_INPUT_LEN>().0)
        {
            crop::pose_input(image, crop, out);
        }
        let shape = [crops.len(), 3, POSE_INPUT_HEIGHT, POSE_INPUT_WIDTH];
        let tensor = TensorRef::from_array_view((shape, &self.pose_input[..])).map_err(failed)?;
        let outputs = self.pose_model.run(ort::inputs![tensor]).map_err(failed)?;
        let simcc_x = output_values::<f32>(&outputs, "simcc_x")?;
        let simcc_y = output_values::<f32>(&outputs, "simcc_y")?;
        decode_poses(simcc_x, simcc_y, &crops, image.height() as f32)
    }
}

/// The ONNX Runtime environment, shared by all sessions: there can be only one per process.
fn environment() -> Result<Environment, PoseEstimatorError> {
    static ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();
    ENVIRONMENT
        .get_or_init(|| {
            ort::init()
                .with_name("ballaconme")
                .build()
                .map_err(|error| error.to_string())
        })
        .clone()
        .map_err(PoseEstimatorError::ModelUnavailable)
}

/// Opens an ONNX model on the CPU execution provider.
fn session(environment: &Environment, model: &Path) -> Result<Session, PoseEstimatorError> {
    let unavailable_model = |error: &dyn Display| {
        PoseEstimatorError::ModelUnavailable(format!("{}: {error}", model.display()))
    };
    Session::builder(environment)
        .map_err(|error| unavailable_model(&error))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|error| unavailable_model(&error))?
        .commit_from_file(model)
        .map_err(|error| unavailable_model(&error))
}

/// The side of a square image input of shape `[batch, channels, height, width]`.
///
/// # Errors
///
/// Explains why the shape is not that of a fixed square image.
fn square_image_size(shape: &[i64]) -> Result<NonZeroUsize, String> {
    match *shape {
        [_, 3, height, width] if height == width => usize::try_from(height)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or_else(|| format!("the detector input has no fixed size: {shape:?}")),
        _ => Err(format!(
            "the detector input is not a square image: {shape:?}"
        )),
    }
}

/// The values of the output tensor `name`.
fn output_values<'a, T: PrimitiveTensorElementType>(
    outputs: &'a SessionOutputs<'_>,
    name: &str,
) -> Result<&'a [T], PoseEstimatorError> {
    let value = outputs
        .get(name)
        .ok_or_else(|| PoseEstimatorError::Failed(format!("the model has no output {name}")))?;
    let (_, values) = value.try_extract_tensor::<T>().map_err(failed)?;
    Ok(values)
}

fn failed(error: impl Display) -> PoseEstimatorError {
    PoseEstimatorError::Failed(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_size_of_a_square_image_input() {
        assert_eq!(
            square_image_size(&[1, 3, 416, 416]),
            Ok(NonZeroUsize::new(416).unwrap())
        );
        assert_eq!(
            square_image_size(&[-1, 3, 1, 1]),
            Ok(NonZeroUsize::MIN),
            "a dynamic batch is fine"
        );
    }

    #[test]
    fn rejects_inputs_that_are_not_fixed_square_images() {
        for shape in [
            &[1, 3, -1, -1][..],
            &[1, 3, 0, 0],
            &[1, 3, 416, 320],
            &[1, 1, 416, 416],
            &[3, 416, 416],
            &[],
        ] {
            assert!(square_image_size(shape).is_err(), "{shape:?}");
        }
    }

    #[test]
    fn reports_run_failures_as_failed() {
        assert_eq!(
            failed("bad shape"),
            PoseEstimatorError::Failed("bad shape".into())
        );
    }

    #[test]
    fn shares_one_environment_between_estimators() {
        assert!(environment().is_ok());
        assert!(environment().is_ok(), "a second estimator reuses it");
    }

    #[test]
    fn reports_a_missing_model_file_as_unavailable() {
        let missing = std::env::temp_dir().join("ballaconme-no-such-model.onnx");
        let result = OnnxPoseEstimator::from_files(&missing, &missing, PoseEstimatorConfig::live());
        assert!(matches!(
            result,
            Err(PoseEstimatorError::ModelUnavailable(_))
        ));
    }

    #[test]
    fn uses_rtmpose_s_as_the_pose_model() {
        assert_eq!(POSE_MODEL, ModelArchive::RTMPOSE_S);
    }

    #[test]
    fn trusts_keypoints_from_the_pose_model_confidence_threshold_up() {
        let threshold = confidence_threshold();
        assert!((threshold.value() - 0.3).abs() < f32::EPSILON);
        assert!(threshold > Confidence::ZERO && threshold < Confidence::FULL);
    }
}
