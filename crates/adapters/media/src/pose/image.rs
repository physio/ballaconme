//! Bilinear sampling of a frame, the building block of both model inputs.

use body::Frame;

/// A frame seen as a grid of RGB pixels that can be sampled between pixel centres.
///
/// Pixel centres lie at integer coordinates: the top-left pixel is at (0, 0).
#[derive(Clone, Copy)]
pub(crate) struct Image<'a> {
    pixels: &'a [u8],
    width: usize,
    height: usize,
}

impl<'a> Image<'a> {
    /// A view of the pixels of `frame`.
    pub(crate) fn new(frame: &'a Frame) -> Self {
        Self {
            pixels: frame.pixels(),
            // A frame's pixels are in memory, so its size fits in `usize`.
            width: usize::try_from(frame.width()).unwrap_or(usize::MAX),
            height: usize::try_from(frame.height()).unwrap_or(usize::MAX),
        }
    }

    /// The width in pixels.
    pub(crate) const fn width(&self) -> usize {
        self.width
    }

    /// The height in pixels.
    pub(crate) const fn height(&self) -> usize {
        self.height
    }

    /// The red, green and blue values at (`x`, `y`), interpolated between the four nearest
    /// pixel centres.
    ///
    /// Gives `None` outside the rectangle spanned by the pixel centres, and for NaN.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )] // Coordinates are checked to lie inside the frame before the casts.
    pub(crate) fn sample(&self, x: f32, y: f32) -> Option<[f32; 3]> {
        let (max_x, max_y) = ((self.width - 1) as f32, (self.height - 1) as f32);
        if !((0.0..=max_x).contains(&x) && (0.0..=max_y).contains(&y)) {
            return None;
        }
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let pixel = |px: usize, py: usize| {
            let start = (py * self.width + px) * Frame::BYTES_PER_PIXEL;
            let rgb = &self.pixels[start..start + Frame::BYTES_PER_PIXEL];
            [f32::from(rgb[0]), f32::from(rgb[1]), f32::from(rgb[2])]
        };
        let (top_left, top_right) = (pixel(x0, y0), pixel(x1, y0));
        let (bottom_left, bottom_right) = (pixel(x0, y1), pixel(x1, y1));
        Some(std::array::from_fn(|c| {
            let top = top_left[c] + (top_right[c] - top_left[c]) * fx;
            let bottom = bottom_left[c] + (bottom_right[c] - bottom_left[c]) * fx;
            top + (bottom - top) * fy
        }))
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use body::Frame;

    /// A frame of `width` × `height` pixels, all of the colour `rgb`.
    pub fn uniform(width: u32, height: u32, rgb: [u8; 3]) -> Frame {
        let count = usize::try_from(width * height).unwrap();
        Frame::new(width, height, rgb.repeat(count)).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::uniform;
    use super::*;

    /// A 2×2 frame: black, white on the top row, red, blue on the bottom row.
    fn two_by_two() -> Frame {
        Frame::new(2, 2, vec![0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 255]).unwrap()
    }

    #[test]
    fn samples_exact_pixel_centres() {
        let frame = two_by_two();
        let image = Image::new(&frame);
        assert_eq!(image.sample(0.0, 0.0), Some([0.0, 0.0, 0.0]));
        assert_eq!(image.sample(1.0, 0.0), Some([255.0, 255.0, 255.0]));
        assert_eq!(image.sample(0.0, 1.0), Some([255.0, 0.0, 0.0]));
        assert_eq!(image.sample(1.0, 1.0), Some([0.0, 0.0, 255.0]));
    }

    #[test]
    fn interpolates_between_pixel_centres() {
        let frame = two_by_two();
        let image = Image::new(&frame);
        assert_eq!(image.sample(0.5, 0.0), Some([127.5, 127.5, 127.5]));
        assert_eq!(image.sample(0.5, 0.5), Some([127.5, 63.75, 127.5]));
    }

    #[test]
    fn has_no_sample_outside_the_pixel_centres() {
        let frame = two_by_two();
        let image = Image::new(&frame);
        assert_eq!(image.sample(-0.01, 0.0), None);
        assert_eq!(image.sample(0.0, 1.01), None);
        assert_eq!(image.sample(f32::NAN, 0.0), None);
        assert_eq!(image.sample(0.0, f32::INFINITY), None);
    }

    #[test]
    fn samples_a_single_pixel_frame_only_at_its_centre() {
        let frame = uniform(1, 1, [1, 2, 3]);
        let image = Image::new(&frame);
        assert_eq!(image.sample(0.0, 0.0), Some([1.0, 2.0, 3.0]));
        assert_eq!(image.sample(0.5, 0.0), None);
        assert_eq!((image.width(), image.height()), (1, 1));
    }
}
