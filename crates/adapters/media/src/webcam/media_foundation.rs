//! The webcam adapter on Windows Media Foundation, through the `nokhwa` crate.

use core::fmt;

use body::Frame;
use nokhwa::pixel_format::RgbFormat;
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
    Resolution,
};
use nokhwa::{Buffer, NokhwaError};
use session::{Camera, CameraError};

use super::format::{CaptureFormat, FormatOffer, PixelEncoding, camera_name, choose_format};

/// Media Foundation errors that mean the camera went away: the video recording device is no
/// longer present (`MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED`), the device is not connected
/// (`ERROR_DEVICE_NOT_CONNECTED`) and the device does not exist (`ERROR_NO_SUCH_DEVICE`).
const DISCONNECTION_CODES: [&str; 3] = ["0XC00D3EA2", "0X8007048F", "0X800701B1"];

/// A webcam read through Windows Media Foundation.
///
/// It films at 720p and 30 fps when the camera offers it, and otherwise at the closest format
/// it can read (see [`CaptureFormat`]). Frames are converted to RGB in memory and handed over:
/// the adapter never keeps, writes, logs or sends them.
///
/// Media Foundation objects are bound to the thread that created them: open the webcam on the
/// thread that reads it, as [`LivePosePipeline`](crate::LivePosePipeline) does.
pub struct Webcam {
    camera: nokhwa::Camera,
    format: CaptureFormat,
}

impl Webcam {
    /// How many cameras Media Foundation knows.
    ///
    /// # Errors
    ///
    /// Returns [`CameraError::Failed`] when Media Foundation cannot list them.
    pub fn count() -> Result<usize, CameraError> {
        nokhwa::query(ApiBackend::MediaFoundation)
            .map(|cameras| cameras.len())
            .map_err(|error| CameraError::Failed(error.to_string()))
    }

    /// The names of the cameras Media Foundation knows, in index order: the name at position
    /// `i` is the name of the camera that [`open`](Self::open) opens with index `i`. A camera
    /// without a name is called "Camera 1", "Camera 2"…
    ///
    /// # Errors
    ///
    /// Returns [`CameraError::Failed`] when Media Foundation cannot list them.
    pub fn names() -> Result<Vec<String>, CameraError> {
        nokhwa::query(ApiBackend::MediaFoundation)
            .map(|cameras| {
                cameras
                    .iter()
                    .enumerate()
                    .map(|(index, camera)| camera_name(&camera.human_name(), index))
                    .collect()
            })
            .map_err(|error| CameraError::Failed(error.to_string()))
    }

    /// Opens the camera at `index` (0 is the first one) at 720p and 30 fps, or the closest
    /// format it offers, and starts filming.
    ///
    /// # Errors
    ///
    /// Returns [`CameraError::NotFound`] when there is no camera at `index`,
    /// [`CameraError::Unavailable`] when it cannot be opened, for example because another app
    /// is using it, or because it offers no format the adapter can read, and
    /// [`CameraError::Failed`] when Media Foundation cannot list the cameras.
    pub fn open(index: u32) -> Result<Self, CameraError> {
        Self::open_closest_to(index, CaptureFormat::HD_30)
    }

    /// Opens the camera at `index` at the format closest to `wanted`, and starts filming.
    ///
    /// # Errors
    ///
    /// As [`open`](Self::open).
    pub fn open_closest_to(index: u32, wanted: CaptureFormat) -> Result<Self, CameraError> {
        let count = Self::count()?;
        if usize::try_from(index).map_or(true, |index| index >= count) {
            return Err(CameraError::NotFound);
        }
        let mut camera = nokhwa::Camera::with_backend(
            CameraIndex::Index(index),
            RequestedFormat::new::<RgbFormat>(RequestedFormatType::None),
            ApiBackend::MediaFoundation,
        )
        .map_err(|error| open_error(&error))?;
        let offers: Vec<FormatOffer> = camera
            .compatible_camera_formats()
            .map_err(|error| open_error(&error))?
            .into_iter()
            .filter_map(offer_of)
            .collect();
        let chosen = choose_format(&offers, wanted).ok_or_else(|| {
            CameraError::Unavailable("the camera offers no capture format the app can read".into())
        })?;
        camera
            .set_camera_requset(RequestedFormat::new::<RgbFormat>(
                RequestedFormatType::Exact(camera_format_of(chosen)),
            ))
            .map_err(|error| open_error(&error))?;
        camera.open_stream().map_err(|error| open_error(&error))?;
        Ok(Self {
            camera,
            format: chosen.format,
        })
    }

    /// The format the camera films at.
    #[must_use]
    pub const fn format(&self) -> CaptureFormat {
        self.format
    }
}

impl Camera for Webcam {
    fn next_frame(&mut self) -> Result<Frame, CameraError> {
        let buffer = self.camera.frame().map_err(|error| read_error(&error))?;
        to_frame(&buffer)
    }
}

impl Drop for Webcam {
    fn drop(&mut self) {
        // Releasing the camera is best effort: there is nobody to report a failure to.
        let _ = self.camera.stop_stream();
    }
}

impl fmt::Debug for Webcam {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Webcam")
            .field("format", &self.format)
            .finish_non_exhaustive()
    }
}

/// The capture format and pixel encoding of a format the camera offers, or `None` for a
/// format with a zero size or frame rate, which no real camera offers.
fn offer_of(format: CameraFormat) -> Option<FormatOffer> {
    let encoding = match format.format() {
        FrameFormat::MJPEG => PixelEncoding::Mjpeg,
        FrameFormat::YUYV => PixelEncoding::Yuyv,
        FrameFormat::NV12 => PixelEncoding::Nv12,
        FrameFormat::GRAY => PixelEncoding::Gray,
        FrameFormat::RAWRGB => PixelEncoding::Rgb,
        FrameFormat::RAWBGR => PixelEncoding::Bgr,
    };
    let resolution = format.resolution();
    CaptureFormat::new(resolution.width(), resolution.height(), format.frame_rate())
        .ok()
        .map(|format| FormatOffer { format, encoding })
}

/// The `nokhwa` format of an offer.
fn camera_format_of(offer: FormatOffer) -> CameraFormat {
    let frame_format = match offer.encoding {
        PixelEncoding::Mjpeg => FrameFormat::MJPEG,
        PixelEncoding::Yuyv => FrameFormat::YUYV,
        PixelEncoding::Nv12 => FrameFormat::NV12,
        PixelEncoding::Gray => FrameFormat::GRAY,
        PixelEncoding::Rgb => FrameFormat::RAWRGB,
        PixelEncoding::Bgr => FrameFormat::RAWBGR,
    };
    CameraFormat::new(
        Resolution::new(offer.format.width(), offer.format.height()),
        frame_format,
        offer.format.frame_rate(),
    )
}

/// Converts a camera buffer to an RGB frame, in memory.
fn to_frame(buffer: &Buffer) -> Result<Frame, CameraError> {
    let resolution = buffer.resolution();
    let rgb = buffer
        .decode_image::<RgbFormat>()
        .map_err(|error| CameraError::Failed(error.to_string()))?;
    Frame::new(resolution.width(), resolution.height(), rgb.into_raw())
        .map_err(|error| CameraError::Failed(error.to_string()))
}

/// The camera error for a failure to open the camera.
fn open_error(error: &NokhwaError) -> CameraError {
    CameraError::Unavailable(error.to_string())
}

/// The camera error for a failure to read a frame.
fn read_error(error: &NokhwaError) -> CameraError {
    let detail = error.to_string();
    let upper = detail.to_ascii_uppercase();
    if DISCONNECTION_CODES.iter().any(|code| upper.contains(code)) {
        CameraError::Disconnected
    } else {
        CameraError::Failed(detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buffer(width: u32, height: u32, bytes: &[u8], format: FrameFormat) -> Buffer {
        Buffer::new(Resolution::new(width, height), bytes, format)
    }

    fn assert_close(actual: Option<[u8; 3]>, expected: [u8; 3]) {
        let actual = actual.unwrap();
        for (a, e) in actual.iter().zip(expected) {
            assert!(
                a.abs_diff(e) <= 3,
                "{actual:?} is not close to {expected:?}"
            );
        }
    }

    #[test]
    fn converts_an_nv12_frame_to_rgb() {
        // 2×2 pixels: four luma bytes, then one chroma pair for the whole block.
        let grey = buffer(2, 2, &[126, 126, 126, 126, 128, 128], FrameFormat::NV12);
        let frame = to_frame(&grey).unwrap();
        assert_eq!((frame.width(), frame.height()), (2, 2));
        assert_eq!(frame.pixels().len(), 12);
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_close(frame.pixel(x, y), [128, 128, 128]);
        }
    }

    #[test]
    fn keeps_the_brightness_of_each_nv12_pixel() {
        let dark_and_light = buffer(2, 2, &[16, 235, 16, 235, 128, 128], FrameFormat::NV12);
        let frame = to_frame(&dark_and_light).unwrap();
        assert_close(frame.pixel(0, 0), [0, 0, 0]);
        assert_close(frame.pixel(1, 0), [255, 255, 255]);
    }

    #[test]
    fn converts_a_yuyv_frame_to_rgb() {
        // 2×1 pixels: luma, chroma, luma, chroma.
        let grey = buffer(2, 1, &[126, 128, 126, 128], FrameFormat::YUYV);
        let frame = to_frame(&grey).unwrap();
        assert_eq!((frame.width(), frame.height()), (2, 1));
        assert_close(frame.pixel(1, 0), [128, 128, 128]);
    }

    #[test]
    fn swaps_the_channels_of_a_bgr_frame() {
        let blue = buffer(1, 1, &[255, 0, 0], FrameFormat::RAWBGR);
        assert_eq!(to_frame(&blue).unwrap().pixel(0, 0), Some([0, 0, 255]));
    }

    #[test]
    fn keeps_an_rgb_frame_as_it_is() {
        let red = buffer(1, 1, &[255, 0, 0], FrameFormat::RAWRGB);
        assert_eq!(to_frame(&red).unwrap().pixel(0, 0), Some([255, 0, 0]));
    }

    #[test]
    fn fails_on_a_truncated_buffer() {
        let truncated = buffer(4, 4, &[0; 5], FrameFormat::NV12);
        assert!(matches!(to_frame(&truncated), Err(CameraError::Failed(_))));
    }

    #[test]
    fn fails_on_an_nv12_frame_with_an_odd_size() {
        let odd = buffer(3, 3, &[0; 13], FrameFormat::NV12);
        assert!(matches!(to_frame(&odd), Err(CameraError::Failed(_))));
    }

    #[test]
    fn fails_on_motion_jpeg_without_a_decoder() {
        let jpeg = buffer(2, 2, &[0xFF, 0xD8, 0xFF, 0xD9], FrameFormat::MJPEG);
        assert!(matches!(to_frame(&jpeg), Err(CameraError::Failed(_))));
    }

    #[test]
    fn recognises_a_disconnected_device() {
        for detail in [
            "The video recording device is no longer present. (0xC00D3EA2)",
            "A device which does not exist was specified. (0x800701b1)",
            "The device is not connected. (0x8007048F)",
        ] {
            assert_eq!(
                read_error(&NokhwaError::ReadFrameError(detail.into())),
                CameraError::Disconnected,
                "{detail}"
            );
        }
    }

    #[test]
    fn reports_other_read_failures_with_their_explanation() {
        let error = read_error(&NokhwaError::ReadFrameError("No sample".into()));
        assert_eq!(
            error,
            CameraError::Failed("Could not capture frame: No sample".into())
        );
    }

    #[test]
    fn reports_an_open_failure_as_unavailable() {
        let error = open_error(&NokhwaError::OpenStreamError("in use".into()));
        assert_eq!(
            error,
            CameraError::Unavailable("Could not open device stream: in use".into())
        );
    }

    #[test]
    fn maps_every_offered_encoding_and_back() {
        for frame_format in [
            FrameFormat::MJPEG,
            FrameFormat::YUYV,
            FrameFormat::NV12,
            FrameFormat::GRAY,
            FrameFormat::RAWRGB,
            FrameFormat::RAWBGR,
        ] {
            let camera_format = CameraFormat::new_from(1280, 720, frame_format, 30);
            let offer = offer_of(camera_format).unwrap();
            assert_eq!(offer.format, CaptureFormat::HD_30);
            assert_eq!(camera_format_of(offer), camera_format);
        }
    }

    #[test]
    fn ignores_an_offer_with_a_zero_size_or_rate() {
        assert_eq!(
            offer_of(CameraFormat::new_from(0, 0, FrameFormat::NV12, 30)),
            None
        );
        assert_eq!(
            offer_of(CameraFormat::new_from(1280, 720, FrameFormat::NV12, 0)),
            None
        );
    }
}
