//! Capture formats, and how the webcam adapter picks one among those a camera offers.

use core::fmt;

/// The size and frame rate at which a camera films.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CaptureFormat {
    width: u32,
    height: u32,
    frame_rate: u32,
}

impl CaptureFormat {
    /// The format the app asks for: 1280×720 at 30 frames per second.
    pub const HD_30: Self = Self {
        width: 1280,
        height: 720,
        frame_rate: 30,
    };

    /// A format of `width`×`height` pixels at `frame_rate` frames per second.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidCaptureFormat`] when any of them is zero.
    pub const fn new(
        width: u32,
        height: u32,
        frame_rate: u32,
    ) -> Result<Self, InvalidCaptureFormat> {
        if width == 0 || height == 0 || frame_rate == 0 {
            return Err(InvalidCaptureFormat);
        }
        Ok(Self {
            width,
            height,
            frame_rate,
        })
    }

    /// The width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// The height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// The frames per second.
    #[must_use]
    pub const fn frame_rate(&self) -> u32 {
        self.frame_rate
    }
}

impl fmt::Display for CaptureFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} at {} fps",
            self.width, self.height, self.frame_rate
        )
    }
}

/// A capture format needs a positive width, height and frame rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidCaptureFormat;

impl fmt::Display for InvalidCaptureFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a capture format needs a positive width, height and frame rate"
        )
    }
}

impl std::error::Error for InvalidCaptureFormat {}

/// How a camera encodes the pixels of a frame, the cheapest to turn into RGB first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum PixelEncoding {
    /// Packed RGB: no conversion.
    Rgb,
    /// Packed BGR: a channel swap.
    Bgr,
    /// Planar luma with interleaved half-resolution chroma (4:2:0).
    Nv12,
    /// Packed luma and chroma (4:2:2).
    Yuyv,
    /// Luma only: the people are found in grey.
    Gray,
    /// Motion JPEG. Not read yet: it needs a JPEG decoder.
    Mjpeg,
}

impl PixelEncoding {
    /// Whether the adapter can turn this encoding into RGB.
    pub(crate) const fn is_readable(self) -> bool {
        !matches!(self, Self::Mjpeg)
    }
}

/// One capture format a camera offers, with its pixel encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FormatOffer {
    pub(crate) format: CaptureFormat,
    pub(crate) encoding: PixelEncoding,
}

/// The lowest frame rate that still follows a dance smoothly. A slower format is chosen only
/// when the camera offers nothing faster.
const SMOOTH_FRAME_RATE: u32 = 20;

/// Picks the offer closest to `wanted` among the readable ones, or `None` when none is
/// readable.
///
/// In order of importance: a smooth frame rate (at least 20 fps, so that 480p at 30 fps beats
/// 720p at 10 fps: latency matters more than detail), then the height closest to the wanted
/// one, then the closest width, then the closest frame rate, then the cheapest encoding.
pub(crate) fn choose_format(offers: &[FormatOffer], wanted: CaptureFormat) -> Option<FormatOffer> {
    offers
        .iter()
        .filter(|offer| offer.encoding.is_readable())
        .min_by_key(|offer| {
            let format = offer.format;
            (
                format.frame_rate < SMOOTH_FRAME_RATE.min(wanted.frame_rate),
                format.height.abs_diff(wanted.height),
                format.width.abs_diff(wanted.width),
                format.frame_rate.abs_diff(wanted.frame_rate),
                offer.encoding,
            )
        })
        .copied()
}

/// The name to show for the camera at `index` (0 is the first one), whose operating system
/// name is `reported`: that name without surrounding blanks, or "Camera 1", "Camera 2"… when
/// the operating system gives none.
#[must_use]
pub fn camera_name(reported: &str, index: usize) -> String {
    let name = reported.trim();
    if name.is_empty() {
        format!("Camera {}", index.saturating_add(1))
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(width: u32, height: u32, frame_rate: u32, encoding: PixelEncoding) -> FormatOffer {
        FormatOffer {
            format: CaptureFormat::new(width, height, frame_rate).unwrap(),
            encoding,
        }
    }

    /// What a typical laptop webcam offers through Media Foundation.
    fn laptop_webcam() -> Vec<FormatOffer> {
        let mut offers = Vec::new();
        for (width, height) in [(640, 360), (640, 480), (848, 480), (960, 540), (1280, 720)] {
            offers.push(offer(width, height, 30, PixelEncoding::Mjpeg));
            offers.push(offer(width, height, 30, PixelEncoding::Nv12));
        }
        offers
    }

    #[test]
    fn picks_720p_at_30_fps_when_offered() {
        assert_eq!(
            choose_format(&laptop_webcam(), CaptureFormat::HD_30),
            Some(offer(1280, 720, 30, PixelEncoding::Nv12))
        );
    }

    #[test]
    fn skips_formats_it_cannot_read() {
        let offers = [
            offer(1280, 720, 30, PixelEncoding::Mjpeg),
            offer(640, 480, 30, PixelEncoding::Yuyv),
        ];
        assert_eq!(
            choose_format(&offers, CaptureFormat::HD_30),
            Some(offer(640, 480, 30, PixelEncoding::Yuyv))
        );
    }

    #[test]
    fn finds_nothing_when_only_unreadable_formats_are_offered() {
        let offers = [offer(1280, 720, 30, PixelEncoding::Mjpeg)];
        assert_eq!(choose_format(&offers, CaptureFormat::HD_30), None);
    }

    #[test]
    fn finds_nothing_among_no_offers() {
        assert_eq!(choose_format(&[], CaptureFormat::HD_30), None);
    }

    #[test]
    fn prefers_a_smooth_frame_rate_over_a_closer_size() {
        // A USB 2 webcam sends uncompressed 720p only at 10 fps.
        let offers = [
            offer(1280, 720, 10, PixelEncoding::Yuyv),
            offer(640, 480, 30, PixelEncoding::Yuyv),
        ];
        assert_eq!(
            choose_format(&offers, CaptureFormat::HD_30),
            Some(offer(640, 480, 30, PixelEncoding::Yuyv))
        );
    }

    #[test]
    fn takes_a_slow_format_when_nothing_faster_is_offered() {
        let offers = [
            offer(1280, 720, 10, PixelEncoding::Yuyv),
            offer(640, 480, 15, PixelEncoding::Yuyv),
        ];
        assert_eq!(
            choose_format(&offers, CaptureFormat::HD_30),
            Some(offer(1280, 720, 10, PixelEncoding::Yuyv))
        );
    }

    #[test]
    fn falls_back_to_the_closest_size() {
        let offers = [
            offer(640, 480, 30, PixelEncoding::Nv12),
            offer(1920, 1080, 30, PixelEncoding::Nv12),
            offer(960, 540, 30, PixelEncoding::Nv12),
        ];
        assert_eq!(
            choose_format(&offers, CaptureFormat::HD_30),
            Some(offer(960, 540, 30, PixelEncoding::Nv12))
        );
    }

    #[test]
    fn prefers_the_closest_width_at_the_same_height() {
        let offers = [
            offer(960, 720, 30, PixelEncoding::Nv12),
            offer(1280, 720, 30, PixelEncoding::Nv12),
        ];
        assert_eq!(
            choose_format(&offers, CaptureFormat::HD_30),
            Some(offer(1280, 720, 30, PixelEncoding::Nv12))
        );
    }

    #[test]
    fn prefers_the_closest_frame_rate_at_the_same_size() {
        let offers = [
            offer(1280, 720, 60, PixelEncoding::Nv12),
            offer(1280, 720, 30, PixelEncoding::Nv12),
            offer(1280, 720, 24, PixelEncoding::Nv12),
        ];
        assert_eq!(
            choose_format(&offers, CaptureFormat::HD_30),
            Some(offer(1280, 720, 30, PixelEncoding::Nv12))
        );
    }

    #[test]
    fn prefers_the_cheapest_encoding_at_the_same_format() {
        let offers = [
            offer(1280, 720, 30, PixelEncoding::Gray),
            offer(1280, 720, 30, PixelEncoding::Yuyv),
            offer(1280, 720, 30, PixelEncoding::Nv12),
        ];
        assert_eq!(
            choose_format(&offers, CaptureFormat::HD_30),
            Some(offer(1280, 720, 30, PixelEncoding::Nv12))
        );
    }

    #[test]
    fn accepts_a_slow_frame_rate_when_that_is_what_is_wanted() {
        let wanted = CaptureFormat::new(640, 480, 10).unwrap();
        let offers = [
            offer(640, 480, 10, PixelEncoding::Nv12),
            offer(640, 480, 30, PixelEncoding::Nv12),
        ];
        assert_eq!(
            choose_format(&offers, wanted),
            Some(offer(640, 480, 10, PixelEncoding::Nv12))
        );
    }

    #[test]
    fn rejects_a_format_with_a_zero_part() {
        assert_eq!(CaptureFormat::new(0, 720, 30), Err(InvalidCaptureFormat));
        assert_eq!(CaptureFormat::new(1280, 0, 30), Err(InvalidCaptureFormat));
        assert_eq!(CaptureFormat::new(1280, 720, 0), Err(InvalidCaptureFormat));
        assert_eq!(
            InvalidCaptureFormat.to_string(),
            "a capture format needs a positive width, height and frame rate"
        );
    }

    #[test]
    fn describes_a_format() {
        let format = CaptureFormat::new(1, 1, 1).unwrap();
        assert_eq!(
            (format.width(), format.height(), format.frame_rate()),
            (1, 1, 1)
        );
        assert_eq!(CaptureFormat::HD_30.to_string(), "1280x720 at 30 fps");
    }

    #[test]
    fn reads_every_encoding_but_motion_jpeg() {
        for encoding in [
            PixelEncoding::Rgb,
            PixelEncoding::Bgr,
            PixelEncoding::Nv12,
            PixelEncoding::Yuyv,
            PixelEncoding::Gray,
        ] {
            assert!(encoding.is_readable(), "{encoding:?}");
        }
        assert!(!PixelEncoding::Mjpeg.is_readable());
    }

    #[test]
    fn names_a_camera_as_the_operating_system_does() {
        assert_eq!(camera_name("Integrated Webcam", 0), "Integrated Webcam");
        assert_eq!(camera_name("  USB Camera \n", 3), "USB Camera");
    }

    #[test]
    fn names_a_camera_without_a_reported_name_by_its_position() {
        assert_eq!(camera_name("", 0), "Camera 1");
        assert_eq!(camera_name("   ", 1), "Camera 2");
        assert_eq!(
            camera_name("", usize::MAX),
            format!("Camera {}", usize::MAX)
        );
    }
}
