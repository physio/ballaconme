//! The box spanned by the reliable keypoints of a pose, and the most prominent person.

use crate::{Confidence, Landmark, Pose, Position};

/// The box spanned by the reliable keypoints of a pose, in normalized image coordinates.
///
/// Its diagonal is the **body size**: motion measured in body sizes does not depend on how far
/// a person stands from the camera. A box of a single reliable keypoint, or of keypoints on one
/// line, has no area but exists.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyBox {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl BodyBox {
    /// The box spanned by the keypoints of `pose` reliable under `threshold`, or `None` when
    /// none is reliable.
    #[must_use]
    pub fn of(pose: &Pose, threshold: Confidence) -> Option<Self> {
        let mut reliable = Landmark::ALL
            .iter()
            .filter_map(|&landmark| pose.reliable_position(landmark, threshold));
        let first = reliable.next()?;
        let mut body_box = Self {
            left: first.x(),
            top: first.y(),
            right: first.x(),
            bottom: first.y(),
        };
        for position in reliable {
            body_box.left = body_box.left.min(position.x());
            body_box.right = body_box.right.max(position.x());
            body_box.top = body_box.top.min(position.y());
            body_box.bottom = body_box.bottom.max(position.y());
        }
        Some(body_box)
    }

    /// The smallest x of the box.
    #[must_use]
    pub const fn left(self) -> f32 {
        self.left
    }

    /// The smallest y of the box.
    #[must_use]
    pub const fn top(self) -> f32 {
        self.top
    }

    /// The largest x of the box.
    #[must_use]
    pub const fn right(self) -> f32 {
        self.right
    }

    /// The largest y of the box.
    #[must_use]
    pub const fn bottom(self) -> f32 {
        self.bottom
    }

    /// The width of the box. Infinite for keypoints absurdly far apart.
    #[must_use]
    pub fn width(self) -> f32 {
        self.right - self.left
    }

    /// The height of the box. Infinite for keypoints absurdly far apart.
    #[must_use]
    pub fn height(self) -> f32 {
        self.bottom - self.top
    }

    /// The area of the box. Zero for a point or a line; NaN when one side is infinite and the
    /// other zero.
    #[must_use]
    pub fn area(self) -> f32 {
        self.width() * self.height()
    }

    /// The diagonal of the box: the body size.
    #[must_use]
    pub fn diagonal(self) -> f32 {
        self.width().hypot(self.height())
    }

    /// The centre of the box.
    #[must_use]
    pub fn centre(self) -> Position {
        Position::new(self.left, self.top)
            .and_then(|corner| Ok(corner.midpoint(Position::new(self.right, self.bottom)?)))
            .unwrap_or(Position::ORIGIN)
    }

    /// Whether `position` lies inside the box or on its edge.
    #[must_use]
    pub fn contains(self, position: Position) -> bool {
        (self.left..=self.right).contains(&position.x())
            && (self.top..=self.bottom).contains(&position.y())
    }

    /// The share of this box's area that lies inside `other`, in [0, 1]: 1 for a box inside
    /// `other`, 0 for boxes apart, and 0 when this box has no area or is not finite.
    #[must_use]
    pub fn share_within(self, other: Self) -> f32 {
        let share = self.intersection(other) / self.area();
        if self.area() > 0.0 && share.is_finite() {
            share.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// The area the two boxes have in common.
    fn intersection(self, other: Self) -> f32 {
        let width = self.right.min(other.right) - self.left.max(other.left);
        let height = self.bottom.min(other.bottom) - self.top.max(other.top);
        width.max(0.0) * height.max(0.0)
    }

    /// The intersection over union of the two boxes, in [0, 1]: 1 for the same box, 0 for boxes
    /// apart, and 0 when the union has no area or is not finite.
    #[must_use]
    pub fn intersection_over_union(self, other: Self) -> f32 {
        let intersection = self.intersection(other);
        let union = self.area() + other.area() - intersection;
        let ratio = intersection / union;
        if union > 0.0 && ratio.is_finite() {
            ratio.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

/// Picks the most prominent person: the one whose reliable keypoints span the largest box,
/// by area.
///
/// It assigns the player in a round of one player, and prefers the person in front of the
/// camera over small background figures. It does not follow anyone from frame to frame.
///
/// A person whose reliable keypoints span no area (fewer than two, or all on one line) is
/// never picked. Ties go to the first person in the list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MostProminentPerson {
    threshold: Confidence,
}

impl MostProminentPerson {
    /// The rule that trusts only keypoints reliable under the pose model's `threshold`.
    #[must_use]
    pub const fn new(threshold: Confidence) -> Self {
        Self { threshold }
    }

    /// The confidence threshold that makes a keypoint reliable.
    #[must_use]
    pub const fn threshold(self) -> Confidence {
        self.threshold
    }

    /// The area of the body box of `pose`, or zero without a reliable keypoint.
    fn prominence(self, pose: &Pose) -> f32 {
        BodyBox::of(pose, self.threshold).map_or(0.0, BodyBox::area)
    }

    /// The index of the most prominent person among `people`, or `None` when nobody's
    /// reliable keypoints span an area. Ties go to the first person.
    #[must_use]
    pub fn most_prominent(self, people: &[Pose]) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for (index, person) in people.iter().enumerate() {
            let prominence = self.prominence(person);
            // NaN, from an absurd keypoint far outside the frame, is never above zero.
            let is_candidate = prominence > 0.0;
            let beats_best = best.is_none_or(|(best_prominence, _)| prominence > best_prominence);
            if is_candidate && beats_best {
                best = Some((prominence, index));
            }
        }
        best.map(|(_, index)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Keypoint;
    use crate::test_support::threshold;

    /// A pose whose only reliable keypoints are at `positions`.
    fn pose_reliable_at(positions: &[(f32, f32)]) -> Pose {
        Pose::from_fn(|landmark| {
            let (x, y, confidence) = positions
                .get(landmark.index())
                .map_or((0.5, 0.5, 0.0), |&(x, y)| (x, y, 0.9));
            Keypoint::from_raw(x, y, confidence).unwrap()
        })
    }

    /// A pose with every keypoint reliable, spanning the box from `(left, top)` to
    /// `(right, bottom)`.
    fn pose_spanning(left: f32, top: f32, right: f32, bottom: f32) -> Pose {
        pose_reliable_at(&[(left, top), (right, bottom), (left, bottom)])
    }

    fn box_of(pose: &Pose) -> BodyBox {
        BodyBox::of(pose, threshold()).unwrap()
    }

    #[test]
    fn spans_the_reliable_keypoints() {
        let body_box = box_of(&pose_reliable_at(&[(0.1, 0.2), (0.5, 0.2), (0.3, 1.2)]));
        assert_eq!(
            (
                body_box.left(),
                body_box.top(),
                body_box.right(),
                body_box.bottom()
            ),
            (0.1, 0.2, 0.5, 1.2)
        );
        assert!((body_box.width() - 0.4).abs() < 1e-6);
        assert!((body_box.height() - 1.0).abs() < 1e-6);
        assert!((body_box.area() - 0.4).abs() < 1e-6);
        assert!((body_box.diagonal() - 0.4_f32.hypot(1.0)).abs() < 1e-6);
        assert!((body_box.centre().x() - 0.3).abs() < 1e-6);
        assert!((body_box.centre().y() - 0.7).abs() < 1e-6);
    }

    #[test]
    fn has_no_box_without_a_reliable_keypoint() {
        let faint = Pose::from_fn(|_| Keypoint::from_raw(0.5, 0.5, 0.49).unwrap());
        assert_eq!(BodyBox::of(&faint, threshold()), None);
    }

    #[test]
    fn a_single_keypoint_spans_a_box_without_area() {
        let body_box = box_of(&pose_reliable_at(&[(0.4, 0.6)]));
        assert_eq!(body_box.area(), 0.0);
        assert_eq!(body_box.diagonal(), 0.0);
        assert_eq!(body_box.centre(), Position::new(0.4, 0.6).unwrap());
    }

    #[test]
    fn keypoints_on_a_line_span_a_diagonal_but_no_area() {
        let body_box = box_of(&pose_reliable_at(&[(0.5, 0.1), (0.5, 0.9)]));
        assert_eq!(body_box.area(), 0.0);
        assert!((body_box.diagonal() - 0.8).abs() < 1e-6);
    }

    #[test]
    fn overlaps_itself_entirely() {
        let body_box = box_of(&pose_spanning(0.1, 0.1, 0.5, 0.9));
        assert!((body_box.intersection_over_union(body_box) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn measures_a_partial_overlap() {
        let left = box_of(&pose_spanning(0.0, 0.0, 2.0, 1.0));
        let right = box_of(&pose_spanning(1.0, 0.0, 3.0, 1.0));
        // Intersection 1, union 3.
        assert!((left.intersection_over_union(right) - 1.0 / 3.0).abs() < 1e-6);
        assert!((right.intersection_over_union(left) - 1.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn boxes_apart_or_touching_do_not_overlap() {
        let left = box_of(&pose_spanning(0.0, 0.0, 1.0, 1.0));
        let touching = box_of(&pose_spanning(1.0, 0.0, 2.0, 1.0));
        let apart = box_of(&pose_spanning(5.0, 5.0, 6.0, 6.0));
        assert_eq!(left.intersection_over_union(touching), 0.0);
        assert_eq!(left.intersection_over_union(apart), 0.0);
    }

    #[test]
    fn contains_the_positions_inside_and_on_the_edge_only() {
        let body_box = box_of(&pose_spanning(0.1, 0.2, 0.5, 1.2));
        let at = |x: f32, y: f32| Position::new(x, y).unwrap();
        assert!(body_box.contains(at(0.3, 0.7)));
        assert!(body_box.contains(at(0.1, 0.2)), "a corner");
        assert!(body_box.contains(at(0.5, 1.2)), "the opposite corner");
        assert!(!body_box.contains(at(0.51, 0.7)));
        assert!(!body_box.contains(at(0.3, 0.19)));
        let point = box_of(&pose_reliable_at(&[(0.4, 0.6)]));
        assert!(point.contains(at(0.4, 0.6)));
        assert!(!point.contains(at(0.4, 0.61)));
    }

    #[test]
    fn measures_the_share_of_a_box_within_another() {
        let large = box_of(&pose_spanning(0.0, 0.0, 2.0, 2.0));
        let inner = box_of(&pose_spanning(0.5, 0.5, 1.0, 1.0));
        let straddling = box_of(&pose_spanning(1.5, 0.0, 2.5, 1.0));
        let apart = box_of(&pose_spanning(5.0, 5.0, 6.0, 6.0));
        assert!((inner.share_within(large) - 1.0).abs() < 1e-6);
        assert!((large.share_within(inner) - 0.0625).abs() < 1e-6);
        assert!((straddling.share_within(large) - 0.5).abs() < 1e-6);
        assert_eq!(apart.share_within(large), 0.0);
        assert!((large.share_within(large) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_box_without_area_has_no_share_within_another() {
        let large = box_of(&pose_spanning(0.0, 0.0, 2.0, 2.0));
        let point = box_of(&pose_reliable_at(&[(0.5, 0.5)]));
        let line = box_of(&pose_reliable_at(&[(0.5, 0.1), (0.5, 0.9)]));
        assert_eq!(point.share_within(large), 0.0);
        assert_eq!(line.share_within(large), 0.0);
        assert_eq!(large.share_within(point), 0.0);
    }

    #[test]
    fn boxes_without_area_do_not_overlap() {
        let point = box_of(&pose_reliable_at(&[(0.5, 0.5)]));
        assert_eq!(point.intersection_over_union(point), 0.0);
    }

    #[test]
    fn absurd_keypoints_give_no_overlap_and_a_finite_centre() {
        let huge = Pose::from_fn(|landmark| {
            let x = if landmark.index() % 2 == 0 {
                -f32::MAX
            } else {
                f32::MAX
            };
            Keypoint::from_raw(x, f32::from(u8::try_from(landmark.index()).unwrap()), 0.9).unwrap()
        });
        let body_box = box_of(&huge);
        assert_eq!(body_box.width(), f32::INFINITY);
        assert_eq!(body_box.intersection_over_union(body_box), 0.0);
        assert!(body_box.centre().x().is_finite());
    }

    fn select(people: &[Pose]) -> Option<usize> {
        MostProminentPerson::new(threshold()).most_prominent(people)
    }

    /// A person standing at `x`, `height` tall, every keypoint at `confidence`.
    fn person(x: f32, height: f32, confidence: f32) -> Pose {
        Pose::from_fn(|landmark| {
            let share = f32::from(u8::try_from(landmark.index()).unwrap()) / 16.0;
            let side = if landmark.index() % 2 == 0 { 0.2 } else { -0.2 };
            Keypoint::from_raw(x + side * height, share * height, confidence).unwrap()
        })
    }

    #[test]
    fn picks_the_only_person() {
        assert_eq!(select(&[person(0.5, 0.8, 0.9)]), Some(0));
    }

    #[test]
    fn picks_the_largest_person_over_small_background_figures() {
        let people = [
            person(0.2, 0.2, 0.9),
            person(0.9, 0.9, 0.9),
            person(1.5, 0.3, 0.9),
        ];
        assert_eq!(select(&people), Some(1));
    }

    #[test]
    fn finds_nobody_among_no_people() {
        assert_eq!(select(&[]), None);
    }

    #[test]
    fn ignores_keypoints_below_the_threshold() {
        let faint_giant = person(0.5, 1.0, 0.3);
        let small = person(1.2, 0.4, 0.9);
        assert_eq!(select(&[faint_giant, small]), Some(1));
    }

    #[test]
    fn trusts_keypoints_exactly_at_the_threshold() {
        assert_eq!(select(&[person(0.5, 0.8, 0.5)]), Some(0));
    }

    #[test]
    fn never_picks_a_person_whose_reliable_keypoints_span_no_area() {
        let single = pose_reliable_at(&[(0.5, 0.5)]);
        let vertical_line = pose_reliable_at(&[(0.5, 0.1), (0.5, 0.9)]);
        let faint = person(0.5, 1.0, 0.0);
        assert_eq!(select(&[single, vertical_line, faint]), None);
    }

    #[test]
    fn gives_ties_to_the_first_person() {
        let people = [person(0.5, 0.5, 0.8), person(0.5, 0.5, 0.9)];
        assert_eq!(select(&people), Some(0));
    }

    #[test]
    fn never_picks_a_person_with_an_undefined_area() {
        // Infinite width and no height: the area is NaN.
        let flat_huge = Pose::from_fn(|landmark| {
            let x = if landmark.index() % 2 == 0 {
                -f32::MAX
            } else {
                f32::MAX
            };
            Keypoint::from_raw(x, 0.5, 0.9).unwrap()
        });
        assert_eq!(select(&[flat_huge, person(0.5, 0.8, 0.9)]), Some(1));
        assert_eq!(
            MostProminentPerson::new(threshold()).threshold(),
            threshold()
        );
    }
}
