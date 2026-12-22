//! Letterbox geometry: how a source frame is fitted into the square model input.
//!
//! RTMO expects a `size`×`size` image. The source frame is scaled to fit,
//! keeping its aspect ratio, and placed in the top-left corner; the rest is padding.

use anyhow::{Result, bail};

/// Mapping between source frame coordinates and model input coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Letterbox {
    pub src_w: u32,
    pub src_h: u32,
    pub size: u32,
    pub scale: f32,
}

impl Letterbox {
    /// Builds the letterbox for a source frame of `src_w`×`src_h` into a `size`×`size` input.
    pub fn new(src_w: u32, src_h: u32, size: u32) -> Result<Self> {
        if src_w == 0 || src_h == 0 || size == 0 {
            bail!("invalid letterbox dimensions {src_w}x{src_h} -> {size}");
        }
        let scale = (size as f32 / src_w as f32).min(size as f32 / src_h as f32);
        Ok(Self {
            src_w,
            src_h,
            size,
            scale,
        })
    }

    /// Width and height of the scaled frame inside the model input (always ≥ 1).
    pub fn scaled_dims(&self) -> (u32, u32) {
        let w = ((self.src_w as f32 * self.scale).round() as u32).clamp(1, self.size);
        let h = ((self.src_h as f32 * self.scale).round() as u32).clamp(1, self.size);
        (w, h)
    }

    /// Maps a point in model input pixels to normalized source coordinates (0..1 inside the frame).
    pub fn to_normalized(self, x: f32, y: f32) -> (f32, f32) {
        (
            x / (self.src_w as f32 * self.scale),
            y / (self.src_h as f32 * self.scale),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landscape_hd_frame_is_scaled_by_width() {
        let lb = Letterbox::new(1280, 720, 640).unwrap();
        assert!((lb.scale - 0.5).abs() < 1e-6);
        assert_eq!(lb.scaled_dims(), (640, 360));
    }

    #[test]
    fn portrait_frame_is_scaled_by_height() {
        let lb = Letterbox::new(720, 1280, 640).unwrap();
        assert_eq!(lb.scaled_dims(), (360, 640));
    }

    #[test]
    fn square_frame_fills_the_input() {
        let lb = Letterbox::new(640, 640, 640).unwrap();
        assert_eq!(lb.scaled_dims(), (640, 640));
        assert_eq!(lb.to_normalized(640.0, 640.0), (1.0, 1.0));
    }

    #[test]
    fn maps_input_pixels_back_to_normalized_frame_coordinates() {
        let lb = Letterbox::new(1280, 720, 640).unwrap();
        assert_eq!(lb.to_normalized(320.0, 180.0), (0.5, 0.5));
        assert_eq!(lb.to_normalized(0.0, 0.0), (0.0, 0.0));
    }

    #[test]
    fn points_in_the_padding_map_outside_the_unit_square() {
        let lb = Letterbox::new(1280, 720, 640).unwrap();
        let (_, y) = lb.to_normalized(0.0, 500.0);
        assert!(y > 1.0);
    }

    #[test]
    fn rejects_zero_dimensions() {
        assert!(Letterbox::new(0, 720, 640).is_err());
        assert!(Letterbox::new(1280, 0, 640).is_err());
        assert!(Letterbox::new(1280, 720, 0).is_err());
    }

    #[test]
    fn extreme_aspect_ratio_keeps_at_least_one_pixel() {
        let lb = Letterbox::new(100_000, 1, 640).unwrap();
        assert_eq!(lb.scaled_dims(), (640, 1));
    }
}
