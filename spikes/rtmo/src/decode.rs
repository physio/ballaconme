//! Decoding of the RTMO end2end ONNX outputs.
//!
//! - `dets`: `[1, N, 5]` = x1, y1, x2, y2, score (model input pixels)
//! - `keypoints`: `[1, N, 17, 3]` = x, y, score (model input pixels)

use crate::geometry::Letterbox;
use anyhow::{Result, bail};
use serde::Serialize;

pub const KEYPOINTS: usize = 17;

/// One detected person, in normalized source-frame coordinates.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Person {
    /// x1, y1, x2, y2
    pub bbox: [f32; 4],
    pub score: f32,
    /// x, y, confidence for the 17 COCO keypoints.
    pub keypoints: Vec<[f32; 3]>,
}

impl Person {
    pub fn center(&self) -> (f32, f32) {
        (
            (self.bbox[0] + self.bbox[2]) / 2.0,
            (self.bbox[1] + self.bbox[3]) / 2.0,
        )
    }

    pub fn area(&self) -> f32 {
        (self.bbox[2] - self.bbox[0]).max(0.0) * (self.bbox[3] - self.bbox[1]).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.bbox[3] - self.bbox[1]).max(0.0)
    }

    /// Mean keypoint confidence.
    pub fn mean_keypoint_score(&self) -> f32 {
        if self.keypoints.is_empty() {
            return 0.0;
        }
        self.keypoints.iter().map(|k| k[2]).sum::<f32>() / self.keypoints.len() as f32
    }
}

/// Decodes the raw outputs, keeping people whose detection score is at least `threshold`.
pub fn decode(
    dets_shape: &[i64],
    dets: &[f32],
    kps_shape: &[i64],
    kps: &[f32],
    letterbox: &Letterbox,
    threshold: f32,
) -> Result<Vec<Person>> {
    if dets_shape.len() != 3 || dets_shape[2] != 5 {
        bail!("unexpected dets shape {dets_shape:?}");
    }
    if kps_shape.len() != 4 || kps_shape[2] != KEYPOINTS as i64 || kps_shape[3] != 3 {
        bail!("unexpected keypoints shape {kps_shape:?}");
    }
    let n = dets_shape[1];
    if n != kps_shape[1] {
        bail!(
            "dets and keypoints disagree on person count: {n} vs {}",
            kps_shape[1]
        );
    }
    let n = usize::try_from(n)?;
    if dets.len() < n * 5 || kps.len() < n * KEYPOINTS * 3 {
        bail!("output buffers shorter than their shapes");
    }

    let mut people = Vec::new();
    for i in 0..n {
        let d = &dets[i * 5..i * 5 + 5];
        let score = d[4];
        if !score.is_finite() || score < threshold {
            continue;
        }
        let (x1, y1) = letterbox.to_normalized(d[0], d[1]);
        let (x2, y2) = letterbox.to_normalized(d[2], d[3]);
        let base = i * KEYPOINTS * 3;
        let keypoints = (0..KEYPOINTS)
            .map(|k| {
                let p = &kps[base + k * 3..base + k * 3 + 3];
                let (x, y) = letterbox.to_normalized(p[0], p[1]);
                [x, y, p[2].clamp(0.0, 1.0)]
            })
            .collect();
        people.push(Person {
            bbox: [x1, y1, x2, y2],
            score,
            keypoints,
        });
    }
    Ok(people)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lb() -> Letterbox {
        Letterbox::new(1280, 720, 640).unwrap()
    }

    fn outputs(scores: &[f32]) -> (Vec<i64>, Vec<f32>, Vec<i64>, Vec<f32>) {
        let n = scores.len();
        let mut dets = Vec::new();
        let mut kps = Vec::new();
        for (i, s) in scores.iter().enumerate() {
            let off = i as f32 * 100.0;
            dets.extend_from_slice(&[off, 0.0, off + 64.0, 180.0, *s]);
            for k in 0..KEYPOINTS {
                kps.extend_from_slice(&[off + k as f32, 90.0, 0.8]);
            }
        }
        (vec![1, n as i64, 5], dets, vec![1, n as i64, 17, 3], kps)
    }

    #[test]
    fn decodes_confident_people_in_normalized_coordinates() {
        let (ds, d, ks, k) = outputs(&[0.9]);
        let people = decode(&ds, &d, &ks, &k, &lb(), 0.3).unwrap();
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].bbox, [0.0, 0.0, 0.1, 0.5]);
        assert_eq!(people[0].keypoints.len(), KEYPOINTS);
        assert_eq!(people[0].keypoints[0], [0.0, 0.25, 0.8]);
    }

    #[test]
    fn drops_people_below_threshold_and_keeps_order() {
        let (ds, d, ks, k) = outputs(&[0.9, 0.1, 0.5]);
        let people = decode(&ds, &d, &ks, &k, &lb(), 0.3).unwrap();
        assert_eq!(
            people.iter().map(|p| p.score).collect::<Vec<_>>(),
            vec![0.9, 0.5]
        );
    }

    #[test]
    fn keeps_person_exactly_at_threshold() {
        let (ds, d, ks, k) = outputs(&[0.3]);
        assert_eq!(decode(&ds, &d, &ks, &k, &lb(), 0.3).unwrap().len(), 1);
    }

    #[test]
    fn no_detections_yield_no_people() {
        let (ds, d, ks, k) = outputs(&[]);
        assert!(decode(&ds, &d, &ks, &k, &lb(), 0.3).unwrap().is_empty());
    }

    #[test]
    fn nan_scores_are_dropped() {
        let (ds, d, ks, k) = outputs(&[f32::NAN]);
        assert!(decode(&ds, &d, &ks, &k, &lb(), 0.3).unwrap().is_empty());
    }

    #[test]
    fn keypoint_confidence_is_clamped_to_unit_interval() {
        let (ds, d, ks, mut k) = outputs(&[0.9]);
        k[2] = 1.7;
        k[5] = -0.2;
        let p = &decode(&ds, &d, &ks, &k, &lb(), 0.3).unwrap()[0];
        assert_eq!(p.keypoints[0][2], 1.0);
        assert_eq!(p.keypoints[1][2], 0.0);
    }

    #[test]
    fn rejects_unexpected_shapes() {
        let (_, d, ks, k) = outputs(&[0.9]);
        assert!(decode(&[1, 1, 4], &d, &ks, &k, &lb(), 0.3).is_err());
        let (ds, d, _, k) = outputs(&[0.9]);
        assert!(decode(&ds, &d, &[1, 1, 26, 3], &k, &lb(), 0.3).is_err());
    }

    #[test]
    fn rejects_mismatched_person_counts_and_short_buffers() {
        let (_, d, ks, k) = outputs(&[0.9]);
        assert!(decode(&[1, 2, 5], &d, &ks, &k, &lb(), 0.3).is_err());
        let (ds, d, ks, k) = outputs(&[0.9]);
        assert!(decode(&ds, &d[..3], &ks, &k, &lb(), 0.3).is_err());
    }

    #[test]
    fn person_geometry_helpers() {
        let p = Person {
            bbox: [0.2, 0.1, 0.4, 0.9],
            score: 1.0,
            keypoints: vec![[0.0, 0.0, 0.5]; 2],
        };
        let (cx, cy) = p.center();
        assert!((cx - 0.3).abs() < 1e-6 && (cy - 0.5).abs() < 1e-6);
        assert!((p.area() - 0.16).abs() < 1e-6);
        assert!((p.height() - 0.8).abs() < 1e-6);
        assert_eq!(p.mean_keypoint_score(), 0.5);
    }

    #[test]
    fn degenerate_person_has_zero_area_and_score() {
        let p = Person {
            bbox: [0.5, 0.5, 0.4, 0.4],
            score: 1.0,
            keypoints: vec![],
        };
        assert_eq!(p.area(), 0.0);
        assert_eq!(p.height(), 0.0);
        assert_eq!(p.mean_keypoint_score(), 0.0);
    }
}
