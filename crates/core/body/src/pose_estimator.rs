//! The pose estimator port: finding the poses of the people in a frame.

use core::fmt;

use crate::{Frame, Pose};

/// Why a pose estimator could not estimate the poses in a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoseEstimatorError {
    /// The models could not be found, downloaded or loaded. Holds the explanation.
    ModelUnavailable(String),
    /// Any other failure while running the models. Holds the explanation.
    Failed(String),
}

impl fmt::Display for PoseEstimatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ModelUnavailable(detail) => {
                write!(f, "the pose models are not available: {detail}")
            }
            Self::Failed(detail) => write!(f, "pose estimation failed: {detail}"),
        }
    }
}

impl std::error::Error for PoseEstimatorError {}

/// Port: finds the pose of every person visible in a frame.
///
/// It serves both reference videos and the live camera. Implementations decide which people
/// count as detected (for example with a detection threshold) and must not keep the frame.
pub trait PoseEstimator {
    /// The poses of the people detected in `frame`, one per person, in no particular order.
    ///
    /// Keypoints are in normalized image coordinates: both axes are divided by the frame
    /// height, with the origin at the top-left (see `docs/domain.md`). A frame with nobody in
    /// it gives an empty list, which is not an error.
    ///
    /// # Errors
    ///
    /// Returns a [`PoseEstimatorError`] when the models are not available or fail to run.
    fn estimate(&mut self, frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Confidence, Keypoint, Position};

    /// A fake estimator that sees one person in frames wider than they are tall, and nobody
    /// otherwise, and fails on single-pixel frames.
    struct FakeEstimator;

    impl PoseEstimator for FakeEstimator {
        fn estimate(&mut self, frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
            if frame.width() == 1 && frame.height() == 1 {
                return Err(PoseEstimatorError::Failed("too small".into()));
            }
            if frame.width() <= frame.height() {
                return Ok(Vec::new());
            }
            let keypoint = Keypoint::new(Position::new(0.5, 0.5).unwrap(), Confidence::FULL);
            Ok(vec![Pose::from_fn(|_| keypoint)])
        }
    }

    fn blank(width: u32, height: u32) -> Frame {
        let len = usize::try_from(width * height).unwrap() * Frame::BYTES_PER_PIXEL;
        Frame::new(width, height, vec![0; len]).unwrap()
    }

    #[test]
    fn can_be_used_as_a_trait_object() {
        let mut estimator: Box<dyn PoseEstimator> = Box::new(FakeEstimator);
        assert_eq!(estimator.estimate(&blank(4, 2)).unwrap().len(), 1);
    }

    #[test]
    fn gives_no_poses_for_an_empty_scene() {
        assert_eq!(
            FakeEstimator.estimate(&blank(2, 4)).unwrap(),
            Vec::<Pose>::new()
        );
    }

    #[test]
    fn reports_a_failure_as_an_error() {
        assert_eq!(
            FakeEstimator.estimate(&blank(1, 1)),
            Err(PoseEstimatorError::Failed("too small".into()))
        );
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            PoseEstimatorError::ModelUnavailable("file not found".into()).to_string(),
            "the pose models are not available: file not found"
        );
        assert_eq!(
            PoseEstimatorError::Failed("bad tensor".into()).to_string(),
            "pose estimation failed: bad tensor"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &PoseEstimatorError::Failed(String::new());
        assert!(error.source().is_none());
    }
}
