//! Skeleton rendering for visual inspection of the spike results (local files only).

use crate::decode::Person;
use image::{Rgb, RgbImage};
use imageproc::drawing::{draw_filled_circle_mut, draw_hollow_rect_mut, draw_line_segment_mut};
use imageproc::rect::Rect;

/// COCO limbs as pairs of keypoint indices.
pub const LIMBS: [(usize, usize); 16] = [
    (5, 7),
    (7, 9),
    (6, 8),
    (8, 10),
    (5, 6),
    (5, 11),
    (6, 12),
    (11, 12),
    (11, 13),
    (13, 15),
    (12, 14),
    (14, 16),
    (0, 1),
    (0, 2),
    (1, 3),
    (2, 4),
];

const PALETTE: [[u8; 3]; 6] = [
    [255, 64, 64],
    [64, 200, 255],
    [255, 200, 0],
    [120, 255, 120],
    [255, 120, 255],
    [255, 255, 255],
];

/// Draws people onto an image of `w`×`h` pixels showing the whole source frame.
pub fn draw_people(img: &mut RgbImage, people: &[Person], min_conf: f32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    for (i, p) in people.iter().enumerate() {
        let c = Rgb(PALETTE[i % PALETTE.len()]);
        let x = (p.bbox[0] * w).max(0.0) as i32;
        let y = (p.bbox[1] * h).max(0.0) as i32;
        let bw = ((p.bbox[2] - p.bbox[0]) * w).max(1.0) as u32;
        let bh = ((p.bbox[3] - p.bbox[1]) * h).max(1.0) as u32;
        draw_hollow_rect_mut(img, Rect::at(x, y).of_size(bw, bh), c);
        for &(a, b) in &LIMBS {
            let (ka, kb) = (p.keypoints[a], p.keypoints[b]);
            if ka[2] >= min_conf && kb[2] >= min_conf {
                draw_line_segment_mut(img, (ka[0] * w, ka[1] * h), (kb[0] * w, kb[1] * h), c);
                draw_line_segment_mut(
                    img,
                    (ka[0] * w + 1.0, ka[1] * h),
                    (kb[0] * w + 1.0, kb[1] * h),
                    c,
                );
            }
        }
        for k in &p.keypoints {
            if k[2] >= min_conf {
                draw_filled_circle_mut(img, ((k[0] * w) as i32, (k[1] * h) as i32), 3, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(conf: f32) -> Person {
        Person {
            bbox: [0.25, 0.25, 0.75, 0.75],
            score: 0.9,
            keypoints: (0..17)
                .map(|k| [0.3 + k as f32 * 0.02, 0.5, conf])
                .collect(),
        }
    }

    #[test]
    fn draws_confident_skeleton_pixels() {
        let mut img = RgbImage::new(100, 100);
        draw_people(&mut img, &[person(0.9)], 0.3);
        assert_ne!(img.get_pixel(30, 50), &Rgb([0, 0, 0]));
    }

    #[test]
    fn skips_low_confidence_keypoints_but_draws_box() {
        let mut img = RgbImage::new(100, 100);
        draw_people(&mut img, &[person(0.1)], 0.3);
        assert_eq!(img.get_pixel(30, 50), &Rgb([0, 0, 0]));
        assert_ne!(img.get_pixel(25, 25), &Rgb([0, 0, 0]));
    }

    #[test]
    fn people_partly_outside_the_frame_do_not_panic() {
        let mut img = RgbImage::new(50, 50);
        let mut p = person(0.9);
        p.bbox = [-0.5, -0.5, 1.5, 1.5];
        p.keypoints[0] = [2.0, -1.0, 0.9];
        draw_people(&mut img, &[p], 0.3);
    }

    #[test]
    fn no_people_leave_image_untouched() {
        let mut img = RgbImage::new(10, 10);
        draw_people(&mut img, &[], 0.3);
        assert!(img.pixels().all(|p| *p == Rgb([0, 0, 0])));
    }
}
