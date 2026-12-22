//! Spike metrics: timing statistics, primary-person tracking and motion energy.

use crate::decode::Person;

/// Minimum keypoint confidence for a keypoint to count in motion energy.
pub const MIN_KEYPOINT_CONFIDENCE: f32 = 0.3;

/// Percentile (0..=100) using nearest-rank on a copy of the samples. `None` when empty.
pub fn percentile(samples: &[f64], pct: f64) -> Option<f64> {
    let mut v: Vec<f64> = samples.iter().copied().filter(|x| x.is_finite()).collect();
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    let pct = pct.clamp(0.0, 100.0);
    let rank = ((pct / 100.0) * v.len() as f64).ceil() as usize;
    Some(v[rank.saturating_sub(1).min(v.len() - 1)])
}

/// Mean of the finite samples. `None` when there are none.
pub fn mean(samples: &[f64]) -> Option<f64> {
    let v: Vec<f64> = samples.iter().copied().filter(|x| x.is_finite()).collect();
    (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
}

/// Picks the "primary" person of a frame: the one closest to the previous primary
/// position, or the largest one when there is no previous position.
pub fn pick_primary(people: &[Person], previous: Option<(f32, f32)>) -> Option<&Person> {
    match previous {
        None => people.iter().max_by(|a, b| a.area().total_cmp(&b.area())),
        Some((px, py)) => people.iter().min_by(|a, b| {
            let da = dist2(a.center(), (px, py));
            let db = dist2(b.center(), (px, py));
            da.total_cmp(&db)
        }),
    }
}

fn dist2(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)
}

/// Mean displacement of keypoints confident in both poses, normalized by the
/// person's height. `None` if no keypoint is comparable or the height is zero.
pub fn motion_energy(prev: &Person, curr: &Person) -> Option<f32> {
    let h = curr.height().max(prev.height());
    if h <= f32::EPSILON {
        return None;
    }
    let moves: Vec<f32> = prev
        .keypoints
        .iter()
        .zip(&curr.keypoints)
        .filter(|(a, b)| a[2] >= MIN_KEYPOINT_CONFIDENCE && b[2] >= MIN_KEYPOINT_CONFIDENCE)
        .map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt() / h)
        .collect();
    (!moves.is_empty()).then(|| moves.iter().sum::<f32>() / moves.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(cx: f32, size: f32, kp_offset: f32, conf: f32) -> Person {
        Person {
            bbox: [cx - size / 2.0, 0.0, cx + size / 2.0, size],
            score: 0.9,
            keypoints: (0..17)
                .map(|k| [cx + kp_offset, k as f32 * 0.01, conf])
                .collect(),
        }
    }

    #[test]
    fn percentile_on_typical_samples() {
        let s = [5.0, 1.0, 3.0, 2.0, 4.0];
        assert_eq!(percentile(&s, 50.0), Some(3.0));
        assert_eq!(percentile(&s, 100.0), Some(5.0));
        assert_eq!(percentile(&s, 0.0), Some(1.0));
    }

    #[test]
    fn percentile_and_mean_of_empty_or_non_finite_samples_are_none() {
        assert_eq!(percentile(&[], 50.0), None);
        assert_eq!(percentile(&[f64::NAN], 50.0), None);
        assert_eq!(mean(&[]), None);
        assert_eq!(mean(&[f64::INFINITY]), None);
    }

    #[test]
    fn percentile_clamps_out_of_range_requests_and_ignores_nan() {
        let s = [1.0, f64::NAN, 2.0];
        assert_eq!(percentile(&s, 150.0), Some(2.0));
        assert_eq!(percentile(&s, -5.0), Some(1.0));
        assert_eq!(mean(&s), Some(1.5));
    }

    #[test]
    fn primary_is_largest_person_without_history() {
        let people = [person(0.2, 0.1, 0.0, 1.0), person(0.7, 0.4, 0.0, 1.0)];
        assert_eq!(pick_primary(&people, None).unwrap().center().0, 0.7);
    }

    #[test]
    fn primary_follows_previous_position_even_if_smaller() {
        let people = [person(0.2, 0.1, 0.0, 1.0), person(0.7, 0.4, 0.0, 1.0)];
        let p = pick_primary(&people, Some((0.25, 0.05))).unwrap();
        assert!((p.center().0 - 0.2).abs() < 1e-6);
    }

    #[test]
    fn no_primary_in_empty_frame() {
        assert!(pick_primary(&[], None).is_none());
        assert!(pick_primary(&[], Some((0.5, 0.5))).is_none());
    }

    #[test]
    fn still_person_has_zero_motion_energy() {
        let a = person(0.5, 0.5, 0.0, 1.0);
        assert_eq!(motion_energy(&a, &a), Some(0.0));
    }

    #[test]
    fn motion_energy_is_normalized_by_height() {
        let a = person(0.5, 0.5, 0.0, 1.0);
        let b = person(0.5, 0.5, 0.05, 1.0);
        let e = motion_energy(&a, &b).unwrap();
        assert!((e - 0.1).abs() < 1e-5, "{e}");
    }

    #[test]
    fn motion_energy_ignores_low_confidence_keypoints() {
        let a = person(0.5, 0.5, 0.0, 0.1);
        let b = person(0.5, 0.5, 0.2, 0.1);
        assert_eq!(motion_energy(&a, &b), None);
    }

    #[test]
    fn motion_energy_of_zero_height_people_is_none() {
        let a = person(0.5, 0.0, 0.0, 1.0);
        assert_eq!(motion_energy(&a, &a), None);
    }
}
