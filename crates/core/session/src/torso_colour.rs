//! The colour a person's torso shows on camera, sampled from a camera frame in memory.
//!
//! Sampling reads the pixels of one frame on the thread that holds it and keeps only two
//! numbers per person: a hue and a saturation. No pixel is kept or leaves the function.

use body::{Confidence, Frame, Landmark, Pose, Position};

use crate::{BibError, Hue};

/// The share of the torso width sampled, from the person's right to their left: its middle
/// half, away from the arms and the background.
const ACROSS: (f32, f32) = (0.25, 0.75);
/// The share of the torso height sampled, from the shoulders down: away from the neck and the
/// belt.
const DOWN: (f32, f32) = (0.15, 0.85);
/// How many pixels are sampled across and down the torso sample area.
const GRID: u16 = 12;
/// The smallest torso, across and down, in pixels: a smaller one is too far to tell its colour.
const MIN_TORSO_PIXELS: f32 = 6.0;
/// The fewest colourful pixels a torso colour is taken from.
const MIN_COLOURFUL: usize = 12;
/// The smallest share of the sampled pixels that must be colourful.
const MIN_COLOURFUL_SHARE: f32 = 0.4;
/// Below this brightest channel a pixel is too dark for its hue to be trusted.
const MIN_BRIGHTEST: u8 = 32;
/// Above this darkest channel a pixel is washed out, near white.
const MAX_DARKEST: u8 = 235;
/// The smallest chroma, brightest minus darkest channel, of a colourful pixel.
const MIN_CHROMA: u8 = 20;
/// The smallest saturation, chroma over brightest channel, of a colourful pixel.
const MIN_SATURATION: f32 = 0.3;

/// The colour a person's torso shows on camera: the median hue, taken round the colour circle,
/// and the median saturation of the colourful pixels of their torso sample area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TorsoColour {
    hue: Hue,
    saturation: f32,
}

impl TorsoColour {
    /// A torso colour of `hue` and `saturation`.
    ///
    /// # Errors
    ///
    /// Returns [`BibError::Saturation`] unless `saturation` lies in (0, 1].
    pub fn new(hue: Hue, saturation: f32) -> Result<Self, BibError> {
        if saturation > 0.0 && saturation <= 1.0 {
            Ok(Self { hue, saturation })
        } else {
            Err(BibError::Saturation(saturation))
        }
    }

    /// The median hue of the torso.
    #[must_use]
    pub const fn hue(self) -> Hue {
        self.hue
    }

    /// The median saturation of the torso, in (0, 1].
    #[must_use]
    pub const fn saturation(self) -> f32 {
        self.saturation
    }

    /// The torso colour of the person whose pose is `pose` in `frame`, trusting keypoints
    /// reliable under `threshold`, or `None` when their shoulders and hips are not all
    /// reliable, their torso is too small or out of the frame, or too few of its pixels are
    /// colourful: no bib, a white shirt, a hidden torso.
    ///
    /// `pose` must be in the normalized image coordinates of `frame`: both axes divided by its
    /// height.
    #[must_use]
    pub fn sample(frame: &Frame, pose: &Pose, threshold: Confidence) -> Option<Self> {
        let scale = pixels(frame.height());
        let corner = |landmark| {
            pose.reliable_position(landmark, threshold)
                .map(|position: Position| (position.x() * scale, position.y() * scale))
        };
        let top = (
            corner(Landmark::RightShoulder)?,
            corner(Landmark::LeftShoulder)?,
        );
        let bottom = (corner(Landmark::RightHip)?, corner(Landmark::LeftHip)?);
        let across = distance(top.0, top.1).max(distance(bottom.0, bottom.1));
        let down = distance(lerp(top.0, top.1, 0.5), lerp(bottom.0, bottom.1, 0.5));
        // NaN, from an absurd keypoint, is never large enough either.
        if !(across >= MIN_TORSO_PIXELS && down >= MIN_TORSO_PIXELS) {
            return None;
        }
        let (width, height) = (pixels(frame.width()), scale);
        let mut sampled = 0_usize;
        let mut hues = Vec::with_capacity(usize::from(GRID * GRID));
        let mut saturations = Vec::with_capacity(usize::from(GRID * GRID));
        for row in 0..GRID {
            let v = share(DOWN, row);
            let left = lerp(top.0, bottom.0, v);
            let right = lerp(top.1, bottom.1, v);
            for column in 0..GRID {
                let (x, y) = lerp(left, right, share(ACROSS, column));
                if !(x >= 0.0 && x < width && y >= 0.0 && y < height) {
                    continue;
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "x and y lie in the frame, whose sides fit a u32"
                )]
                let Some(rgb) = frame.pixel(x as u32, y as u32) else {
                    continue;
                };
                sampled += 1;
                if let Some((hue, saturation)) = colourful(rgb) {
                    hues.push(hue);
                    saturations.push(saturation);
                }
            }
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "at most GRID² pixels are sampled"
        )]
        let enough = hues.len() >= MIN_COLOURFUL
            && hues.len() as f32 >= MIN_COLOURFUL_SHARE * sampled as f32;
        if !enough {
            return None;
        }
        let hue = circular_median(&hues);
        let saturation = median(&mut saturations);
        Self::new(hue, saturation).ok()
    }
}

/// A side of a frame, in pixels, as a float.
#[expect(
    clippy::cast_precision_loss,
    reason = "camera sides are a few thousand pixels at most"
)]
fn pixels(side: u32) -> f32 {
    side as f32
}

/// The share of the way along `range` of the middle of the `index`-th of [`GRID`] cells.
fn share(range: (f32, f32), index: u16) -> f32 {
    range.0 + (range.1 - range.0) * (f32::from(index) + 0.5) / f32::from(GRID)
}

fn lerp(from: (f32, f32), to: (f32, f32), t: f32) -> (f32, f32) {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The hue in degrees and the saturation of a colourful pixel, or `None` when the pixel is too
/// dark, washed out, or nearly grey.
fn colourful([red, green, blue]: [u8; 3]) -> Option<(f32, f32)> {
    let brightest = red.max(green).max(blue);
    let darkest = red.min(green).min(blue);
    let chroma = brightest - darkest;
    if brightest < MIN_BRIGHTEST || darkest > MAX_DARKEST || chroma < MIN_CHROMA {
        return None;
    }
    let saturation = f32::from(chroma) / f32::from(brightest);
    if saturation < MIN_SATURATION {
        return None;
    }
    let (r, g, b, c) = (
        f32::from(red),
        f32::from(green),
        f32::from(blue),
        f32::from(chroma),
    );
    let sector = if brightest == red {
        (g - b) / c
    } else if brightest == green {
        (b - r) / c + 2.0
    } else {
        (r - g) / c + 4.0
    };
    Some((Hue::wrapped(sector * 60.0).degrees(), saturation))
}

/// The median of hues in degrees, round the colour circle: each hue is measured from the mean
/// direction of all of them, the short way round, and the median of those offsets is taken.
/// Hues of 355° and 5° give 0°, never 180°.
fn circular_median(hues: &[f32]) -> Hue {
    let (sin, cos) = hues.iter().fold((0.0_f32, 0.0_f32), |(sin, cos), hue| {
        let radians = hue.to_radians();
        (sin + radians.sin(), cos + radians.cos())
    });
    let mean = sin.atan2(cos).to_degrees();
    let mut offsets: Vec<f32> = hues
        .iter()
        .map(|hue| (hue - mean + 180.0).rem_euclid(360.0) - 180.0)
        .collect();
    Hue::wrapped(mean + median(&mut offsets))
}

/// The median of `values`, not empty: the mean of the two middle ones for an even count.
fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        f32::midpoint(values[middle - 1], values[middle])
    } else {
        values[middle]
    }
}

#[cfg(test)]
mod tests {
    use body::Keypoint;

    use super::*;

    const WIDTH: u32 = 160;
    const HEIGHT: u32 = 120;
    /// The torso, in pixels: from x = 60 to 100 and y = 30 to 80.
    const TORSO: (u32, u32, u32, u32) = (60, 30, 100, 80);
    const RED: [u8; 3] = [200, 30, 40];
    const BLUE: [u8; 3] = [30, 70, 190];
    const GYM_FLOOR: [u8; 3] = [150, 120, 80];

    fn threshold() -> Confidence {
        Confidence::new(0.3).unwrap()
    }

    /// A frame of `background` with `paint` deciding the colour of each pixel, when it does.
    fn frame(background: [u8; 3], paint: impl Fn(u32, u32) -> Option<[u8; 3]>) -> Frame {
        let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                pixels.extend(paint(x, y).unwrap_or(background));
            }
        }
        Frame::new(WIDTH, HEIGHT, pixels).unwrap()
    }

    fn inside(rect: (u32, u32, u32, u32), x: u32, y: u32) -> bool {
        x >= rect.0 && x < rect.2 && y >= rect.1 && y < rect.3
    }

    /// A frame with a torso of `colour` on the gym floor.
    fn torso_frame(colour: [u8; 3]) -> Frame {
        frame(GYM_FLOOR, |x, y| inside(TORSO, x, y).then_some(colour))
    }

    /// A person facing the camera whose shoulders and hips are the corners of `rect`, in
    /// pixels, with `confidence` on the torso keypoints.
    #[expect(
        clippy::cast_precision_loss,
        reason = "test frames are 160 pixels wide"
    )]
    fn pose_on(rect: (u32, u32, u32, u32), confidence: f32) -> Pose {
        let h = HEIGHT as f32;
        let (left, top, right, bottom) = (
            rect.0 as f32 / h,
            rect.1 as f32 / h,
            rect.2 as f32 / h,
            rect.3 as f32 / h,
        );
        Pose::from_fn(|landmark| {
            let (x, y, c) = match landmark {
                // The person faces the camera: their right is the left of the image.
                Landmark::RightShoulder => (left, top, confidence),
                Landmark::LeftShoulder => (right, top, confidence),
                Landmark::RightHip => (left, bottom, confidence),
                Landmark::LeftHip => (right, bottom, confidence),
                _ => (f32::midpoint(left, right), bottom, 0.9),
            };
            Keypoint::from_raw(x, y, c).unwrap()
        })
    }

    fn pose() -> Pose {
        pose_on(TORSO, 0.9)
    }

    fn sample(frame: &Frame) -> Option<TorsoColour> {
        TorsoColour::sample(frame, &pose(), threshold())
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the scaled channel is clamped to 0..=255"
    )]
    fn scaled([r, g, b]: [u8; 3], factor: f32) -> [u8; 3] {
        let scale = |channel: u8| (f32::from(channel) * factor).round().min(255.0) as u8;
        [scale(r), scale(g), scale(b)]
    }

    fn glared([r, g, b]: [u8; 3], glare: u8) -> [u8; 3] {
        [
            r.saturating_add(glare),
            g.saturating_add(glare),
            b.saturating_add(glare),
        ]
    }

    #[track_caller]
    fn assert_hue_near(colour: Option<TorsoColour>, degrees: f32) {
        let colour = colour.expect("the torso should have a colour");
        let hue = Hue::new(degrees).unwrap();
        assert!(
            colour.hue().distance(hue) < 2.0,
            "expected about {degrees}°, got {}°",
            colour.hue().degrees()
        );
    }

    #[test]
    fn reads_the_hue_and_saturation_of_a_coloured_torso() {
        let red = sample(&torso_frame(RED)).unwrap();
        assert_hue_near(Some(red), 357.0);
        assert!((red.saturation() - 0.85).abs() < 0.01);
        assert_hue_near(sample(&torso_frame(BLUE)), 225.0);
    }

    #[test]
    fn keeps_the_hue_under_dim_and_bright_gym_light() {
        for factor in [0.3, 0.6, 1.0, 1.25] {
            assert_hue_near(sample(&torso_frame(scaled(BLUE, factor))), 225.0);
        }
    }

    #[test]
    fn keeps_the_hue_under_glare_but_pales() {
        let glared = sample(&torso_frame(glared(BLUE, 40))).unwrap();
        assert_hue_near(Some(glared), 225.0);
        assert!(glared.saturation() < sample(&torso_frame(BLUE)).unwrap().saturation());
    }

    #[test]
    fn ignores_an_arm_across_the_torso() {
        let arm = (50, 45, 110, 58);
        let skin = [224, 172, 140];
        let frame = frame(GYM_FLOOR, |x, y| {
            if inside(arm, x, y) {
                Some(skin)
            } else {
                inside(TORSO, x, y).then_some(BLUE)
            }
        });
        assert_hue_near(sample(&frame), 225.0);
    }

    #[test]
    fn ignores_the_background_beside_the_torso() {
        // A green wall right next to a torso whose keypoints stick out past its sides.
        let wall = [40, 180, 60];
        let frame = frame(wall, |x, y| inside(TORSO, x, y).then_some(RED));
        let wide = (50, 30, 110, 80);
        let colour = TorsoColour::sample(&frame, &pose_on(wide, 0.9), threshold());
        assert_hue_near(colour, 357.0);
    }

    #[test]
    fn takes_the_median_of_red_round_zero_degrees() {
        // Stripes of hue 350° and 10°: their median is red, not cyan.
        let frame = frame(GYM_FLOOR, |x, y| {
            inside(TORSO, x, y).then_some(if y % 2 == 0 {
                [200, 0, 33]
            } else {
                [200, 33, 0]
            })
        });
        let colour = sample(&frame).unwrap();
        assert!(colour.hue().distance(Hue::new(0.0).unwrap()) < 10.5);
    }

    #[test]
    fn has_no_colour_for_white_grey_or_black_clothes() {
        for clothes in [
            [240, 240, 240],
            [128, 128, 128],
            [15, 15, 20],
            [180, 170, 165],
        ] {
            assert_eq!(sample(&torso_frame(clothes)), None, "{clothes:?}");
        }
    }

    #[test]
    fn has_no_colour_for_an_over_or_under_exposed_torso() {
        assert_eq!(sample(&torso_frame([255, 240, 245])), None);
        assert_eq!(sample(&torso_frame(scaled(BLUE, 0.1))), None);
    }

    #[test]
    fn has_no_colour_when_the_bib_covers_too_little_of_the_torso() {
        // A blue stripe across a third of a white shirt.
        let frame = frame(GYM_FLOOR, |x, y| {
            inside(TORSO, x, y).then_some(if y < 47 { BLUE } else { [240, 240, 240] })
        });
        assert_eq!(sample(&frame), None);
    }

    #[test]
    fn needs_the_shoulders_and_hips_reliable() {
        let frame = torso_frame(RED);
        assert_eq!(
            TorsoColour::sample(&frame, &pose_on(TORSO, 0.2), threshold()),
            None
        );
        let one_hip_missing = Pose::from_fn(|landmark| {
            let keypoint = pose().keypoint(landmark);
            if landmark == Landmark::LeftHip {
                Keypoint::from_raw(keypoint.position().x(), keypoint.position().y(), 0.0).unwrap()
            } else {
                keypoint
            }
        });
        assert_eq!(
            TorsoColour::sample(&frame, &one_hip_missing, threshold()),
            None
        );
    }

    #[test]
    fn has_no_colour_for_a_torso_too_small_to_tell() {
        let tiny = (78, 40, 82, 70);
        let frame = frame(GYM_FLOOR, |x, y| inside(tiny, x, y).then_some(RED));
        assert_eq!(
            TorsoColour::sample(&frame, &pose_on(tiny, 0.9), threshold()),
            None
        );
    }

    #[test]
    fn samples_only_the_part_of_the_torso_in_the_frame() {
        // Half of the torso is beyond the right edge of the frame.
        let cut = (130, 30, 190, 80);
        let frame = frame(GYM_FLOOR, |x, y| inside(cut, x, y).then_some(BLUE));
        assert_hue_near(
            TorsoColour::sample(&frame, &pose_on(cut, 0.9), threshold()),
            225.0,
        );
        let gone = (170, 30, 210, 80);
        assert_eq!(
            TorsoColour::sample(&frame, &pose_on(gone, 0.9), threshold()),
            None
        );
    }

    #[test]
    fn refuses_a_saturation_outside_zero_to_one() {
        let hue = Hue::new(10.0).unwrap();
        assert!(TorsoColour::new(hue, 1.0).is_ok());
        for saturation in [0.0, -0.1, 1.01, f32::NAN] {
            assert!(TorsoColour::new(hue, saturation).is_err(), "{saturation}");
        }
    }

    #[test]
    fn computes_the_hue_of_primary_and_secondary_colours() {
        let hue = |rgb| colourful(rgb).unwrap().0;
        assert_eq!(hue([255, 0, 0]), 0.0);
        assert_eq!(hue([200, 200, 0]), 60.0);
        assert_eq!(hue([0, 200, 0]), 120.0);
        assert_eq!(hue([0, 0, 200]), 240.0);
        assert_eq!(hue([200, 0, 200]), 300.0);
        assert_eq!(colourful([0, 0, 0]), None);
    }

    #[test]
    fn takes_the_middle_of_an_even_number_of_values() {
        assert_eq!(median(&mut [3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&mut [4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(median(&mut [7.0]), 7.0);
    }
}
