//! Decoding of the pose model output into poses.
//!
//! RTMPose has a SimCC head: for each landmark it scores every horizontal and every vertical
//! position of its input, at twice the pixel resolution (the split ratio). The best horizontal
//! and vertical bins give the keypoint, the lower of their two scores its confidence.

use body::{Confidence, Keypoint, Landmark, Pose, PoseEstimatorError, Position};

use super::crop::Crop;

/// How many bins SimCC uses per pose input pixel.
const SPLIT_RATIO: f32 = 2.0;

/// Decodes the SimCC output of one person, shown to the model as `crop`, into a pose in
/// normalized image coordinates (both axes divided by `frame_height`).
///
/// Confidences are clamped into [0, 1]. A landmark with no positive or finite score gets
/// zero confidence.
///
/// # Errors
///
/// Returns [`PoseEstimatorError::Failed`] when either output is empty or does not hold the same
/// number of bins for every landmark.
pub(crate) fn decode_pose(
    simcc_x: &[f32],
    simcc_y: &[f32],
    crop: &Crop,
    frame_height: f32,
) -> Result<Pose, PoseEstimatorError> {
    let bins_x = bins_per_landmark(simcc_x, "simcc_x")?;
    let bins_y = bins_per_landmark(simcc_y, "simcc_y")?;
    Ok(Pose::from_fn(|landmark| {
        let row = |bins: usize| landmark.index() * bins..(landmark.index() + 1) * bins;
        let (column, score_x) = best_bin(&simcc_x[row(bins_x)]);
        let (line, score_y) = best_bin(&simcc_y[row(bins_y)]);
        let (x, y) = crop.point_in_frame(bin_to_pixel(column), bin_to_pixel(line));
        keypoint(x / frame_height, y / frame_height, score_x.min(score_y))
    }))
}

/// Decodes the SimCC output of a batch, one person per crop in the order of `crops`.
///
/// # Errors
///
/// Returns [`PoseEstimatorError::Failed`] when the outputs cannot be split evenly between the
/// crops, or when a person's output is invalid (see [`decode_pose`]).
pub(crate) fn decode_poses(
    simcc_x: &[f32],
    simcc_y: &[f32],
    crops: &[Crop],
    frame_height: f32,
) -> Result<Vec<Pose>, PoseEstimatorError> {
    if crops.is_empty() {
        return Ok(Vec::new());
    }
    let people = crops.len();
    let splits_evenly = |output: &[f32]| !output.is_empty() && output.len().is_multiple_of(people);
    if !(splits_evenly(simcc_x) && splits_evenly(simcc_y)) {
        return Err(PoseEstimatorError::Failed(format!(
            "the pose model gave {} and {} values for {people} people",
            simcc_x.len(),
            simcc_y.len()
        )));
    }
    simcc_x
        .chunks(simcc_x.len() / people)
        .zip(simcc_y.chunks(simcc_y.len() / people))
        .zip(crops)
        .map(|((x, y), crop)| decode_pose(x, y, crop, frame_height))
        .collect()
}

fn bins_per_landmark(output: &[f32], name: &str) -> Result<usize, PoseEstimatorError> {
    if output.is_empty() || !output.len().is_multiple_of(Landmark::COUNT) {
        return Err(PoseEstimatorError::Failed(format!(
            "{name} holds {} values, not a positive multiple of {}",
            output.len(),
            Landmark::COUNT
        )));
    }
    Ok(output.len() / Landmark::COUNT)
}

#[allow(clippy::cast_precision_loss)] // Bin indices are below a few thousand.
fn bin_to_pixel(bin: usize) -> f32 {
    bin as f32 / SPLIT_RATIO
}

/// The index and score of the best bin. NaN scores are ignored; with no other score the result
/// is the first bin with a negative infinite score. On ties the first bin wins.
fn best_bin(scores: &[f32]) -> (usize, f32) {
    scores
        .iter()
        .enumerate()
        .fold((0, f32::NEG_INFINITY), |best, (index, &score)| {
            if score > best.1 { (index, score) } else { best }
        })
}

/// A keypoint from raw numbers. A non-finite position, which only a broken model can give,
/// becomes an unseen keypoint at the origin.
fn keypoint(x: f32, y: f32, score: f32) -> Keypoint {
    let confidence = if score.is_nan() {
        Confidence::ZERO
    } else {
        Confidence::new(score.clamp(0.0, 1.0)).unwrap_or(Confidence::ZERO)
    };
    match Position::new(x, y) {
        Ok(position) => Keypoint::new(position, confidence),
        Err(_) => Keypoint::new(Position::ORIGIN, Confidence::ZERO),
    }
}

#[cfg(test)]
mod tests {
    use super::super::crop::{POSE_INPUT_HEIGHT, POSE_INPUT_WIDTH};
    use super::super::detection::PersonBox;
    use super::*;

    const BINS_X: usize = POSE_INPUT_WIDTH * 2;
    const BINS_Y: usize = POSE_INPUT_HEIGHT * 2;

    /// The crop of a 150×200 person box centred at (500, 300), padded to 187.5×250.
    fn crop() -> Crop {
        Crop::around(&PersonBox {
            left: 425.0,
            top: 200.0,
            right: 575.0,
            bottom: 400.0,
            score: 0.9,
        })
    }

    /// SimCC outputs with a single peak per landmark at the given bins and scores.
    fn outputs(peak_x: usize, score_x: f32, peak_y: usize, score_y: f32) -> (Vec<f32>, Vec<f32>) {
        let mut simcc_x = vec![0.0; Landmark::COUNT * BINS_X];
        let mut simcc_y = vec![0.0; Landmark::COUNT * BINS_Y];
        for landmark in 0..Landmark::COUNT {
            simcc_x[landmark * BINS_X + peak_x] = score_x;
            simcc_y[landmark * BINS_Y + peak_y] = score_y;
        }
        (simcc_x, simcc_y)
    }

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn maps_keypoints_back_to_frame_coordinates() {
        let (simcc_x, simcc_y) = outputs(BINS_X / 2, 0.8, BINS_Y / 2, 0.6);
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 600.0).unwrap();
        for (_, keypoint) in pose.keypoints() {
            // The centre of the crop, (500, 300), divided by the frame height.
            assert_close(keypoint.position().x(), 500.0 / 600.0);
            assert_close(keypoint.position().y(), 0.5);
        }
    }

    #[test]
    fn takes_the_lower_peak_as_confidence() {
        let (simcc_x, simcc_y) = outputs(0, 0.8, 0, 0.6);
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 600.0).unwrap();
        assert_close(pose.keypoint(Landmark::Nose).confidence().value(), 0.6);
    }

    #[test]
    fn decodes_each_landmark_from_its_own_row() {
        let (mut simcc_x, simcc_y) = outputs(0, 0.5, 0, 0.5);
        let wrist = Landmark::RightWrist.index() * BINS_X;
        simcc_x[wrist + BINS_X - 1] = 0.9;
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 600.0).unwrap();
        let left_edge = crop().point_in_frame(0.0, 0.0).0 / 600.0;
        let right_edge = crop().point_in_frame(191.5, 0.0).0 / 600.0;
        assert_close(pose.keypoint(Landmark::Nose).position().x(), left_edge);
        assert_close(
            pose.keypoint(Landmark::RightWrist).position().x(),
            right_edge,
        );
    }

    #[test]
    fn clamps_confidences_into_the_unit_interval() {
        let (simcc_x, simcc_y) = outputs(3, 1.7, 3, 1.2);
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 600.0).unwrap();
        assert_eq!(pose.keypoint(Landmark::Nose).confidence(), Confidence::FULL);
    }

    #[test]
    fn gives_zero_confidence_without_a_positive_peak() {
        let simcc_x = vec![-1.0; Landmark::COUNT * BINS_X];
        let simcc_y = vec![-2.0; Landmark::COUNT * BINS_Y];
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 600.0).unwrap();
        assert!(
            pose.keypoints()
                .all(|(_, keypoint)| keypoint.confidence() == Confidence::ZERO)
        );
    }

    #[test]
    fn ignores_nan_scores() {
        let (mut simcc_x, simcc_y) = outputs(10, 0.7, 10, 0.7);
        simcc_x[0] = f32::NAN;
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 600.0).unwrap();
        assert_close(pose.keypoint(Landmark::Nose).confidence().value(), 0.7);
        let all_nan = vec![f32::NAN; Landmark::COUNT * BINS_X];
        let pose = decode_pose(&all_nan, &simcc_y, &crop(), 600.0).unwrap();
        assert_eq!(pose.keypoint(Landmark::Nose).confidence(), Confidence::ZERO);
    }

    #[test]
    fn hides_keypoints_that_land_on_non_finite_positions() {
        let (simcc_x, simcc_y) = outputs(1, 0.9, 1, 0.9);
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 0.0).unwrap();
        let nose = pose.keypoint(Landmark::Nose);
        assert_eq!(nose.position(), Position::ORIGIN);
        assert_eq!(nose.confidence(), Confidence::ZERO);
    }

    #[test]
    fn accepts_any_number_of_bins_per_landmark() {
        let simcc_x = vec![0.5; Landmark::COUNT];
        let simcc_y = vec![0.5; Landmark::COUNT];
        let pose = decode_pose(&simcc_x, &simcc_y, &crop(), 600.0).unwrap();
        assert_close(pose.keypoint(Landmark::Nose).confidence().value(), 0.5);
    }

    #[test]
    fn rejects_outputs_that_do_not_cover_every_landmark() {
        let (simcc_x, simcc_y) = outputs(0, 0.5, 0, 0.5);
        for (x, y) in [
            (&simcc_x[..simcc_x.len() - 1], &simcc_y[..]),
            (&simcc_x[..], &[][..]),
        ] {
            assert!(matches!(
                decode_pose(x, y, &crop(), 600.0),
                Err(PoseEstimatorError::Failed(_))
            ));
        }
    }

    #[test]
    fn decodes_a_batch_one_person_per_crop_in_order() {
        let (first_x, first_y) = outputs(0, 0.9, 0, 0.9);
        let (second_x, second_y) = outputs(BINS_X - 1, 0.4, BINS_Y - 1, 0.4);
        let simcc_x = [first_x, second_x].concat();
        let simcc_y = [first_y, second_y].concat();
        let other = Crop::around(&PersonBox {
            left: 0.0,
            top: 0.0,
            right: 30.0,
            bottom: 40.0,
            score: 0.5,
        });
        let poses = decode_poses(&simcc_x, &simcc_y, &[crop(), other], 600.0).unwrap();
        assert_eq!(poses.len(), 2);
        let first = poses[0].keypoint(Landmark::Nose);
        let second = poses[1].keypoint(Landmark::Nose);
        assert_close(first.confidence().value(), 0.9);
        assert_close(
            first.position().x(),
            crop().point_in_frame(0.0, 0.0).0 / 600.0,
        );
        assert_close(second.confidence().value(), 0.4);
        assert_close(
            second.position().y(),
            other.point_in_frame(0.0, 255.5).1 / 600.0,
        );
    }

    #[test]
    fn decodes_an_empty_batch_to_no_poses() {
        assert_eq!(decode_poses(&[], &[], &[], 600.0).unwrap(), Vec::new());
    }

    #[test]
    fn rejects_a_batch_that_does_not_split_between_the_crops() {
        let (simcc_x, simcc_y) = outputs(0, 0.5, 0, 0.5);
        let three = [crop(), crop(), crop()];
        assert!(matches!(
            decode_poses(&simcc_x, &simcc_y, &three, 600.0),
            Err(PoseEstimatorError::Failed(_))
        ));
        assert!(matches!(
            decode_poses(&[], &[], &three, 600.0),
            Err(PoseEstimatorError::Failed(_))
        ));
    }

    #[test]
    fn finds_the_best_bin_and_prefers_the_first_on_ties() {
        assert_eq!(best_bin(&[0.1, 0.9, 0.3]), (1, 0.9));
        assert_eq!(best_bin(&[0.5, 0.5]), (0, 0.5));
        assert_eq!(best_bin(&[f32::NAN, 0.2]), (1, 0.2));
        assert_eq!(best_bin(&[]), (0, f32::NEG_INFINITY));
    }
}
