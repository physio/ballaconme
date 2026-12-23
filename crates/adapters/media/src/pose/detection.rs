//! The person detector's side of the pipeline: its input tensor and the person boxes it finds.
//!
//! The YOLOX detector expects a square BGR image with values in [0, 255]: the frame is scaled
//! to fit, keeping its aspect ratio, placed at the top-left corner, and the rest is padded with
//! grey 114 (a letterbox). It reports boxes in the pixels of that input.

use core::num::NonZeroUsize;

use body::PoseEstimatorError;

use super::config::DetectionThreshold;
use super::image::Image;

/// The value of the padding around the letterboxed frame.
const PADDING: f32 = 114.0;

/// The class index of a person in the detector output.
const PERSON_CLASS: i64 = 0;

/// Boxes overlapping a more confident one by more than this intersection over union are
/// duplicates of it (the value of the MMPose pipeline).
const NMS_IOU_THRESHOLD: f32 = 0.65;

/// Writes the detector input for `image` into `out`: a `size`×`size` letterbox, BGR planes one
/// after the other (CHW). Returns the scale from frame pixels to input pixels.
///
/// Resizing follows the bilinear convention, as the detector was trained with it.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // Image sizes are far below 2^24, so they convert to f32 exactly.
pub(crate) fn detector_input(image: Image<'_>, size: NonZeroUsize, out: &mut Vec<f32>) -> f32 {
    let size = size.get();
    let plane = size * size;
    let (width, height) = (image.width() as f32, image.height() as f32);
    let scale = (size as f32 / width).min(size as f32 / height);
    let scaled_width = ((width * scale).round() as usize).clamp(1, size);
    let scaled_height = ((height * scale).round() as usize).clamp(1, size);
    out.clear();
    out.resize(3 * plane, PADDING);
    for v in 0..scaled_height {
        let y = ((v as f32 + 0.5) / scale - 0.5).clamp(0.0, height - 1.0);
        for u in 0..scaled_width {
            let x = ((u as f32 + 0.5) / scale - 0.5).clamp(0.0, width - 1.0);
            let [red, green, blue] = image.sample(x, y).unwrap_or([PADDING; 3]);
            let at = v * size + u;
            out[at] = blue;
            out[plane + at] = green;
            out[2 * plane + at] = red;
        }
    }
    scale
}

/// A person found by the person detector: a box in frame pixels and the detector's score.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PersonBox {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub score: f32,
}

impl PersonBox {
    /// The width in frame pixels.
    pub(crate) fn width(&self) -> f32 {
        self.right - self.left
    }

    /// The height in frame pixels.
    pub(crate) fn height(&self) -> f32 {
        self.bottom - self.top
    }

    fn area(&self) -> f32 {
        self.width().max(0.0) * self.height().max(0.0)
    }

    /// The intersection over union with another box, in [0, 1].
    fn overlap(&self, other: &Self) -> f32 {
        let width = (self.right.min(other.right) - self.left.max(other.left)).max(0.0);
        let height = (self.bottom.min(other.bottom) - self.top.max(other.top)).max(0.0);
        let intersection = width * height;
        let union = self.area() + other.area() - intersection;
        if union > 0.0 {
            intersection / union
        } else {
            0.0
        }
    }
}

/// What the detector reported for one frame, and how to read it.
pub(crate) struct Detections<'a> {
    /// Five numbers per box: left, top, right, bottom in input pixels, then the score.
    pub boxes: &'a [f32],
    /// The class of each box.
    pub labels: &'a [i64],
    /// The scale from frame pixels to input pixels, as returned by [`detector_input`].
    pub scale: f32,
}

/// The people among the detections: person boxes reaching the threshold, in frame pixels and
/// clipped to the frame, without duplicates, the most confident first, at most `max_people`.
///
/// # Errors
///
/// Returns [`PoseEstimatorError::Failed`] when the detections are not five numbers per box with
/// one label per box, or when the scale is not positive.
pub(crate) fn select_people(
    detections: &Detections<'_>,
    frame_width: f32,
    frame_height: f32,
    threshold: DetectionThreshold,
    max_people: NonZeroUsize,
) -> Result<Vec<PersonBox>, PoseEstimatorError> {
    let Detections {
        boxes,
        labels,
        scale,
    } = *detections;
    if boxes.len() % 5 != 0 || boxes.len() / 5 != labels.len() {
        return Err(PoseEstimatorError::Failed(format!(
            "the detector gave {} numbers for {} labels, expected five per label",
            boxes.len(),
            labels.len()
        )));
    }
    if !(scale.is_finite() && scale > 0.0) {
        return Err(PoseEstimatorError::Failed(format!(
            "invalid letterbox scale {scale}"
        )));
    }
    let mut candidates: Vec<PersonBox> = boxes
        .as_chunks::<5>()
        .0
        .iter()
        .zip(labels)
        .filter(|&(numbers, &label)| {
            label == PERSON_CLASS
                && threshold.admits(numbers[4])
                && numbers.iter().all(|value| value.is_finite())
        })
        .map(|(numbers, _)| PersonBox {
            left: (numbers[0] / scale).clamp(0.0, frame_width),
            top: (numbers[1] / scale).clamp(0.0, frame_height),
            right: (numbers[2] / scale).clamp(0.0, frame_width),
            bottom: (numbers[3] / scale).clamp(0.0, frame_height),
            score: numbers[4],
        })
        .filter(|person| person.width() > 0.0 && person.height() > 0.0)
        .collect();
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut people: Vec<PersonBox> = Vec::new();
    for candidate in candidates {
        if people.len() == max_people.get() {
            break;
        }
        if people
            .iter()
            .all(|kept| kept.overlap(&candidate) <= NMS_IOU_THRESHOLD)
        {
            people.push(candidate);
        }
    }
    Ok(people)
}

#[cfg(test)]
mod tests {
    use super::super::image::test_support::uniform;
    use super::*;

    fn size(value: usize) -> NonZeroUsize {
        NonZeroUsize::new(value).unwrap()
    }

    fn threshold(value: f32) -> DetectionThreshold {
        DetectionThreshold::new(value).unwrap()
    }

    #[test]
    fn letterboxes_a_landscape_frame_at_the_top() {
        let frame = uniform(8, 4, [30, 20, 10]);
        let mut out = Vec::new();
        let scale = detector_input(Image::new(&frame), size(4), &mut out);
        assert!((scale - 0.5).abs() < f32::EPSILON);
        assert_eq!(out.len(), 3 * 16);
        // Rows 0 and 1 hold the frame, rows 2 and 3 are padding.
        assert_eq!(&out[0..8], &[10.0; 8], "blue plane comes first");
        assert_eq!(&out[16..24], &[20.0; 8], "then the green plane");
        assert_eq!(&out[32..40], &[30.0; 8], "then the red plane");
        assert_eq!(&out[8..16], &[PADDING; 8]);
        assert_eq!(&out[40..48], &[PADDING; 8]);
    }

    #[test]
    fn letterboxes_a_portrait_frame_at_the_left() {
        let frame = uniform(2, 4, [1, 2, 3]);
        let mut out = Vec::new();
        let scale = detector_input(Image::new(&frame), size(8), &mut out);
        assert!((scale - 2.0).abs() < f32::EPSILON);
        let row = &out[0..8];
        assert_eq!(&row[0..4], &[3.0; 4]);
        assert_eq!(&row[4..8], &[PADDING; 4]);
    }

    #[test]
    fn scales_a_single_pixel_up_to_the_whole_input() {
        let frame = uniform(1, 1, [7, 8, 9]);
        let mut out = vec![0.0; 5];
        let scale = detector_input(Image::new(&frame), size(3), &mut out);
        assert!((scale - 3.0).abs() < f32::EPSILON);
        assert_eq!(out.len(), 27);
        assert!(
            out[..9]
                .iter()
                .all(|&value| (value - 9.0).abs() < f32::EPSILON)
        );
    }

    #[test]
    fn keeps_at_least_one_row_for_an_extreme_aspect_ratio() {
        let frame = uniform(1000, 1, [0, 0, 0]);
        let mut out = Vec::new();
        detector_input(Image::new(&frame), size(10), &mut out);
        assert_eq!(&out[0..10], &[0.0; 10]);
        assert_eq!(&out[10..20], &[PADDING; 10]);
    }

    #[test]
    fn interpolates_when_shrinking_the_frame() {
        // Black, black, white: shrunk to two pixels, the second one samples x = 1.75.
        let frame = body::Frame::new(3, 1, [[0; 3], [0; 3], [255; 3]].concat()).unwrap();
        let mut out = Vec::new();
        detector_input(Image::new(&frame), size(2), &mut out);
        assert!(out[0].abs() < 1e-3);
        assert!((out[1] - 191.25).abs() < 1e-3);
    }

    fn detections<'a>(boxes: &'a [f32], labels: &'a [i64], scale: f32) -> Detections<'a> {
        Detections {
            boxes,
            labels,
            scale,
        }
    }

    fn select(boxes: &[f32], labels: &[i64], max: usize) -> Vec<PersonBox> {
        select_people(
            &detections(boxes, labels, 0.5),
            1000.0,
            1000.0,
            threshold(0.3),
            size(max),
        )
        .unwrap()
    }

    #[test]
    fn keeps_confident_people_in_frame_pixels_best_first() {
        let boxes = [
            0.0, 0.0, 10.0, 20.0, 0.4, //
            100.0, 100.0, 120.0, 150.0, 0.9, //
        ];
        let people = select(&boxes, &[0, 0], 5);
        assert_eq!(people.len(), 2);
        assert_eq!(
            people[0],
            PersonBox {
                left: 200.0,
                top: 200.0,
                right: 240.0,
                bottom: 300.0,
                score: 0.9
            }
        );
        assert!((people[1].score - 0.4).abs() < f32::EPSILON);
    }

    #[test]
    fn drops_other_classes_and_unconfident_boxes() {
        let boxes = [
            0.0, 0.0, 10.0, 10.0, 0.95, // a chair
            0.0, 0.0, 10.0, 10.0, 0.1, // not sure enough
            0.0, 0.0, 10.0, 10.0, 0.3, // exactly at the threshold
        ];
        let people = select(&boxes, &[56, 0, 0], 5);
        assert_eq!(people.len(), 1);
        assert!((people[0].score - 0.3).abs() < f32::EPSILON);
    }

    #[test]
    fn drops_boxes_with_non_finite_numbers() {
        let boxes = [
            0.0,
            0.0,
            f32::NAN,
            10.0,
            0.9,
            0.0,
            0.0,
            10.0,
            10.0,
            f32::NAN,
            f32::NEG_INFINITY,
            0.0,
            10.0,
            10.0,
            0.9,
        ];
        assert_eq!(select(&boxes, &[0, 0, 0], 5), Vec::new());
    }

    #[test]
    fn clips_boxes_to_the_frame_and_drops_empty_ones() {
        let boxes = [
            -50.0, -50.0, 600.0, 600.0, 0.9, // larger than the frame
            600.0, 0.0, 700.0, 100.0, 0.8, // entirely to the right of it
            10.0, 10.0, 10.0, 50.0, 0.7, // zero width
        ];
        let people = select(&boxes, &[0, 0, 0], 5);
        assert_eq!(people.len(), 1);
        assert_eq!(
            (
                people[0].left,
                people[0].top,
                people[0].right,
                people[0].bottom
            ),
            (0.0, 0.0, 1000.0, 1000.0)
        );
    }

    #[test]
    fn suppresses_duplicate_boxes_of_the_same_person() {
        let boxes = [
            0.0, 0.0, 100.0, 200.0, 0.8, //
            2.0, 2.0, 100.0, 200.0, 0.9, // the same person, more confident
            50.0, 0.0, 150.0, 200.0, 0.7, // a neighbour overlapping by a third
        ];
        let people = select(&boxes, &[0, 0, 0], 5);
        let scores: Vec<f32> = people.iter().map(|person| person.score).collect();
        assert_eq!(scores, vec![0.9, 0.7]);
    }

    #[test]
    fn keeps_at_most_the_most_confident_people() {
        let boxes = [
            0.0, 0.0, 10.0, 10.0, 0.5, //
            20.0, 0.0, 30.0, 10.0, 0.9, //
            40.0, 0.0, 50.0, 10.0, 0.7, //
        ];
        let scores: Vec<f32> = select(&boxes, &[0, 0, 0], 2)
            .iter()
            .map(|person| person.score)
            .collect();
        assert_eq!(scores, vec![0.9, 0.7]);
    }

    #[test]
    fn finds_nobody_in_empty_detections() {
        assert_eq!(select(&[], &[], 5), Vec::new());
    }

    #[test]
    fn rejects_detections_of_the_wrong_shape() {
        let result = select_people(
            &detections(&[0.0, 0.0, 1.0, 1.0], &[0], 1.0),
            10.0,
            10.0,
            threshold(0.3),
            size(1),
        );
        assert!(matches!(result, Err(PoseEstimatorError::Failed(_))));
        let result = select_people(
            &detections(&[0.0, 0.0, 1.0, 1.0, 0.9], &[0, 0], 1.0),
            10.0,
            10.0,
            threshold(0.3),
            size(1),
        );
        assert!(matches!(result, Err(PoseEstimatorError::Failed(_))));
    }

    #[test]
    fn rejects_an_invalid_scale() {
        for scale in [0.0, -1.0, f32::NAN] {
            let result = select_people(
                &detections(&[], &[], scale),
                10.0,
                10.0,
                threshold(0.3),
                size(1),
            );
            assert!(matches!(result, Err(PoseEstimatorError::Failed(_))));
        }
    }

    #[test]
    fn measures_overlap_as_intersection_over_union() {
        let a = PersonBox {
            left: 0.0,
            top: 0.0,
            right: 2.0,
            bottom: 2.0,
            score: 1.0,
        };
        let b = PersonBox { left: 1.0, ..a };
        let far = PersonBox {
            left: 5.0,
            right: 6.0,
            ..a
        };
        let point = PersonBox {
            right: 0.0,
            bottom: 0.0,
            ..a
        };
        assert!((a.overlap(&a) - 1.0).abs() < f32::EPSILON);
        assert!((a.overlap(&b) - 0.5).abs() < f32::EPSILON);
        assert!(a.overlap(&far).abs() < f32::EPSILON);
        assert!(point.overlap(&point).abs() < f32::EPSILON);
    }
}
