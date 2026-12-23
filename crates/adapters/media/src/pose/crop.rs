//! The pose model's side of the pre-processing: one crop of the frame per person.
//!
//! RTMPose looks at a 192×256 RGB image of one person, normalized with the ImageNet mean and
//! standard deviation. The crop is the person box enlarged by a padding and widened or
//! heightened to the 3:4 aspect ratio of that input.

use super::detection::PersonBox;
use super::image::Image;

/// The width of the pose model input, in pixels.
pub(crate) const POSE_INPUT_WIDTH: usize = 192;
/// The height of the pose model input, in pixels.
pub(crate) const POSE_INPUT_HEIGHT: usize = 256;
/// The number of values in the pose model input of one person: three planes.
pub(crate) const POSE_INPUT_LEN: usize = 3 * POSE_INPUT_WIDTH * POSE_INPUT_HEIGHT;

/// How much larger than the person box the crop is, on each axis.
const BOX_PADDING: f32 = 1.25;
/// The ImageNet mean of the red, green and blue values.
const MEAN: [f32; 3] = [123.675, 116.28, 103.53];
/// The ImageNet standard deviation of the red, green and blue values.
const STD: [f32; 3] = [58.395, 57.12, 57.375];

/// The region of the frame shown to the pose model for one person, in frame pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Crop {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl Crop {
    /// The crop for a person box: centred on it, padded, with the pose input aspect ratio.
    ///
    /// A degenerate box still gives a crop of at least one pixel.
    #[allow(clippy::cast_precision_loss)] // The input size is exact in f32.
    pub(crate) fn around(person: &PersonBox) -> Self {
        let aspect = POSE_INPUT_WIDTH as f32 / POSE_INPUT_HEIGHT as f32;
        let mut width = person.width().max(1.0) * BOX_PADDING;
        let mut height = person.height().max(1.0) * BOX_PADDING;
        if width > height * aspect {
            height = width / aspect;
        } else {
            width = height * aspect;
        }
        let centre_x = person.left + person.width() / 2.0;
        let centre_y = person.top + person.height() / 2.0;
        Self {
            left: centre_x - width / 2.0,
            top: centre_y - height / 2.0,
            width,
            height,
        }
    }

    /// The frame pixel shown at (`u`, `v`) of the pose input.
    ///
    /// The mapping is the affine warp of MMPose: the input's top-left pixel centre shows the
    /// crop's top-left corner.
    #[allow(clippy::cast_precision_loss)] // The input size is exact in f32.
    pub(crate) fn point_in_frame(&self, u: f32, v: f32) -> (f32, f32) {
        (
            self.left + u * self.width / POSE_INPUT_WIDTH as f32,
            self.top + v * self.height / POSE_INPUT_HEIGHT as f32,
        )
    }
}

/// Writes the pose input of `crop` into `out`: RGB planes one after the other (CHW), each value
/// normalized with the ImageNet mean and standard deviation. Pixels outside the frame are black.
#[allow(clippy::cast_precision_loss)] // The input size is exact in f32.
pub(crate) fn pose_input(image: Image<'_>, crop: &Crop, out: &mut [f32; POSE_INPUT_LEN]) {
    let plane = POSE_INPUT_WIDTH * POSE_INPUT_HEIGHT;
    for v in 0..POSE_INPUT_HEIGHT {
        for u in 0..POSE_INPUT_WIDTH {
            let (x, y) = crop.point_in_frame(u as f32, v as f32);
            let rgb = image.sample(x, y).unwrap_or([0.0; 3]);
            let at = v * POSE_INPUT_WIDTH + u;
            for channel in 0..3 {
                out[channel * plane + at] = (rgb[channel] - MEAN[channel]) / STD[channel];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::image::test_support::uniform;
    use super::*;

    fn person(left: f32, top: f32, right: f32, bottom: f32) -> PersonBox {
        PersonBox {
            left,
            top,
            right,
            bottom,
            score: 0.9,
        }
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-3,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn widens_a_tall_box_to_the_pose_aspect_ratio() {
        let crop = Crop::around(&person(100.0, 100.0, 140.0, 300.0));
        assert_close(crop.height, 250.0);
        assert_close(crop.width, 187.5);
        assert_close(crop.left + crop.width / 2.0, 120.0);
        assert_close(crop.top + crop.height / 2.0, 200.0);
    }

    #[test]
    fn heightens_a_wide_box_to_the_pose_aspect_ratio() {
        let crop = Crop::around(&person(0.0, 0.0, 300.0, 100.0));
        assert_close(crop.width, 375.0);
        assert_close(crop.height, 500.0);
    }

    #[test]
    fn gives_a_degenerate_box_a_positive_size() {
        let crop = Crop::around(&person(50.0, 50.0, 50.0, 50.0));
        assert!(crop.width > 0.0 && crop.height > 0.0);
        assert_close(crop.width / crop.height, 0.75);
    }

    #[test]
    fn maps_pose_input_pixels_back_to_frame_pixels() {
        let crop = Crop::around(&person(100.0, 100.0, 140.0, 300.0));
        let (x, y) = crop.point_in_frame(0.0, 0.0);
        assert_close(x, crop.left);
        assert_close(y, crop.top);
        let (x, y) = crop.point_in_frame(96.0, 128.0);
        assert_close(x, 120.0);
        assert_close(y, 200.0);
        let (x, y) = crop.point_in_frame(192.0, 256.0);
        assert_close(x, crop.left + crop.width);
        assert_close(y, crop.top + crop.height);
    }

    #[test]
    fn normalizes_rgb_with_the_imagenet_statistics() {
        let frame = uniform(400, 400, [255, 128, 0]);
        let crop = Crop::around(&person(100.0, 100.0, 300.0, 300.0));
        let mut out = vec![f32::NAN; POSE_INPUT_LEN];
        pose_input(
            Image::new(&frame),
            &crop,
            out.as_mut_slice().try_into().unwrap(),
        );
        let plane = POSE_INPUT_WIDTH * POSE_INPUT_HEIGHT;
        assert_close(out[0], (255.0 - 123.675) / 58.395);
        assert_close(out[plane], (128.0 - 116.28) / 57.12);
        assert_close(out[2 * plane], (0.0 - 103.53) / 57.375);
        assert!(out.iter().all(|value| value.is_finite()));
    }

    #[test]
    fn shows_black_outside_the_frame() {
        let frame = uniform(4, 4, [255, 255, 255]);
        let crop = Crop::around(&person(0.0, 0.0, 4.0, 4.0));
        let mut out = vec![0.0; POSE_INPUT_LEN];
        pose_input(
            Image::new(&frame),
            &crop,
            out.as_mut_slice().try_into().unwrap(),
        );
        let centre = (POSE_INPUT_HEIGHT / 2) * POSE_INPUT_WIDTH + POSE_INPUT_WIDTH / 2;
        assert_close(out[centre], (255.0 - 123.675) / 58.395);
        assert_close(out[0], (0.0 - 123.675) / 58.395);
    }
}
