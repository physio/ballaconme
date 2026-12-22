//! An image from a reference video or the camera, held in memory.

use core::fmt;
use core::num::NonZeroU32;

/// One RGB image from a reference video or the camera, held in memory only.
///
/// Pixels are stored row by row from the top-left corner, three bytes per pixel in red, green,
/// blue order. A frame always has a positive width and height and exactly one triple per pixel.
///
/// Camera frames show minors: they must never be written to disk or sent over the network.
/// For that reason, and because a frame is large, its debug output shows only its size.
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    width: NonZeroU32,
    height: NonZeroU32,
    pixels: Vec<u8>,
}

impl Frame {
    /// The number of bytes of one pixel: red, green and blue.
    pub const BYTES_PER_PIXEL: usize = 3;

    /// Creates a frame from its size and its RGB pixels, row by row from the top-left corner.
    ///
    /// # Errors
    ///
    /// Returns [`FrameError::EmptySize`] when the width or the height is zero,
    /// [`FrameError::TooLarge`] when the size does not fit in memory, and
    /// [`FrameError::PixelCountMismatch`] when `pixels` does not hold exactly three bytes per pixel.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, FrameError> {
        let (Some(width), Some(height)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Err(FrameError::EmptySize);
        };
        let expected = usize::try_from(width.get())
            .ok()
            .zip(usize::try_from(height.get()).ok())
            .and_then(|(w, h)| w.checked_mul(h))
            .and_then(|count| count.checked_mul(Self::BYTES_PER_PIXEL))
            .ok_or(FrameError::TooLarge)?;
        if pixels.len() != expected {
            return Err(FrameError::PixelCountMismatch {
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// The width in pixels.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width.get()
    }

    /// The height in pixels.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height.get()
    }

    /// The RGB bytes, row by row from the top-left corner.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// The red, green and blue values of the pixel at column `x` and row `y`, or `None` when the
    /// pixel lies outside the frame.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        if x >= self.width() || y >= self.height() {
            return None;
        }
        let index = (usize::try_from(y).ok()? * usize::try_from(self.width()).ok()?
            + usize::try_from(x).ok()?)
            * Self::BYTES_PER_PIXEL;
        let rgb = self.pixels.get(index..index + Self::BYTES_PER_PIXEL)?;
        Some([rgb[0], rgb[1], rgb[2]])
    }

    /// Gives back the RGB bytes, for reuse as the buffer of the next frame.
    #[must_use]
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("width", &self.width())
            .field("height", &self.height())
            .finish_non_exhaustive()
    }
}

/// Why a frame could not be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The width or the height was zero.
    EmptySize,
    /// The width times the height does not fit in memory.
    TooLarge,
    /// The pixel buffer did not hold exactly three bytes per pixel.
    PixelCountMismatch {
        /// The number of bytes the size requires.
        expected: usize,
        /// The number of bytes received.
        actual: usize,
    },
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySize => write!(f, "a frame must have a positive width and height"),
            Self::TooLarge => write!(f, "the frame is too large to fit in memory"),
            Self::PixelCountMismatch { expected, actual } => write!(
                f,
                "the frame needs {expected} bytes of RGB pixels, got {actual}"
            ),
        }
    }
}

impl std::error::Error for FrameError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2×2 frame: red, green on the top row, blue, white on the bottom row.
    fn two_by_two() -> Frame {
        Frame::new(2, 2, vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]).unwrap()
    }

    #[test]
    fn holds_a_typical_frame() {
        let frame = two_by_two();
        assert_eq!(frame.width(), 2);
        assert_eq!(frame.height(), 2);
        assert_eq!(frame.pixels().len(), 12);
    }

    #[test]
    fn reads_pixels_row_by_row_from_the_top_left() {
        let frame = two_by_two();
        assert_eq!(frame.pixel(0, 0), Some([255, 0, 0]));
        assert_eq!(frame.pixel(1, 0), Some([0, 255, 0]));
        assert_eq!(frame.pixel(0, 1), Some([0, 0, 255]));
        assert_eq!(frame.pixel(1, 1), Some([255, 255, 255]));
    }

    #[test]
    fn has_no_pixel_outside_the_frame() {
        let frame = two_by_two();
        assert_eq!(frame.pixel(2, 0), None);
        assert_eq!(frame.pixel(0, 2), None);
        assert_eq!(frame.pixel(u32::MAX, u32::MAX), None);
    }

    #[test]
    fn accepts_a_single_pixel() {
        let frame = Frame::new(1, 1, vec![1, 2, 3]).unwrap();
        assert_eq!(frame.pixel(0, 0), Some([1, 2, 3]));
    }

    #[test]
    fn rejects_a_zero_width_or_height() {
        assert_eq!(Frame::new(0, 2, vec![]), Err(FrameError::EmptySize));
        assert_eq!(Frame::new(2, 0, vec![]), Err(FrameError::EmptySize));
        assert_eq!(Frame::new(0, 0, vec![]), Err(FrameError::EmptySize));
    }

    #[test]
    fn rejects_a_buffer_that_is_too_short_or_too_long() {
        assert_eq!(
            Frame::new(2, 1, vec![0; 5]),
            Err(FrameError::PixelCountMismatch {
                expected: 6,
                actual: 5
            })
        );
        assert_eq!(
            Frame::new(2, 1, vec![0; 7]),
            Err(FrameError::PixelCountMismatch {
                expected: 6,
                actual: 7
            })
        );
    }

    #[test]
    fn rejects_an_empty_buffer_for_a_real_size() {
        assert_eq!(
            Frame::new(1, 1, Vec::new()),
            Err(FrameError::PixelCountMismatch {
                expected: 3,
                actual: 0
            })
        );
    }

    #[test]
    #[cfg(target_pointer_width = "32")]
    fn rejects_a_size_that_does_not_fit_in_memory() {
        assert_eq!(
            Frame::new(u32::MAX, u32::MAX, Vec::new()),
            Err(FrameError::TooLarge)
        );
    }

    #[test]
    fn gives_back_its_buffer_for_reuse() {
        let pixels = two_by_two().into_pixels();
        assert_eq!(pixels.len(), 12);
    }

    #[test]
    fn shows_only_its_size_when_debugged() {
        let debug = format!("{:?}", two_by_two());
        assert_eq!(debug, "Frame { width: 2, height: 2, .. }");
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            FrameError::EmptySize.to_string(),
            "a frame must have a positive width and height"
        );
        assert_eq!(
            FrameError::TooLarge.to_string(),
            "the frame is too large to fit in memory"
        );
        assert_eq!(
            FrameError::PixelCountMismatch {
                expected: 6,
                actual: 5
            }
            .to_string(),
            "the frame needs 6 bytes of RGB pixels, got 5"
        );
    }
}
