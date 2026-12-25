//! The appearance sampler of reference video frames: their frame histograms and the clothing
//! samples of the people in them, read from the pixels while the frame is in memory.
//!
//! Only reference video frames are sampled here, never camera frames. No pixel is kept or leaves
//! these functions: only the 64 shares of a frame histogram and the few numbers of a clothing
//! sample do.

use body::{Confidence, Frame, Landmark, Pose, Position};
use choreography::{AppearanceSampler, ClothingColour, ClothingSample, FrameHistogram};

/// Every how many pixels, across and down, a frame histogram counts one: every 4th, about
/// 57 600 pixels of a 720p frame.
const HISTOGRAM_STRIDE: usize = 4;
/// The share of the torso width sampled, from the person's right to their left: its middle
/// half, away from the arms and the background (as for bib colours).
const TORSO_ACROSS: (f32, f32) = (0.25, 0.75);
/// The share of the torso height sampled, from the shoulders down: away from the neck and the
/// belt (as for bib colours).
const TORSO_DOWN: (f32, f32) = (0.15, 0.85);
/// How many pixels are sampled across and down the torso.
const TORSO_GRID: u16 = 8;
/// The share of each thigh sampled, from the hip to the knee.
const THIGH_ALONG: (f32, f32) = (0.2, 0.8);
/// How many pixels are sampled along each thigh.
const THIGH_STEPS: u16 = 6;
/// How far across each thigh pixels are sampled, as a share of its length, on either side of
/// it: a band 0.3 of its length across.
const THIGH_ACROSS: [f32; 3] = [-0.15, 0.0, 0.15];
/// The smallest part sampled, in pixels: a torso this wide and tall, a thigh this long.
const MIN_PART_PIXELS: f32 = 6.0;
/// The fewest sampled pixels in the frame a part's colour is taken from.
const MIN_PART_SAMPLES: usize = 8;

/// Reads frame histograms and clothing samples from reference video frames.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameAppearance;

impl AppearanceSampler for FrameAppearance {
    fn frame_histogram(&self, frame: &Frame) -> Option<FrameHistogram> {
        let width = usize::try_from(frame.width()).ok()?;
        let pixels = frame.pixels();
        let row_bytes = width * Frame::BYTES_PER_PIXEL;
        let mut counts = [0_u32; FrameHistogram::BINS];
        for row in pixels.chunks_exact(row_bytes).step_by(HISTOGRAM_STRIDE) {
            for &rgb in row
                .as_chunks::<{ Frame::BYTES_PER_PIXEL }>()
                .0
                .iter()
                .step_by(HISTOGRAM_STRIDE)
            {
                let bin = FrameHistogram::bin_of(rgb);
                counts[bin] = counts[bin].saturating_add(1);
            }
        }
        FrameHistogram::from_counts(&counts).ok()
    }

    fn clothing_sample(
        &self,
        frame: &Frame,
        pose: &Pose,
        threshold: Confidence,
    ) -> Option<ClothingSample> {
        let corner = Corners {
            frame,
            pose,
            threshold,
        };
        ClothingSample::new(corner.torso(), corner.legs())
    }
}

/// The keypoints of a pose in the pixels of a frame.
struct Corners<'a> {
    frame: &'a Frame,
    pose: &'a Pose,
    threshold: Confidence,
}

impl Corners<'_> {
    /// Where `landmark` lies in the frame, in pixels, when it is reliable.
    fn at(&self, landmark: Landmark) -> Option<(f32, f32)> {
        let scale = side(self.frame.height());
        self.pose
            .reliable_position(landmark, self.threshold)
            .map(|position: Position| (position.x() * scale, position.y() * scale))
    }

    /// The colour of the torso sample area: the middle half across, from 15 % to 85 % down
    /// the quadrilateral of the shoulders and hips.
    fn torso(&self) -> Option<ClothingColour> {
        let top = (
            self.at(Landmark::RightShoulder)?,
            self.at(Landmark::LeftShoulder)?,
        );
        let bottom = (self.at(Landmark::RightHip)?, self.at(Landmark::LeftHip)?);
        let across = distance(top.0, top.1).max(distance(bottom.0, bottom.1));
        let down = distance(lerp(top.0, top.1, 0.5), lerp(bottom.0, bottom.1, 0.5));
        // NaN, from an absurd keypoint, is never large enough either.
        if !(across >= MIN_PART_PIXELS && down >= MIN_PART_PIXELS) {
            return None;
        }
        let mut points = Vec::with_capacity(usize::from(TORSO_GRID * TORSO_GRID));
        for row in 0..TORSO_GRID {
            let v = share(TORSO_DOWN, row, TORSO_GRID);
            let left = lerp(top.0, bottom.0, v);
            let right = lerp(top.1, bottom.1, v);
            for column in 0..TORSO_GRID {
                points.push(lerp(left, right, share(TORSO_ACROSS, column, TORSO_GRID)));
            }
        }
        self.colour_of(&points)
    }

    /// The colour of both thighs, each sampled from 20 % to 80 % of the way from the hip to
    /// the knee, in a band 0.3 of its length across. A thigh needs its hip and knee reliable.
    fn legs(&self) -> Option<ClothingColour> {
        let mut points = Vec::new();
        for (hip, knee) in [
            (Landmark::RightHip, Landmark::RightKnee),
            (Landmark::LeftHip, Landmark::LeftKnee),
        ] {
            let (Some(hip), Some(knee)) = (self.at(hip), self.at(knee)) else {
                continue;
            };
            let length = distance(hip, knee);
            if length.is_nan() || length < MIN_PART_PIXELS {
                continue;
            }
            // The unit vector across the thigh.
            let normal = ((hip.1 - knee.1) / length, (knee.0 - hip.0) / length);
            for step in 0..THIGH_STEPS {
                let (x, y) = lerp(hip, knee, share(THIGH_ALONG, step, THIGH_STEPS));
                for offset in THIGH_ACROSS {
                    let off = offset * length;
                    points.push((x + normal.0 * off, y + normal.1 * off));
                }
            }
        }
        self.colour_of(&points)
    }

    /// The median colour of the pixels at `points` that lie in the frame, or `None` with fewer
    /// than [`MIN_PART_SAMPLES`] of them.
    fn colour_of(&self, points: &[(f32, f32)]) -> Option<ClothingColour> {
        let (width, height) = (side(self.frame.width()), side(self.frame.height()));
        let colours: Vec<ClothingColour> = points
            .iter()
            .filter(|&&(x, y)| x >= 0.0 && x < width && y >= 0.0 && y < height)
            .filter_map(|&(x, y)| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "x and y lie in the frame, whose sides fit a u32"
                )]
                let pixel = self.frame.pixel(x as u32, y as u32);
                pixel.map(ClothingColour::of_pixel)
            })
            .collect();
        if colours.len() < MIN_PART_SAMPLES {
            return None;
        }
        ClothingColour::median_of(&colours)
    }
}

/// A side of a frame, in pixels, as a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "frame sides are a few thousand pixels at most"
)]
fn side(pixels: u32) -> f32 {
    pixels as f32
}

/// The share of the way along `range` of the middle of the `index`-th of `count` cells.
fn share(range: (f32, f32), index: u16, count: u16) -> f32 {
    range.0 + (range.1 - range.0) * (f32::from(index) + 0.5) / f32::from(count)
}

fn lerp(from: (f32, f32), to: (f32, f32), t: f32) -> (f32, f32) {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use body::Keypoint;

    const WHITE: [u8; 3] = [240, 240, 240];
    const JEANS: [u8; 3] = [70, 100, 140];
    const TEAL: [u8; 3] = [120, 210, 200];

    fn threshold() -> Confidence {
        Confidence::new(0.3).unwrap()
    }

    /// A 100×100 frame of `background`, with a person whose torso (rows 20–50) is `torso` and
    /// whose thighs (rows 50–75) are `legs`, between columns 35 and 65.
    fn person_frame(background: [u8; 3], torso: [u8; 3], legs: [u8; 3]) -> Frame {
        let mut pixels = Vec::with_capacity(100 * 100 * 3);
        for y in 0..100 {
            for x in 0..100 {
                let rgb = if (35..65).contains(&x) && (20..50).contains(&y) {
                    torso
                } else if (35..65).contains(&x) && (50..75).contains(&y) {
                    legs
                } else {
                    background
                };
                pixels.extend_from_slice(&rgb);
            }
        }
        Frame::new(100, 100, pixels).unwrap()
    }

    /// The pose of the person of [`person_frame`], in normalized image coordinates, with the
    /// knees reliable when `knees` is true.
    fn person_pose(knees: bool) -> Pose {
        Pose::from_fn(|landmark| {
            let (x, y, confidence) = match landmark {
                Landmark::RightShoulder => (0.38, 0.2, 0.9),
                Landmark::LeftShoulder => (0.62, 0.2, 0.9),
                Landmark::RightHip => (0.42, 0.5, 0.9),
                Landmark::LeftHip => (0.58, 0.5, 0.9),
                Landmark::RightKnee => (0.42, 0.75, if knees { 0.9 } else { 0.1 }),
                Landmark::LeftKnee => (0.58, 0.75, if knees { 0.9 } else { 0.1 }),
                _ => (0.5, 0.1, 0.1),
            };
            Keypoint::from_raw(x, y, confidence).unwrap()
        })
    }

    #[test]
    fn samples_the_torso_and_the_legs_of_a_person() {
        let frame = person_frame(TEAL, WHITE, JEANS);
        let sample = FrameAppearance
            .clothing_sample(&frame, &person_pose(true), threshold())
            .unwrap();
        assert_eq!(sample.torso(), Some(ClothingColour::of_pixel(WHITE)));
        assert_eq!(sample.legs(), Some(ClothingColour::of_pixel(JEANS)));
    }

    #[test]
    fn samples_the_torso_alone_in_a_close_up_without_knees() {
        let frame = person_frame(TEAL, WHITE, JEANS);
        let sample = FrameAppearance
            .clothing_sample(&frame, &person_pose(false), threshold())
            .unwrap();
        assert_eq!(sample.torso(), Some(ClothingColour::of_pixel(WHITE)));
        assert_eq!(sample.legs(), None);
    }

    #[test]
    fn samples_nothing_without_reliable_shoulders_hips_and_knees() {
        let frame = person_frame(TEAL, WHITE, JEANS);
        let faint = Pose::from_fn(|_| Keypoint::from_raw(0.5, 0.5, 0.1).unwrap());
        assert_eq!(
            FrameAppearance.clothing_sample(&frame, &faint, threshold()),
            None
        );
    }

    #[test]
    fn samples_nothing_from_a_person_too_small_or_out_of_the_frame() {
        let frame = person_frame(TEAL, WHITE, JEANS);
        // The same person, 20 times smaller: 1.5 pixels wide.
        let tiny = Pose::from_fn(|landmark| {
            let keypoint = person_pose(true).keypoint(landmark);
            let position = keypoint.position();
            Keypoint::from_raw(
                position.x() / 20.0,
                position.y() / 20.0,
                keypoint.confidence().value(),
            )
            .unwrap()
        });
        assert_eq!(
            FrameAppearance.clothing_sample(&frame, &tiny, threshold()),
            None
        );
        // The same person beyond the right edge of the frame.
        let outside = Pose::from_fn(|landmark| {
            let keypoint = person_pose(true).keypoint(landmark);
            let position = keypoint.position();
            Keypoint::from_raw(
                position.x() + 2.0,
                position.y(),
                keypoint.confidence().value(),
            )
            .unwrap()
        });
        assert_eq!(
            FrameAppearance.clothing_sample(&frame, &outside, threshold()),
            None
        );
    }

    #[test]
    fn reads_the_frame_histogram_of_every_fourth_pixel() {
        let frame = person_frame(TEAL, WHITE, JEANS);
        let histogram = FrameAppearance.frame_histogram(&frame).unwrap();
        let share = |rgb: [u8; 3]| histogram.shares()[FrameHistogram::bin_of(rgb)];
        // 25 × 25 pixels counted: the torso 8 × 8 of them, the legs 8 × 6.
        assert!((share(WHITE) - 64.0 / 625.0).abs() < 1e-6);
        assert!(
            (share(JEANS) - 48.0 / 625.0).abs() < 1e-6,
            "{}",
            share(JEANS)
        );
        assert!((share(TEAL) - 513.0 / 625.0).abs() < 1e-6);
    }

    #[test]
    fn tells_two_shots_apart_by_their_histograms() {
        let wide = FrameAppearance
            .frame_histogram(&person_frame(TEAL, WHITE, JEANS))
            .unwrap();
        let same = FrameAppearance
            .frame_histogram(&person_frame(TEAL, WHITE, JEANS))
            .unwrap();
        let other = FrameAppearance
            .frame_histogram(&person_frame(JEANS, TEAL, WHITE))
            .unwrap();
        assert_eq!(wide.change_to(&same), 0.0);
        assert!(wide.change_to(&other) > 0.5);
    }

    #[test]
    fn reads_the_histogram_of_a_single_pixel() {
        let frame = Frame::new(1, 1, vec![255, 0, 0]).unwrap();
        let histogram = FrameAppearance.frame_histogram(&frame).unwrap();
        assert_eq!(histogram.shares()[FrameHistogram::bin_of([255, 0, 0])], 1.0);
    }
}
