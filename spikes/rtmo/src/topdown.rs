//! Pure helpers for the top-down pipeline: YOLOX person detector + RTMPose.
//!
//! - Detector input: BGR, letterboxed (top-left) into a square, padding 114, no normalization.
//! - Pose input: each person crop (bbox padded ×1.25, aspect fixed to 192:256), RGB,
//!   normalized with ImageNet mean/std, CHW.
//! - Pose output: SimCC vectors per keypoint (`x`: 2×192 bins, `y`: 2×256 bins).

use crate::decode::{KEYPOINTS, Person};

pub const POSE_W: usize = 192;
pub const POSE_H: usize = 256;
pub const SIMCC_SPLIT: f32 = 2.0;
pub const BBOX_PADDING: f32 = 1.25;
const MEAN_RGB: [f32; 3] = [123.675, 116.28, 103.53];
const STD_RGB: [f32; 3] = [58.395, 57.12, 57.375];

/// A packed BGR frame.
#[derive(Debug, Clone, Copy)]
pub struct Frame<'a> {
    pub data: &'a [u8],
    pub width: usize,
    pub height: usize,
}

impl Frame<'_> {
    /// Bilinear sample of channel `c` at (x, y) in pixel coordinates; `None` outside the frame.
    fn sample(&self, x: f32, y: f32, c: usize) -> Option<f32> {
        if !(x >= 0.0 && y >= 0.0 && x <= (self.width - 1) as f32 && y <= (self.height - 1) as f32)
        {
            return None;
        }
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let px = |xx: usize, yy: usize| f32::from(self.data[(yy * self.width + xx) * 3 + c]);
        let top = px(x0, y0) * (1.0 - fx) + px(x1, y0) * fx;
        let bottom = px(x0, y1) * (1.0 - fx) + px(x1, y1) * fx;
        Some(top * (1.0 - fy) + bottom * fy)
    }
}

/// Letterboxes a BGR frame into a `size`×`size` CHW f32 buffer (top-left, padding 114).
/// Returns the scale factor applied to the frame.
pub fn detector_input(frame: Frame<'_>, size: usize, out: &mut [f32]) -> f32 {
    let scale = (size as f32 / frame.width as f32).min(size as f32 / frame.height as f32);
    let plane = size * size;
    out[..3 * plane].fill(114.0);
    let (sw, sh) = (
        ((frame.width as f32 * scale).round() as usize).min(size),
        ((frame.height as f32 * scale).round() as usize).min(size),
    );
    for v in 0..sh {
        for u in 0..sw {
            let (x, y) = (
                (u as f32 + 0.5) / scale - 0.5,
                (v as f32 + 0.5) / scale - 0.5,
            );
            let (x, y) = (
                x.clamp(0.0, (frame.width - 1) as f32),
                y.clamp(0.0, (frame.height - 1) as f32),
            );
            for c in 0..3 {
                out[c * plane + v * size + u] = frame.sample(x, y, c).unwrap_or(114.0);
            }
        }
    }
    scale
}

/// Crop region in frame pixels: center and size, with padding and the pose aspect ratio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crop {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
}

/// Turns a bbox (x1, y1, x2, y2 in pixels) into the RTMPose crop region.
pub fn crop_for_bbox(bbox: [f32; 4]) -> Crop {
    let (cx, cy) = ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
    let mut w = (bbox[2] - bbox[0]).abs().max(1.0) * BBOX_PADDING;
    let mut h = (bbox[3] - bbox[1]).abs().max(1.0) * BBOX_PADDING;
    let aspect = POSE_W as f32 / POSE_H as f32;
    if w > h * aspect {
        h = w / aspect;
    } else {
        w = h * aspect;
    }
    Crop { cx, cy, w, h }
}

/// Writes the crop as a normalized RGB CHW tensor of `POSE_W`×`POSE_H` into `out`.
/// Pixels outside the frame are black (0) before normalization, like mmpose.
pub fn pose_input(frame: Frame<'_>, crop: Crop, out: &mut [f32]) {
    let plane = POSE_W * POSE_H;
    let (x0, y0) = (crop.cx - crop.w / 2.0, crop.cy - crop.h / 2.0);
    let (sx, sy) = (crop.w / POSE_W as f32, crop.h / POSE_H as f32);
    for v in 0..POSE_H {
        for u in 0..POSE_W {
            let (x, y) = (
                x0 + (u as f32 + 0.5) * sx - 0.5,
                y0 + (v as f32 + 0.5) * sy - 0.5,
            );
            for (rgb, bgr) in [(0usize, 2usize), (1, 1), (2, 0)] {
                let value = frame.sample(x, y, bgr).unwrap_or(0.0);
                out[rgb * plane + v * POSE_W + u] = (value - MEAN_RGB[rgb]) / STD_RGB[rgb];
            }
        }
    }
}

/// Decodes the SimCC outputs of one person into keypoints in normalized frame coordinates.
pub fn decode_simcc(
    simcc_x: &[f32],
    simcc_y: &[f32],
    crop: Crop,
    frame_w: f32,
    frame_h: f32,
) -> Vec<[f32; 3]> {
    let bins_x = simcc_x.len() / KEYPOINTS;
    let bins_y = simcc_y.len() / KEYPOINTS;
    (0..KEYPOINTS)
        .map(|k| {
            let (ix, vx) = argmax(&simcc_x[k * bins_x..(k + 1) * bins_x]);
            let (iy, vy) = argmax(&simcc_y[k * bins_y..(k + 1) * bins_y]);
            let conf = vx.min(vy);
            if conf <= 0.0 || !conf.is_finite() {
                return [0.0, 0.0, 0.0];
            }
            let px = ix as f32 / SIMCC_SPLIT;
            let py = iy as f32 / SIMCC_SPLIT;
            let fx = crop.cx - crop.w / 2.0 + px / POSE_W as f32 * crop.w;
            let fy = crop.cy - crop.h / 2.0 + py / POSE_H as f32 * crop.h;
            [fx / frame_w, fy / frame_h, conf.clamp(0.0, 1.0)]
        })
        .collect()
}

/// Index and value of the maximum; (0, NEG_INFINITY) for an empty slice. NaN is ignored.
pub fn argmax(v: &[f32]) -> (usize, f32) {
    v.iter()
        .enumerate()
        .filter(|(_, x)| !x.is_nan())
        .fold((0, f32::NEG_INFINITY), |(bi, bv), (i, &x)| {
            if x > bv { (i, x) } else { (bi, bv) }
        })
}

/// Detections in detector-input pixels → people boxes in frame pixels, best first, at most `max`.
pub fn select_people(
    dets: &[f32],
    labels: &[i64],
    scale: f32,
    threshold: f32,
    max: usize,
) -> Vec<([f32; 4], f32)> {
    let mut out: Vec<([f32; 4], f32)> = dets
        .as_chunks::<5>()
        .0
        .iter()
        .zip(labels.iter().copied().chain(std::iter::repeat(0)))
        .filter(|(d, label)| *label == 0 && d[4].is_finite() && d[4] >= threshold)
        .map(|(d, _)| {
            (
                [d[0] / scale, d[1] / scale, d[2] / scale, d[3] / scale],
                d[4],
            )
        })
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.truncate(max);
    out
}

/// Builds a [`Person`] from a frame-pixel bbox and decoded keypoints.
pub fn person(
    bbox: [f32; 4],
    score: f32,
    keypoints: Vec<[f32; 3]>,
    frame_w: f32,
    frame_h: f32,
) -> Person {
    Person {
        bbox: [
            bbox[0] / frame_w,
            bbox[1] / frame_h,
            bbox[2] / frame_w,
            bbox[3] / frame_h,
        ],
        score,
        keypoints,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: usize, h: usize, bgr: [u8; 3]) -> Vec<u8> {
        bgr.iter().copied().cycle().take(w * h * 3).collect()
    }

    #[test]
    fn detector_input_letterboxes_landscape_frame() {
        let data = frame(8, 4, [10, 20, 30]);
        let mut out = vec![0.0; 3 * 4 * 4];
        let scale = detector_input(
            Frame {
                data: &data,
                width: 8,
                height: 4,
            },
            4,
            &mut out,
        );
        assert_eq!(scale, 0.5);
        // top half is the image (B plane = 10), bottom half is padding
        assert_eq!(out[0], 10.0);
        assert_eq!(out[16], 20.0);
        assert_eq!(out[2 * 16], 30.0);
        assert_eq!(out[3 * 4], 114.0);
    }

    #[test]
    fn detector_input_of_a_single_pixel_frame() {
        let data = frame(1, 1, [1, 2, 3]);
        let mut out = vec![0.0; 3 * 2 * 2];
        let scale = detector_input(
            Frame {
                data: &data,
                width: 1,
                height: 1,
            },
            2,
            &mut out,
        );
        assert_eq!(scale, 2.0);
        assert!(out[..4].iter().all(|&v| v == 1.0));
    }

    #[test]
    fn crop_widens_tall_boxes_to_pose_aspect() {
        let c = crop_for_bbox([100.0, 100.0, 140.0, 300.0]);
        assert_eq!((c.cx, c.cy), (120.0, 200.0));
        assert!((c.h - 250.0).abs() < 1e-3);
        assert!((c.w / c.h - 0.75).abs() < 1e-5);
    }

    #[test]
    fn crop_heightens_wide_boxes_to_pose_aspect() {
        let c = crop_for_bbox([0.0, 0.0, 300.0, 100.0]);
        assert!((c.w - 375.0).abs() < 1e-3);
        assert!((c.w / c.h - 0.75).abs() < 1e-5);
    }

    #[test]
    fn crop_of_degenerate_box_has_positive_size() {
        let c = crop_for_bbox([50.0, 50.0, 50.0, 50.0]);
        assert!(c.w > 0.0 && c.h > 0.0);
    }

    #[test]
    fn pose_input_normalizes_rgb_and_blacks_out_outside_pixels() {
        let data = frame(4, 4, [0, 0, 255]); // pure red in BGR
        let mut out = vec![0.0; 3 * POSE_W * POSE_H];
        // crop much larger than the frame, centered on it
        let crop = Crop {
            cx: 2.0,
            cy: 2.0,
            w: 300.0,
            h: 400.0,
        };
        pose_input(
            Frame {
                data: &data,
                width: 4,
                height: 4,
            },
            crop,
            &mut out,
        );
        let plane = POSE_W * POSE_H;
        let center = (POSE_H / 2) * POSE_W + POSE_W / 2;
        assert!(
            (out[center] - (255.0 - 123.675) / 58.395).abs() < 1e-3,
            "R inside"
        );
        assert!(
            (out[0] - (0.0 - 123.675) / 58.395).abs() < 1e-3,
            "outside is black"
        );
        assert!(
            (out[plane + center] - (0.0 - 116.28) / 57.12).abs() < 1e-3,
            "G inside"
        );
    }

    #[test]
    fn argmax_finds_peak_and_ignores_nan() {
        assert_eq!(argmax(&[0.1, 0.9, 0.3]), (1, 0.9));
        assert_eq!(argmax(&[f32::NAN, 0.2]), (1, 0.2));
        assert_eq!(argmax(&[]).0, 0);
        assert_eq!(argmax(&[0.5, 0.5]), (0, 0.5));
    }

    #[test]
    fn simcc_decodes_to_frame_coordinates() {
        let bins_x = POSE_W * 2;
        let bins_y = POSE_H * 2;
        let mut sx = vec![0.0; KEYPOINTS * bins_x];
        let mut sy = vec![0.0; KEYPOINTS * bins_y];
        for k in 0..KEYPOINTS {
            sx[k * bins_x + bins_x / 2] = 0.8; // center column
            sy[k * bins_y + bins_y / 2] = 0.6; // center row
        }
        let crop = Crop {
            cx: 500.0,
            cy: 300.0,
            w: 150.0,
            h: 200.0,
        };
        let kps = decode_simcc(&sx, &sy, crop, 1000.0, 600.0);
        assert_eq!(kps.len(), KEYPOINTS);
        assert!((kps[0][0] - 0.5).abs() < 1e-4 && (kps[0][1] - 0.5).abs() < 1e-4);
        assert_eq!(kps[0][2], 0.6, "confidence is the lower of the two peaks");
    }

    #[test]
    fn simcc_without_positive_peak_gives_invisible_keypoint() {
        let sx = vec![-1.0; KEYPOINTS * 4];
        let sy = vec![-1.0; KEYPOINTS * 4];
        let kps = decode_simcc(
            &sx,
            &sy,
            Crop {
                cx: 0.0,
                cy: 0.0,
                w: 1.0,
                h: 1.0,
            },
            10.0,
            10.0,
        );
        assert!(kps.iter().all(|k| k[2] == 0.0));
    }

    #[test]
    fn select_people_filters_sorts_scales_and_caps() {
        let dets = [
            0.0, 0.0, 10.0, 10.0, 0.4, //
            0.0, 0.0, 20.0, 20.0, 0.9, //
            0.0, 0.0, 30.0, 30.0, 0.95, // not a person
            0.0, 0.0, 40.0, 40.0, 0.1, // below threshold
        ];
        let labels = [0, 0, 3, 0];
        let p = select_people(&dets, &labels, 0.5, 0.3, 5);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].1, 0.9);
        assert_eq!(p[0].0, [0.0, 0.0, 40.0, 40.0]);
        assert_eq!(select_people(&dets, &labels, 0.5, 0.3, 1).len(), 1);
    }

    #[test]
    fn select_people_handles_missing_labels_and_empty_input() {
        assert!(select_people(&[], &[], 1.0, 0.3, 4).is_empty());
        let p = select_people(&[0.0, 0.0, 1.0, 1.0, 0.9], &[], 1.0, 0.3, 4);
        assert_eq!(p.len(), 1, "missing labels default to person");
    }

    #[test]
    fn person_is_normalized_by_frame_size() {
        let p = person([100.0, 50.0, 300.0, 250.0], 0.9, vec![], 1000.0, 500.0);
        assert_eq!(p.bbox, [0.1, 0.1, 0.3, 0.5]);
    }
}
