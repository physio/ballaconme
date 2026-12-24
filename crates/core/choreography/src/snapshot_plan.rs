//! Planning a candidate snapshot: the frame size of a reference video, the snapshot moment of a
//! candidate, the snapshot crop around them and the snapshot highlight.

use core::cmp::Ordering;
use core::fmt;

use body::{BodyBox, Confidence, Pose};

use crate::{Cast, CastError, DanceSegmentDetector, PersonTrack, Timestamp, TrackId};

/// How many keypoints of a pose must be reliable for it to be a snapshot moment, at least.
pub const SNAPSHOT_MIN_RELIABLE_KEYPOINTS: usize = 10;

/// How much of a candidate's body box another candidate's may cover, at most, for the
/// candidate to be clear of the others.
pub const SNAPSHOT_MAX_COVER: f32 = 0.1;

/// How far inside every edge of the frame a body box must lie to be away from the edge, in
/// frame heights.
pub const SNAPSHOT_EDGE_MARGIN: f32 = 0.02;

/// How much larger than the body box the snapshot crop is, across and down.
pub const SNAPSHOT_MARGIN: f64 = 1.3;

/// The shortest snapshot crop, in frame heights, so that a small person comes with some
/// surroundings and is not blown up.
pub const SNAPSHOT_MIN_HEIGHT: f64 = 0.25;

/// The width of the snapshot crop over its height: a portrait card.
pub const SNAPSHOT_ASPECT: f64 = 3.0 / 4.0;

/// How far the snapshot highlight reaches past the body box on every side, in body box heights,
/// so that the frame goes round the head and the feet.
pub const SNAPSHOT_HIGHLIGHT_PAD: f64 = 0.08;

/// Why a width and height are no [`FrameSize`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSizeError {
    /// The width given, in pixels.
    pub width: u32,
    /// The height given, in pixels.
    pub height: u32,
}

impl fmt::Display for FrameSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a frame of {}×{} pixels is not between {} and {} pixels a side",
            self.width,
            self.height,
            FrameSize::MIN_SIDE,
            FrameSize::MAX_SIDE
        )
    }
}

impl std::error::Error for FrameSizeError {}

/// The width and height, in pixels, of the frames of a reference video as they are decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSize {
    width: u32,
    height: u32,
}

impl FrameSize {
    /// The shortest side of a frame, in pixels.
    pub const MIN_SIDE: u32 = 2;
    /// The longest side of a frame, in pixels: beyond 16K.
    pub const MAX_SIDE: u32 = 16_384;

    /// The size of frames `width` × `height` pixels.
    ///
    /// # Errors
    ///
    /// Returns a [`FrameSizeError`] when a side is not between [`MIN_SIDE`](Self::MIN_SIDE)
    /// and [`MAX_SIDE`](Self::MAX_SIDE) pixels.
    pub fn new(width: u32, height: u32) -> Result<Self, FrameSizeError> {
        let fits = |side: u32| (Self::MIN_SIDE..=Self::MAX_SIDE).contains(&side);
        if fits(width) && fits(height) {
            Ok(Self { width, height })
        } else {
            Err(FrameSizeError { width, height })
        }
    }

    /// The width, in pixels.
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// The height, in pixels.
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// The width over the height: keypoint x runs from 0 to it.
    #[must_use]
    pub fn aspect(self) -> f64 {
        f64::from(self.width) / f64::from(self.height)
    }
}

/// Why a box is no [`SnapshotCrop`] of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotCropError;

impl fmt::Display for SnapshotCropError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the snapshot crop does not lie inside the frame")
    }
}

impl std::error::Error for SnapshotCropError {}

/// The part of a frame a candidate snapshot shows, in whole pixels from the top-left corner of
/// the frame.
///
/// Invariants: it has at least one pixel and lies inside the frame it was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotCrop {
    left: u32,
    top: u32,
    width: u32,
    height: u32,
}

impl SnapshotCrop {
    /// The box `width` × `height` pixels whose top-left corner is at (`left`, `top`) in a frame
    /// of `frame` size.
    ///
    /// # Errors
    ///
    /// Returns [`SnapshotCropError`] when the box has no pixel or reaches past the frame.
    pub fn new(
        frame: FrameSize,
        left: u32,
        top: u32,
        width: u32,
        height: u32,
    ) -> Result<Self, SnapshotCropError> {
        let inside = |start: u32, length: u32, side: u32| {
            length > 0 && start.checked_add(length).is_some_and(|end| end <= side)
        };
        if inside(left, width, frame.width) && inside(top, height, frame.height) {
            Ok(Self {
                left,
                top,
                width,
                height,
            })
        } else {
            Err(SnapshotCropError)
        }
    }

    /// The snapshot crop around `body_box` in a frame of `frame` size: a 3:4 box centred on it,
    /// [`SNAPSHOT_MARGIN`] times as tall or as wide (whichever needs the larger box), at least
    /// [`SNAPSHOT_MIN_HEIGHT`] frame heights tall and no larger than the frame, moved inside
    /// the frame when it reaches past an edge. `None` for a body box that is not finite.
    #[must_use]
    pub fn around(body_box: BodyBox, frame: FrameSize) -> Option<Self> {
        let [left, top, right, bottom] = sides(body_box)?;
        let aspect = frame.aspect();
        let height = ((bottom - top) * SNAPSHOT_MARGIN)
            .max((right - left) * SNAPSHOT_MARGIN / SNAPSHOT_ASPECT)
            .clamp(SNAPSHOT_MIN_HEIGHT, 1.0);
        let width = (height * SNAPSHOT_ASPECT).min(aspect);
        let pixels = f64::from(frame.height);
        let width_px = to_pixels(width * pixels, frame.width);
        let height_px = to_pixels(height * pixels, frame.height);
        let centre_x = left.midpoint(right) * pixels;
        let centre_y = top.midpoint(bottom) * pixels;
        let left_px = start_inside(centre_x, width_px, frame.width);
        let top_px = start_inside(centre_y, height_px, frame.height);
        Self::new(frame, left_px, top_px, width_px, height_px).ok()
    }

    /// The x of the left edge, in pixels.
    #[must_use]
    pub const fn left(self) -> u32 {
        self.left
    }

    /// The y of the top edge, in pixels.
    #[must_use]
    pub const fn top(self) -> u32 {
        self.top
    }

    /// The width, in pixels.
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// The height, in pixels.
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// The crop in normalized image coordinates of a frame `pixels` tall: left, top, right,
    /// bottom.
    fn normalized(self, pixels: f64) -> [f64; 4] {
        [
            f64::from(self.left) / pixels,
            f64::from(self.top) / pixels,
            f64::from(self.left + self.width) / pixels,
            f64::from(self.top + self.height) / pixels,
        ]
    }
}

/// The sides of `body_box`, left, top, right and bottom, or `None` when its size is not
/// finite (keypoints absurdly far apart).
fn sides(body_box: BodyBox) -> Option<[f64; 4]> {
    if !body_box.diagonal().is_finite() {
        return None;
    }
    let sides = [
        body_box.left(),
        body_box.top(),
        body_box.right(),
        body_box.bottom(),
    ]
    .map(f64::from);
    Some(sides)
}

/// `length` pixels rounded to a whole, even number (picture formats halve the colour
/// resolution), from 1 to `side`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the frame side, a u32, first"
)]
fn to_pixels(length: f64, side: u32) -> u32 {
    let whole = length.round().clamp(1.0, f64::from(side)) as u32;
    if whole >= 2 { whole & !1 } else { whole }
}

/// Where a run of `length` pixels centred on `centre` starts, moved so that it lies within
/// `0..side`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to the frame side, a u32, first"
)]
fn start_inside(centre: f64, length: u32, side: u32) -> u32 {
    let room = f64::from(side.saturating_sub(length));
    (centre - f64::from(length) / 2.0).round().clamp(0.0, room) as u32
}

/// Where the candidate is in their candidate snapshot: their body box, grown by
/// [`SNAPSHOT_HIGHLIGHT_PAD`] on every side, as shares of the picture's width and height, from
/// its top-left corner, cut to the picture.
///
/// Invariants: every value lies in [0, 1], and the box lies inside the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapshotHighlight {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl SnapshotHighlight {
    /// Where `body_box`, grown by [`SNAPSHOT_HIGHLIGHT_PAD`], lies in `crop`, a crop of a frame
    /// of `frame` size; `None` when it is not finite or lies outside the crop.
    #[must_use]
    pub fn of(body_box: BodyBox, crop: SnapshotCrop, frame: FrameSize) -> Option<Self> {
        let [left, top, right, bottom] = sides(body_box)?;
        let pad = (bottom - top) * SNAPSHOT_HIGHLIGHT_PAD;
        let [left, top, right, bottom] = [left - pad, top - pad, right + pad, bottom + pad];
        let [crop_left, crop_top, crop_right, crop_bottom] =
            crop.normalized(f64::from(frame.height));
        let share =
            |value: f64, start: f64, end: f64| ((value - start) / (end - start)).clamp(0.0, 1.0);
        let x0 = share(left, crop_left, crop_right);
        let x1 = share(right, crop_left, crop_right);
        let y0 = share(top, crop_top, crop_bottom);
        let y1 = share(bottom, crop_top, crop_bottom);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "shares in [0, 1] need no more precision"
        )]
        let narrow = |value: f64| value as f32;
        Some(Self {
            left: narrow(x0),
            top: narrow(y0),
            width: narrow(x1 - x0),
            height: narrow(y1 - y0),
        })
    }

    /// The left edge, as a share of the picture's width.
    #[must_use]
    pub const fn left(self) -> f32 {
        self.left
    }

    /// The top edge, as a share of the picture's height.
    #[must_use]
    pub const fn top(self) -> f32 {
        self.top
    }

    /// The width, as a share of the picture's width.
    #[must_use]
    pub const fn width(self) -> f32 {
        self.width
    }

    /// The height, as a share of the picture's height.
    #[must_use]
    pub const fn height(self) -> f32 {
        self.height
    }
}

/// The pose of a candidate their candidate snapshot is taken at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapshotMoment {
    timestamp: Timestamp,
    body_box: BodyBox,
}

impl SnapshotMoment {
    /// The snapshot moment of the candidate `id` of `cast`, in frames of `frame` size, keypoints
    /// being reliable from `threshold` up; `None` when they have no eligible pose.
    ///
    /// A pose is eligible with at least [`SNAPSHOT_MIN_RELIABLE_KEYPOINTS`] reliable keypoints
    /// and a body box with an area. The best is, in order of preference: clear of the other
    /// candidates (none of their body boxes at that timestamp covers more than
    /// [`SNAPSHOT_MAX_COVER`] of it); inside one of the candidate's own dance segments; away
    /// from the edge (its body box at least [`SNAPSHOT_EDGE_MARGIN`] inside every edge of the
    /// frame); with the most reliable keypoints; the least covered; the largest body size; the
    /// earliest.
    ///
    /// # Errors
    ///
    /// Returns [`CastError::UnknownCandidate`] when no candidate is `id`.
    pub fn of(
        cast: &Cast,
        id: TrackId,
        threshold: Confidence,
        frame: FrameSize,
    ) -> Result<Option<Self>, CastError> {
        let track = cast.candidate(id).ok_or(CastError::UnknownCandidate(id))?;
        let choreography = cast
            .choreography_of(id)
            .ok_or(CastError::UnknownCandidate(id))?;
        let segments = DanceSegmentDetector::new(threshold).detect(&choreography);
        let others: Vec<&PersonTrack> = cast
            .candidates()
            .iter()
            .filter(|other| other.id() != id)
            .collect();
        let mut best: Option<(Assessment, Self)> = None;
        for &(timestamp, ref pose) in track.poses() {
            let Some((body_box, reliable)) = eligible(pose, threshold) else {
                continue;
            };
            let cover = others
                .iter()
                .filter_map(|other| other.pose_at(timestamp))
                .filter_map(|other| BodyBox::of(other, threshold))
                .map(|other| covered_share(body_box, other))
                .fold(0.0_f32, f32::max);
            let assessment = Assessment {
                clear: cover <= SNAPSHOT_MAX_COVER,
                dancing: segments.contains(timestamp),
                away_from_edge: away_from_edge(body_box, frame),
                reliable,
                cover,
                size: body_box.diagonal(),
            };
            if best
                .as_ref()
                .is_none_or(|(most, _)| assessment.cmp(most) == Ordering::Greater)
            {
                best = Some((
                    assessment,
                    Self {
                        timestamp,
                        body_box,
                    },
                ));
            }
        }
        Ok(best.map(|(_, moment)| moment))
    }

    /// When the snapshot is taken.
    #[must_use]
    pub const fn timestamp(self) -> Timestamp {
        self.timestamp
    }

    /// The candidate's body box then.
    #[must_use]
    pub const fn body_box(self) -> BodyBox {
        self.body_box
    }
}

/// How good a pose is for a snapshot.
#[derive(Debug, Clone, Copy)]
struct Assessment {
    clear: bool,
    dancing: bool,
    away_from_edge: bool,
    reliable: usize,
    cover: f32,
    size: f32,
}

impl Assessment {
    /// Which of the two is better: [`Ordering::Greater`] when `self` is.
    fn cmp(&self, other: &Self) -> Ordering {
        self.clear
            .cmp(&other.clear)
            .then(self.dancing.cmp(&other.dancing))
            .then(self.away_from_edge.cmp(&other.away_from_edge))
            .then(self.reliable.cmp(&other.reliable))
            .then(other.cover.total_cmp(&self.cover))
            .then(self.size.total_cmp(&other.size))
    }
}

/// The body box of `pose` and how many of its keypoints are reliable, when it is eligible for
/// a snapshot moment.
fn eligible(pose: &Pose, threshold: Confidence) -> Option<(BodyBox, usize)> {
    let reliable = pose
        .keypoints()
        .filter(|(_, keypoint)| keypoint.is_reliable(threshold))
        .count();
    if reliable < SNAPSHOT_MIN_RELIABLE_KEYPOINTS {
        return None;
    }
    let body_box = BodyBox::of(pose, threshold)?;
    let area = body_box.area();
    (area > 0.0 && area.is_finite() && body_box.diagonal().is_finite())
        .then_some((body_box, reliable))
}

/// The share of `body_box` (which has an area) that `other` covers, in [0, 1].
fn covered_share(body_box: BodyBox, other: BodyBox) -> f32 {
    let width = body_box.right().min(other.right()) - body_box.left().max(other.left());
    let height = body_box.bottom().min(other.bottom()) - body_box.top().max(other.top());
    let share = width.max(0.0) * height.max(0.0) / body_box.area();
    if share.is_finite() {
        share.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Whether `body_box` lies at least [`SNAPSHOT_EDGE_MARGIN`] inside every edge of a frame of
/// `frame` size.
fn away_from_edge(body_box: BodyBox, frame: FrameSize) -> bool {
    let margin = f64::from(SNAPSHOT_EDGE_MARGIN);
    sides(body_box).is_some_and(|[left, top, right, bottom]| {
        left >= margin
            && top >= margin
            && right <= frame.aspect() - margin
            && bottom <= 1.0 - margin
    })
}

/// What a candidate snapshot is made of: when it is taken, the snapshot crop, and the snapshot
/// highlight when another candidate reaches into the crop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapshotPlan {
    moment: SnapshotMoment,
    crop: SnapshotCrop,
    highlight: Option<SnapshotHighlight>,
}

impl SnapshotPlan {
    /// The plan of the candidate snapshot of the candidate `id` of `cast`, in frames of `frame`
    /// size, keypoints being reliable from `threshold` up; `None` when they have no snapshot
    /// moment.
    ///
    /// # Errors
    ///
    /// Returns [`CastError::UnknownCandidate`] when no candidate is `id`.
    pub fn of(
        cast: &Cast,
        id: TrackId,
        threshold: Confidence,
        frame: FrameSize,
    ) -> Result<Option<Self>, CastError> {
        let Some(moment) = SnapshotMoment::of(cast, id, threshold, frame)? else {
            return Ok(None);
        };
        let Some(crop) = SnapshotCrop::around(moment.body_box, frame) else {
            return Ok(None);
        };
        let pixels = f64::from(frame.height);
        let [crop_left, crop_top, crop_right, crop_bottom] = crop.normalized(pixels);
        let crowded = cast
            .candidates()
            .iter()
            .filter(|other| other.id() != id)
            .filter_map(|other| other.pose_at(moment.timestamp))
            .filter_map(|other| BodyBox::of(other, threshold))
            .filter_map(sides)
            .any(|[left, top, right, bottom]| {
                left.max(crop_left) < right.min(crop_right)
                    && top.max(crop_top) < bottom.min(crop_bottom)
            });
        let highlight = if crowded {
            SnapshotHighlight::of(moment.body_box, crop, frame)
        } else {
            None
        };
        Ok(Some(Self {
            moment,
            crop,
            highlight,
        }))
    }

    /// The snapshot moment.
    #[must_use]
    pub const fn moment(self) -> SnapshotMoment {
        self.moment
    }

    /// The snapshot crop.
    #[must_use]
    pub const fn crop(self) -> SnapshotCrop {
        self.crop
    }

    /// The snapshot highlight, when another candidate reaches into the crop.
    #[must_use]
    pub const fn highlight(self) -> Option<SnapshotHighlight> {
        self.highlight
    }
}

#[cfg(test)]
mod tests {
    use core::f32::consts::TAU;

    use body::{Keypoint, Landmark};

    use super::*;
    use crate::test_support::{pose_at, rate, threshold, video_of_secs};
    use crate::{PersonTrack, Timestamp};

    /// The sampling rate of the test casts.
    const FPS: f64 = 10.0;

    fn hd() -> FrameSize {
        FrameSize::new(1280, 720).unwrap()
    }

    /// A person standing still, centred at `x`, from `top` (the top of the head) down
    /// `height`, every keypoint at `confidence`. Their body box spans `x` ± 0.16 `height`,
    /// from `top` + 0.03 `height` to `top` + `height`.
    fn person(x: f32, top: f32, height: f32, confidence: f32) -> Pose {
        let standing = pose_at(x, height);
        Pose::from_fn(|landmark| {
            let at = standing.keypoint(landmark).position();
            Keypoint::from_raw(at.x(), at.y() + top, confidence).unwrap()
        })
    }

    /// `person` with only `count` reliable keypoints, the face going first.
    fn with_reliable(pose: &Pose, count: usize) -> Pose {
        Pose::from_fn(|landmark| {
            let keypoint = pose.keypoint(landmark);
            if landmark.index() < Landmark::COUNT - count {
                Keypoint::new(keypoint.position(), Confidence::new(0.0).unwrap())
            } else {
                keypoint
            }
        })
    }

    /// `person` swaying and waving the arms at `seconds`, one sway per second: dancing.
    fn dancing(seconds: f32, x: f32, top: f32, height: f32) -> Pose {
        let phase = seconds * TAU;
        let standing = person(x + 0.05 * phase.sin(), top, height, 0.9);
        Pose::from_fn(|landmark| {
            let keypoint = standing.keypoint(landmark);
            let arm = matches!(
                landmark,
                Landmark::LeftWrist
                    | Landmark::RightWrist
                    | Landmark::LeftElbow
                    | Landmark::RightElbow
            );
            let lift = if arm {
                0.1 * height * phase.cos().abs()
            } else {
                0.0
            };
            Keypoint::from_raw(keypoint.position().x(), keypoint.position().y() - lift, 0.9)
                .unwrap()
        })
    }

    fn at(index: usize) -> Timestamp {
        rate(FPS).timestamp_of(u64::try_from(index).unwrap())
    }

    /// The track `id` with the pose `poses[i]` at sample `i`, `None` being a gap.
    fn track(id: u32, poses: Vec<Option<Pose>>) -> PersonTrack {
        let poses = poses
            .into_iter()
            .enumerate()
            .filter_map(|(index, pose)| pose.map(|pose| (at(index), pose)))
            .collect();
        PersonTrack::new(TrackId::new(id), poses).unwrap()
    }

    /// A cast of `samples` samples at 10 fps with the `candidates`.
    fn cast(samples: usize, candidates: Vec<PersonTrack>) -> Cast {
        let seconds = u64::try_from(samples.div_ceil(10)).unwrap();
        Cast::new(
            video_of_secs(seconds),
            rate(FPS),
            (0..samples).map(at).collect(),
            candidates,
        )
        .unwrap()
    }

    fn moment(cast: &Cast, id: u32) -> Option<SnapshotMoment> {
        SnapshotMoment::of(cast, TrackId::new(id), threshold(), hd()).unwrap()
    }

    fn box_of(pose: &Pose) -> BodyBox {
        BodyBox::of(pose, threshold()).unwrap()
    }

    fn crop_of(pose: &Pose, frame: FrameSize) -> SnapshotCrop {
        SnapshotCrop::around(box_of(pose), frame).unwrap()
    }

    /// The crop as (left, top, width, height).
    fn rect(crop: SnapshotCrop) -> (u32, u32, u32, u32) {
        (crop.left(), crop.top(), crop.width(), crop.height())
    }

    #[test]
    fn chooses_the_moment_of_a_joined_candidate_among_all_its_parts() {
        // The first part is seen only with 8 reliable keypoints, the second one clearly.
        let first = track(
            2,
            (0..20)
                .map(|_| Some(with_reliable(&person(0.5, 0.1, 0.7, 0.9), 8)))
                .collect(),
        );
        let second = track(
            5,
            (0..40)
                .map(|index| (index >= 25).then(|| person(1.2, 0.1, 0.7, 0.9)))
                .collect(),
        );
        let parted = cast(40, vec![first, second]);
        assert_eq!(moment(&parted, 2), None, "never seen clearly");
        let joined = crate::CandidateJoining::new(threshold())
            .join(&parted, &[TrackId::new(2), TrackId::new(5)])
            .unwrap();
        let chosen = moment(&joined, 2).unwrap();
        assert_eq!(chosen.timestamp(), at(25), "from the second part");
    }

    #[test]
    fn measures_a_frame_and_its_aspect() {
        let frame = hd();
        assert_eq!((frame.width(), frame.height()), (1280, 720));
        assert!((frame.aspect() - 16.0 / 9.0).abs() < 1e-12);
        assert!(FrameSize::new(2, 2).is_ok());
        assert!(FrameSize::new(16_384, 16_384).is_ok());
    }

    #[test]
    fn refuses_a_frame_without_room_or_beyond_any_video() {
        for (width, height) in [(0, 720), (1280, 0), (1, 720), (1280, 1), (16_385, 720)] {
            let error = FrameSize::new(width, height).unwrap_err();
            assert_eq!(error, FrameSizeError { width, height });
        }
        assert_eq!(
            FrameSizeError {
                width: 0,
                height: 720
            }
            .to_string(),
            "a frame of 0×720 pixels is not between 2 and 16384 pixels a side"
        );
    }

    #[test]
    fn crops_a_portrait_box_with_a_margin_centred_on_the_person() {
        // Body box: x 0.792 to 1.008, y 0.218 to 0.8: 0.582 tall, centred at (0.9, 0.509).
        let crop = crop_of(&person(0.9, 0.2, 0.6, 0.9), hd());
        // 1.3 × 0.582 = 0.7566 frame heights: 544.8 pixels, even; 3/4 of it 408.6, even.
        assert_eq!((crop.width(), crop.height()), (408, 544));
        let centre_x = f64::from(crop.left()) + f64::from(crop.width()) / 2.0;
        let centre_y = f64::from(crop.top()) + f64::from(crop.height()) / 2.0;
        assert!((centre_x - 0.9 * 720.0).abs() <= 1.0, "{centre_x}");
        assert!((centre_y - 0.509 * 720.0).abs() <= 1.0, "{centre_y}");
    }

    #[test]
    fn widens_the_crop_for_open_arms() {
        let wide = Pose::from_fn(|landmark| {
            let keypoint = person(0.9, 0.2, 0.6, 0.9).keypoint(landmark);
            let x = match landmark {
                Landmark::LeftWrist => 1.3,
                Landmark::RightWrist => 0.5,
                _ => keypoint.position().x(),
            };
            Keypoint::from_raw(x, keypoint.position().y(), 0.9).unwrap()
        });
        // 0.8 wide: 1.04 frame heights across, so 1.387 down, cut to the frame.
        let crop = crop_of(&wide, hd());
        assert_eq!((crop.width(), crop.height()), (540, 720));
        assert_eq!(crop.top(), 0);
    }

    #[test]
    fn keeps_a_small_person_with_some_surroundings() {
        // 0.1 frame heights tall: the crop stays a quarter of the frame tall.
        let crop = crop_of(&person(0.9, 0.5, 0.1, 0.9), hd());
        assert_eq!((crop.width(), crop.height()), (134, 180));
    }

    #[test]
    fn moves_the_crop_inside_the_frame_for_a_person_partly_off_screen() {
        // Off the left edge, past the right edge, and cut by the bottom edge.
        let left = crop_of(&person(0.02, 0.2, 0.6, 0.9), hd());
        assert_eq!(left.left(), 0);
        let right = crop_of(&person(1.76, 0.2, 0.6, 0.9), hd());
        assert_eq!(right.left() + right.width(), 1280);
        let bottom = crop_of(&person(0.9, 0.7, 0.6, 0.9), hd());
        assert_eq!(bottom.top() + bottom.height(), 720);
        for crop in [left, right, bottom] {
            assert_eq!((crop.width(), crop.height()), (408, 544), "never shrunk");
        }
    }

    #[test]
    fn fits_a_person_taller_than_the_frame_into_it() {
        let crop = crop_of(&person(0.9, -0.3, 1.5, 0.9), hd());
        assert_eq!(rect(crop), (378, 0, 540, 720));
    }

    #[test]
    fn makes_a_narrower_crop_in_a_frame_narrower_than_a_card() {
        let tall = FrameSize::new(400, 720).unwrap();
        let crop = crop_of(&person(0.3, 0.0, 1.0, 0.9), tall);
        assert_eq!(rect(crop), (0, 0, 400, 720));
    }

    #[test]
    fn crops_nothing_for_a_body_box_that_is_not_finite() {
        let absurd = Pose::from_fn(|landmark| {
            let x = if landmark.index() % 2 == 0 {
                -f32::MAX
            } else {
                f32::MAX
            };
            Keypoint::from_raw(x, 0.5, 0.9).unwrap()
        });
        assert_eq!(SnapshotCrop::around(box_of(&absurd), hd()), None);
    }

    #[test]
    fn accepts_a_crop_inside_the_frame_only() {
        let frame = hd();
        let crop = SnapshotCrop::new(frame, 10, 20, 100, 200).unwrap();
        assert_eq!(rect(crop), (10, 20, 100, 200));
        assert!(SnapshotCrop::new(frame, 0, 0, 1280, 720).is_ok());
        for (left, top, width, height) in [
            (0, 0, 0, 10),
            (0, 0, 10, 0),
            (1200, 0, 81, 10),
            (0, 700, 10, 21),
            (u32::MAX, 0, 2, 2),
        ] {
            assert_eq!(
                SnapshotCrop::new(frame, left, top, width, height),
                Err(SnapshotCropError),
                "{left} {top} {width} {height}"
            );
        }
        assert_eq!(
            SnapshotCropError.to_string(),
            "the snapshot crop does not lie inside the frame"
        );
    }

    #[test]
    fn places_the_highlight_on_the_person_within_the_picture() {
        let frame = hd();
        let crop = SnapshotCrop::new(frame, 360, 0, 360, 720).unwrap();
        // Body box x 0.6 to 0.8 frame heights (432 to 576 pixels), y 0.2 to 0.6, grown by 0.032
        // on every side; the crop spans x 0.5 to 1 and y 0 to 1.
        let pose = Pose::from_fn(|landmark| {
            let (x, y) = if landmark.index() % 2 == 0 {
                (0.6, 0.2)
            } else {
                (0.8, 0.6)
            };
            Keypoint::from_raw(x, y, 0.9).unwrap()
        });
        let highlight = SnapshotHighlight::of(box_of(&pose), crop, frame).unwrap();
        assert!((highlight.left() - 0.136).abs() < 1e-5);
        assert!((highlight.top() - 0.168).abs() < 1e-5);
        assert!((highlight.width() - 0.528).abs() < 1e-5);
        assert!((highlight.height() - 0.464).abs() < 1e-5);
    }

    #[test]
    fn cuts_the_highlight_to_the_picture_and_has_none_outside_it() {
        let frame = hd();
        let crop = SnapshotCrop::new(frame, 0, 0, 360, 720).unwrap();
        let partly =
            SnapshotHighlight::of(box_of(&person(0.02, 0.2, 0.6, 0.9)), crop, frame).unwrap();
        assert_eq!(partly.left(), 0.0);
        assert!(partly.left() + partly.width() <= 1.0);
        let outside = box_of(&person(1.5, 0.2, 0.6, 0.9));
        assert_eq!(SnapshotHighlight::of(outside, crop, frame), None);
    }

    #[test]
    fn takes_the_snapshot_where_the_person_is_clear_of_the_others() {
        // Track 2 stands in front of track 1 for the first second, then walks away.
        let one = track(
            1,
            (0..20).map(|_| Some(person(0.9, 0.2, 0.6, 0.9))).collect(),
        );
        let two = track(
            2,
            (0..20)
                .map(|index| Some(person(if index < 10 { 0.95 } else { 1.6 }, 0.25, 0.6, 0.9)))
                .collect(),
        );
        let cast = cast(20, vec![one, two]);
        assert_eq!(moment(&cast, 1).unwrap().timestamp(), at(10));
    }

    #[test]
    fn takes_the_least_covered_pose_when_the_person_is_never_clear() {
        let one = track(
            1,
            (0..3).map(|_| Some(person(0.9, 0.2, 0.6, 0.9))).collect(),
        );
        let two = track(
            2,
            [0.9, 0.95, 0.92]
                .into_iter()
                .map(|x| Some(person(x, 0.2, 0.6, 0.9)))
                .collect(),
        );
        let cast = cast(3, vec![one, two]);
        assert_eq!(moment(&cast, 1).unwrap().timestamp(), at(1));
    }

    #[test]
    fn prefers_a_pose_inside_the_candidates_own_dance_segments() {
        // Standing still for 4 s, then dancing for 6 s: both clear and away from the edge.
        let poses = (0..100)
            .map(|index| {
                #[expect(clippy::cast_precision_loss, reason = "a small index")]
                let seconds = index as f32 / 10.0;
                Some(if index < 40 {
                    person(0.9, 0.2, 0.6, 0.9)
                } else {
                    dancing(seconds, 0.9, 0.2, 0.6)
                })
            })
            .collect();
        let cast = cast(100, vec![track(1, poses)]);
        let segments = DanceSegmentDetector::new(threshold())
            .detect(&cast.choreography_of(TrackId::new(1)).unwrap());
        assert!(!segments.is_empty());
        let chosen = moment(&cast, 1).unwrap().timestamp();
        assert!(segments.contains(chosen), "{chosen:?}");
    }

    #[test]
    fn prefers_a_pose_away_from_the_edge_of_the_frame() {
        let poses = vec![
            Some(person(0.05, 0.2, 0.6, 0.9)),
            Some(person(1.75, 0.2, 0.6, 0.9)),
            Some(person(0.9, 0.5, 0.6, 0.9)),
            Some(person(0.9, 0.2, 0.6, 0.9)),
        ];
        let cast = cast(4, vec![track(1, poses)]);
        assert_eq!(moment(&cast, 1).unwrap().timestamp(), at(3));
    }

    #[test]
    fn prefers_more_reliable_keypoints_then_a_larger_person() {
        let full = person(0.9, 0.2, 0.5, 0.9);
        let poses = vec![
            Some(with_reliable(&full, 12)),
            Some(full.clone()),
            Some(person(0.9, 0.2, 0.6, 0.9)),
            Some(with_reliable(&person(0.9, 0.1, 0.8, 0.9), 16)),
        ];
        let cast = cast(4, vec![track(1, poses)]);
        assert_eq!(moment(&cast, 1).unwrap().timestamp(), at(2));
    }

    #[test]
    fn keeps_the_earliest_of_equally_good_poses() {
        let poses = (0..5).map(|_| Some(person(0.9, 0.2, 0.6, 0.9))).collect();
        let cast = cast(5, vec![track(1, poses)]);
        let chosen = moment(&cast, 1).unwrap();
        assert_eq!(chosen.timestamp(), at(0));
        assert_eq!(chosen.body_box(), box_of(&person(0.9, 0.2, 0.6, 0.9)));
    }

    #[test]
    fn needs_ten_reliable_keypoints() {
        let pose = person(0.9, 0.2, 0.6, 0.9);
        let enough = cast(
            2,
            vec![track(1, vec![None, Some(with_reliable(&pose, 10))])],
        );
        assert_eq!(moment(&enough, 1).unwrap().timestamp(), at(1));
        let too_few = cast(1, vec![track(1, vec![Some(with_reliable(&pose, 9))])]);
        assert_eq!(moment(&too_few, 1), None);
        let faint = cast(1, vec![track(1, vec![Some(person(0.9, 0.2, 0.6, 0.2))])]);
        assert_eq!(moment(&faint, 1), None);
    }

    #[test]
    fn has_no_moment_for_a_body_box_without_area() {
        let line = Pose::from_fn(|landmark| {
            let y = f32::from(u8::try_from(landmark.index()).unwrap()) / 20.0;
            Keypoint::from_raw(0.9, y, 0.9).unwrap()
        });
        let cast = cast(1, vec![track(1, vec![Some(line)])]);
        assert_eq!(moment(&cast, 1), None);
        assert_eq!(
            SnapshotPlan::of(&cast, TrackId::new(1), threshold(), hd()).unwrap(),
            None
        );
    }

    #[test]
    fn refuses_somebody_who_is_not_a_candidate() {
        let cast = cast(1, vec![track(1, vec![Some(person(0.9, 0.2, 0.6, 0.9))])]);
        assert_eq!(
            SnapshotMoment::of(&cast, TrackId::new(5), threshold(), hd()),
            Err(CastError::UnknownCandidate(TrackId::new(5)))
        );
        assert_eq!(
            SnapshotPlan::of(&cast, TrackId::new(5), threshold(), hd()),
            Err(CastError::UnknownCandidate(TrackId::new(5)))
        );
    }

    #[test]
    fn plans_a_snapshot_without_a_highlight_for_a_person_alone_in_the_crop() {
        let pose = person(0.9, 0.2, 0.6, 0.9);
        let far = person(1.6, 0.2, 0.6, 0.9);
        let cast = cast(
            1,
            vec![
                track(1, vec![Some(pose.clone())]),
                track(2, vec![Some(far)]),
            ],
        );
        let plan = SnapshotPlan::of(&cast, TrackId::new(1), threshold(), hd())
            .unwrap()
            .unwrap();
        assert_eq!(plan.moment().timestamp(), at(0));
        assert_eq!(plan.crop(), crop_of(&pose, hd()));
        assert_eq!(plan.highlight(), None);
    }

    #[test]
    fn highlights_the_person_when_another_candidate_reaches_into_the_crop() {
        // Side by side, clear of each other, but both inside the crop.
        let pose = person(0.9, 0.2, 0.6, 0.9);
        let neighbour = person(1.15, 0.2, 0.6, 0.9);
        let cast = cast(
            1,
            vec![
                track(1, vec![Some(pose.clone())]),
                track(2, vec![Some(neighbour)]),
            ],
        );
        let plan = SnapshotPlan::of(&cast, TrackId::new(1), threshold(), hd())
            .unwrap()
            .unwrap();
        let highlight = plan.highlight().unwrap();
        let crop = plan.crop();
        assert_eq!(
            Some(highlight),
            SnapshotHighlight::of(box_of(&pose), crop, hd())
        );
        assert!(highlight.left() > 0.0 && highlight.left() + highlight.width() < 1.0);
    }
}
