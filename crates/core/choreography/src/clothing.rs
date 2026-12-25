//! Clothing colours, samples and signatures: what a person's clothes look like in a reference
//! video, as a few numbers, to recognise them after a camera cut.

use core::fmt;

/// The colour of a part of a person's clothes as the camera shows it: its brightness (**luma**,
/// in [0, 1]) and its two colour differences, blue and red (each in [−0.5, 0.5]), as YCbCr
/// (BT.601) measures them. Unlike a hue, it tells white, grey and black clothes apart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothingColour {
    luma: f32,
    blue: f32,
    red: f32,
}

/// Why a clothing colour is not valid: a component is out of range or not finite.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothingColourError {
    /// The luma given.
    pub luma: f32,
    /// The blue difference given.
    pub blue: f32,
    /// The red difference given.
    pub red: f32,
}

impl fmt::Display for ClothingColourError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a clothing colour needs a luma in [0, 1] and colour differences in [-0.5, 0.5], \
             not ({}, {}, {})",
            self.luma, self.blue, self.red
        )
    }
}

impl std::error::Error for ClothingColourError {}

impl ClothingColour {
    /// How much a difference of luma counts in the clothing distance: half as much as the
    /// colour differences, since two cameras expose the same clothes differently.
    pub const LUMA_WEIGHT: f32 = 0.5;

    /// The colour of luma `luma` and colour differences `blue` and `red`.
    ///
    /// # Errors
    ///
    /// Returns [`ClothingColourError`] unless `luma` lies in [0, 1] and `blue` and `red` in
    /// [−0.5, 0.5].
    pub fn new(luma: f32, blue: f32, red: f32) -> Result<Self, ClothingColourError> {
        let difference = |value: f32| (-0.5..=0.5).contains(&value);
        if (0.0..=1.0).contains(&luma) && difference(blue) && difference(red) {
            Ok(Self { luma, blue, red })
        } else {
            Err(ClothingColourError { luma, blue, red })
        }
    }

    /// The colour of a pixel of red, green and blue values `rgb`.
    #[must_use]
    pub fn of_pixel([red, green, blue]: [u8; 3]) -> Self {
        let (r, g, b) = (
            f32::from(red) / 255.0,
            f32::from(green) / 255.0,
            f32::from(blue) / 255.0,
        );
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        Self {
            luma: luma.clamp(0.0, 1.0),
            blue: (0.564 * (b - luma)).clamp(-0.5, 0.5),
            red: (0.713 * (r - luma)).clamp(-0.5, 0.5),
        }
    }

    /// The median of `colours`, component by component, or `None` without colours.
    #[must_use]
    pub fn median_of(colours: &[Self]) -> Option<Self> {
        if colours.is_empty() {
            return None;
        }
        let component = |pick: fn(&Self) -> f32| {
            let mut values: Vec<f32> = colours.iter().map(pick).collect();
            values.sort_by(f32::total_cmp);
            let middle = values.len() / 2;
            if values.len().is_multiple_of(2) {
                f32::midpoint(values[middle - 1], values[middle])
            } else {
                values[middle]
            }
        };
        Some(Self {
            luma: component(|colour| colour.luma),
            blue: component(|colour| colour.blue),
            red: component(|colour| colour.red),
        })
    }

    /// The luma, in [0, 1].
    #[must_use]
    pub const fn luma(self) -> f32 {
        self.luma
    }

    /// The blue colour difference, in [−0.5, 0.5].
    #[must_use]
    pub const fn blue(self) -> f32 {
        self.blue
    }

    /// The red colour difference, in [−0.5, 0.5].
    #[must_use]
    pub const fn red(self) -> f32 {
        self.red
    }

    /// The clothing distance to `other`: the distance between the two colours, luma counting
    /// [`LUMA_WEIGHT`](Self::LUMA_WEIGHT).
    #[must_use]
    pub fn distance(self, other: Self) -> f32 {
        let luma = (self.luma - other.luma) * Self::LUMA_WEIGHT;
        let blue = self.blue - other.blue;
        let red = self.red - other.red;
        (luma * luma + blue * blue + red * red).sqrt()
    }

    /// The mean of `self` and `other`, weighted by `own` and `theirs`.
    fn weighted_with(self, own: u32, other: Self, theirs: u32) -> Self {
        let total = f64::from(own) + f64::from(theirs);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the mean of two components in range stays in range"
        )]
        let mean = |a: f32, b: f32| {
            ((f64::from(a) * f64::from(own) + f64::from(b) * f64::from(theirs)) / total) as f32
        };
        Self {
            luma: mean(self.luma, other.luma),
            blue: mean(self.blue, other.blue),
            red: mean(self.red, other.red),
        }
    }
}

/// The clothing colours of one person in one sampled frame of a reference video: their torso,
/// their legs, or both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothingSample {
    torso: Option<ClothingColour>,
    legs: Option<ClothingColour>,
}

impl ClothingSample {
    /// The sample of a torso of colour `torso` and legs of colour `legs`, or `None` when
    /// neither part was seen.
    #[must_use]
    pub const fn new(torso: Option<ClothingColour>, legs: Option<ClothingColour>) -> Option<Self> {
        if torso.is_none() && legs.is_none() {
            None
        } else {
            Some(Self { torso, legs })
        }
    }

    /// The colour of the torso, if it was seen.
    #[must_use]
    pub const fn torso(self) -> Option<ClothingColour> {
        self.torso
    }

    /// The colour of the legs, if they were seen.
    #[must_use]
    pub const fn legs(self) -> Option<ClothingColour> {
        self.legs
    }
}

/// The colour of one part of a person's clothes over a person track, and how many clothing
/// samples it was taken from (at least one).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignaturePart {
    colour: ClothingColour,
    samples: u32,
}

impl SignaturePart {
    /// The part of colour `colour` taken from `samples` clothing samples, or `None` from none.
    #[must_use]
    pub const fn new(colour: ClothingColour, samples: u32) -> Option<Self> {
        if samples == 0 {
            None
        } else {
            Some(Self { colour, samples })
        }
    }

    /// The colour of the part.
    #[must_use]
    pub const fn colour(self) -> ClothingColour {
        self.colour
    }

    /// How many clothing samples the colour was taken from. At least one.
    #[must_use]
    pub const fn samples(self) -> u32 {
        self.samples
    }

    fn merged(self, other: Self) -> Self {
        Self {
            colour: self
                .colour
                .weighted_with(self.samples, other.colour, other.samples),
            samples: self.samples.saturating_add(other.samples),
        }
    }
}

/// What a person track's clothes look like: for its torso and its legs, the median clothing
/// colour of the track's clothing samples, and how many samples each was taken from.
///
/// Invariant, checked on construction: at least one of the two parts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClothingSignature {
    torso: Option<SignaturePart>,
    legs: Option<SignaturePart>,
}

impl ClothingSignature {
    /// The signature of a torso `torso` and legs `legs`, or `None` when neither is known.
    #[must_use]
    pub const fn new(torso: Option<SignaturePart>, legs: Option<SignaturePart>) -> Option<Self> {
        if torso.is_none() && legs.is_none() {
            None
        } else {
            Some(Self { torso, legs })
        }
    }

    /// The signature of `samples`, the clothing samples of one person track: for each part,
    /// the median colour of the samples that saw it. `None` without samples.
    pub fn of_samples<'s>(samples: impl IntoIterator<Item = &'s ClothingSample>) -> Option<Self> {
        let (mut torsos, mut legs) = (Vec::new(), Vec::new());
        for sample in samples {
            torsos.extend(sample.torso);
            legs.extend(sample.legs);
        }
        let part = |colours: &[ClothingColour]| {
            let samples = u32::try_from(colours.len()).unwrap_or(u32::MAX);
            SignaturePart::new(ClothingColour::median_of(colours)?, samples)
        };
        Self::new(part(&torsos), part(&legs))
    }

    /// The torso, if it was seen.
    #[must_use]
    pub const fn torso(self) -> Option<SignaturePart> {
        self.torso
    }

    /// The legs, if they were seen.
    #[must_use]
    pub const fn legs(self) -> Option<SignaturePart> {
        self.legs
    }

    /// The signature of two person tracks joined: each part the mean of theirs, weighted by
    /// how many samples each was taken from.
    #[must_use]
    pub fn merged(self, other: Self) -> Self {
        let merge = |a: Option<SignaturePart>, b: Option<SignaturePart>| match (a, b) {
            (Some(a), Some(b)) => Some(a.merged(b)),
            (a, b) => a.or(b),
        };
        Self {
            torso: merge(self.torso, other.torso),
            legs: merge(self.legs, other.legs),
        }
    }

    /// The signature distance to `other`: the largest clothing distance of the parts both
    /// were seen with in at least `min_samples` samples, or `None` when they share no such
    /// part and cannot be compared.
    #[must_use]
    pub fn distance(self, other: Self, min_samples: u32) -> Option<f32> {
        let part = |a: Option<SignaturePart>, b: Option<SignaturePart>| {
            let (a, b) = (a?, b?);
            (a.samples >= min_samples && b.samples >= min_samples)
                .then(|| a.colour.distance(b.colour))
        };
        match (part(self.torso, other.torso), part(self.legs, other.legs)) {
            (Some(torso), Some(legs)) => Some(torso.max(legs)),
            (torso, legs) => torso.or(legs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colour(luma: f32, blue: f32, red: f32) -> ClothingColour {
        ClothingColour::new(luma, blue, red).unwrap()
    }

    fn part(colour: ClothingColour, samples: u32) -> Option<SignaturePart> {
        SignaturePart::new(colour, samples)
    }

    const WHITE: [u8; 3] = [240, 240, 240];
    const JEANS: [u8; 3] = [70, 100, 140];
    const RED: [u8; 3] = [180, 40, 40];

    fn signature(torso: [u8; 3], legs: [u8; 3], samples: u32) -> ClothingSignature {
        ClothingSignature::new(
            part(ClothingColour::of_pixel(torso), samples),
            part(ClothingColour::of_pixel(legs), samples),
        )
        .unwrap()
    }

    #[test]
    fn measures_grey_pixels_without_colour_differences() {
        for value in [0, 128, 255] {
            let grey = ClothingColour::of_pixel([value, value, value]);
            assert!((grey.luma() - f32::from(value) / 255.0).abs() < 1e-3);
            assert!(grey.blue().abs() < 1e-3);
            assert!(grey.red().abs() < 1e-3);
        }
    }

    #[test]
    fn tells_blue_and_red_by_their_colour_differences() {
        let blue = ClothingColour::of_pixel([0, 0, 255]);
        let red = ClothingColour::of_pixel([255, 0, 0]);
        assert!(blue.blue() > 0.4 && blue.red() < 0.0);
        assert!(red.red() > 0.4 && red.blue() < 0.0);
        for colour in [blue, red, ClothingColour::of_pixel([255, 255, 0])] {
            assert!(ClothingColour::new(colour.luma(), colour.blue(), colour.red()).is_ok());
        }
    }

    #[test]
    fn refuses_a_colour_out_of_range_or_not_a_number() {
        assert!(ClothingColour::new(1.1, 0.0, 0.0).is_err());
        assert!(ClothingColour::new(-0.1, 0.0, 0.0).is_err());
        assert!(ClothingColour::new(0.5, 0.6, 0.0).is_err());
        assert!(ClothingColour::new(0.5, 0.0, -0.6).is_err());
        assert!(ClothingColour::new(f32::NAN, 0.0, 0.0).is_err());
        assert!(ClothingColour::new(0.5, f32::INFINITY, 0.0).is_err());
        assert!(ClothingColour::new(0.0, -0.5, 0.5).is_ok());
        let error = ClothingColour::new(2.0, 0.0, 0.0).unwrap_err();
        assert!(error.to_string().contains("luma in [0, 1]"));
    }

    #[test]
    fn counts_luma_half_in_the_clothing_distance() {
        let dark = colour(0.2, 0.0, 0.0);
        let light = colour(0.6, 0.0, 0.0);
        assert!((dark.distance(light) - 0.2).abs() < 1e-6);
        let blueish = colour(0.2, 0.3, 0.0);
        assert!((dark.distance(blueish) - 0.3).abs() < 1e-6);
        assert_eq!(dark.distance(dark), 0.0);
        assert!((light.distance(dark) - dark.distance(light)).abs() < 1e-9);
    }

    #[test]
    fn takes_the_median_of_each_component() {
        let colours = [
            colour(0.1, 0.0, 0.2),
            colour(0.5, -0.1, 0.0),
            colour(0.9, 0.3, 0.1),
        ];
        assert_eq!(
            ClothingColour::median_of(&colours),
            Some(colour(0.5, 0.0, 0.1))
        );
        assert_eq!(
            ClothingColour::median_of(&colours[..2]),
            Some(colour(0.3, -0.05, 0.1))
        );
        assert_eq!(ClothingColour::median_of(&[]), None);
    }

    #[test]
    fn a_sample_or_signature_needs_one_part_at_least() {
        let white = ClothingColour::of_pixel(WHITE);
        assert!(ClothingSample::new(None, None).is_none());
        let torso_only = ClothingSample::new(Some(white), None).unwrap();
        assert_eq!(torso_only.torso(), Some(white));
        assert_eq!(torso_only.legs(), None);
        assert!(ClothingSignature::new(None, None).is_none());
        assert!(SignaturePart::new(white, 0).is_none());
        let signature = ClothingSignature::new(None, part(white, 2)).unwrap();
        assert_eq!(signature.torso(), None);
        assert_eq!(signature.legs().unwrap().samples(), 2);
        assert_eq!(signature.legs().unwrap().colour(), white);
    }

    #[test]
    fn takes_the_signature_of_samples_part_by_part() {
        let white = ClothingColour::of_pixel(WHITE);
        let jeans = ClothingColour::of_pixel(JEANS);
        let red = ClothingColour::of_pixel(RED);
        let samples = [
            ClothingSample::new(Some(white), Some(jeans)).unwrap(),
            ClothingSample::new(Some(white), None).unwrap(),
            // A frame where someone else's trousers were in the way.
            ClothingSample::new(Some(white), Some(red)).unwrap(),
            ClothingSample::new(None, Some(jeans)).unwrap(),
        ];
        let signature = ClothingSignature::of_samples(&samples).unwrap();
        assert_eq!(signature.torso().unwrap().samples(), 3);
        assert_eq!(signature.torso().unwrap().colour(), white);
        assert_eq!(signature.legs().unwrap().samples(), 3);
        assert_eq!(signature.legs().unwrap().colour(), jeans, "the median");
        assert_eq!(ClothingSignature::of_samples(&[]), None);
    }

    #[test]
    fn merges_signatures_weighted_by_their_samples() {
        let a = ClothingSignature::new(part(colour(0.2, 0.0, 0.0), 3), None).unwrap();
        let b = ClothingSignature::new(
            part(colour(0.6, 0.4, -0.4), 1),
            part(colour(0.5, 0.0, 0.0), 2),
        )
        .unwrap();
        let merged = a.merged(b);
        let torso = merged.torso().unwrap();
        assert_eq!(torso.samples(), 4);
        assert!((torso.colour().luma() - 0.3).abs() < 1e-6);
        assert!((torso.colour().blue() - 0.1).abs() < 1e-6);
        assert!((torso.colour().red() + 0.1).abs() < 1e-6);
        assert_eq!(merged.legs(), b.legs());
        assert_eq!(b.merged(a), merged);
    }

    #[test]
    fn tells_two_children_in_white_shirts_apart_by_their_trousers() {
        let jeans = signature(WHITE, JEANS, 10);
        let red = signature(WHITE, RED, 10);
        let distance = jeans.distance(red, 5).unwrap();
        assert!(distance > 0.3, "{distance}");
        assert!(jeans.distance(jeans, 5).unwrap() < 1e-6);
    }

    #[test]
    fn compares_only_the_parts_both_were_seen_with_often_enough() {
        let close_up =
            ClothingSignature::new(part(ClothingColour::of_pixel(WHITE), 10), None).unwrap();
        let wide = signature(WHITE, RED, 10);
        assert!(close_up.distance(wide, 5).unwrap() < 1e-6, "the torso only");
        let legs_only =
            ClothingSignature::new(None, part(ClothingColour::of_pixel(RED), 10)).unwrap();
        assert_eq!(close_up.distance(legs_only, 5), None);
        let glimpse = signature(WHITE, RED, 4);
        assert_eq!(wide.distance(glimpse, 5), None, "too few samples");
        assert!(wide.distance(glimpse, 4).is_some());
    }
}
