//! The camera port: the webcam that films the players.

use core::fmt;

use body::Frame;

/// Why the camera could not deliver a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CameraError {
    /// There is no camera to open.
    NotFound,
    /// The camera exists but cannot be opened: another app is using it, the system denies
    /// access to it, or it offers no capture format the app can read. Holds the explanation.
    Unavailable(String),
    /// The camera went away while it was filming, for example because it was unplugged.
    Disconnected,
    /// The camera delivered no frame for longer than the stall timeout. It may recover.
    Stalled,
    /// Any other failure. Holds the explanation.
    Failed(String),
}

impl fmt::Display for CameraError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "no camera was found"),
            Self::Unavailable(detail) => write!(f, "the camera cannot be opened: {detail}"),
            Self::Disconnected => write!(f, "the camera was disconnected"),
            Self::Stalled => write!(f, "the camera stopped sending frames"),
            Self::Failed(detail) => write!(f, "the camera failed: {detail}"),
        }
    }
}

impl std::error::Error for CameraError {}

/// Port: the webcam that films the players.
///
/// The camera delivers frames one after another at its own pace. It never queues frames for
/// a slow reader: a reader that wants the newest frame keeps reading and drops the ones it
/// cannot use (see frame dropping in `docs/domain.md`).
///
/// Its frames show minors: implementations must never write them to disk, log them or send
/// them over the network.
pub trait Camera {
    /// Waits for the next frame and returns it.
    ///
    /// # Errors
    ///
    /// Returns [`CameraError::Disconnected`] when the camera went away, which is final, and
    /// [`CameraError::Stalled`] when an implementation that watches for stalls gave up
    /// waiting, after which the caller may try again. Other errors are final.
    fn next_frame(&mut self) -> Result<Frame, CameraError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A camera that delivers a fixed number of 1×1 frames, then is disconnected.
    struct FiniteCamera {
        left: usize,
    }

    impl Camera for FiniteCamera {
        fn next_frame(&mut self) -> Result<Frame, CameraError> {
            if self.left == 0 {
                return Err(CameraError::Disconnected);
            }
            self.left -= 1;
            Ok(Frame::new(1, 1, vec![0, 0, 0]).unwrap())
        }
    }

    #[test]
    fn delivers_frames_through_a_trait_object() {
        let mut camera: Box<dyn Camera> = Box::new(FiniteCamera { left: 2 });
        assert_eq!(camera.next_frame().unwrap().width(), 1);
        assert_eq!(camera.next_frame().unwrap().height(), 1);
    }

    #[test]
    fn reports_a_disconnection_as_an_error() {
        let mut camera = FiniteCamera { left: 0 };
        assert_eq!(camera.next_frame(), Err(CameraError::Disconnected));
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(CameraError::NotFound.to_string(), "no camera was found");
        assert_eq!(
            CameraError::Unavailable("in use".into()).to_string(),
            "the camera cannot be opened: in use"
        );
        assert_eq!(
            CameraError::Disconnected.to_string(),
            "the camera was disconnected"
        );
        assert_eq!(
            CameraError::Stalled.to_string(),
            "the camera stopped sending frames"
        );
        assert_eq!(
            CameraError::Failed(String::new()).to_string(),
            "the camera failed: "
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &CameraError::Stalled;
        assert!(error.source().is_none());
    }
}
