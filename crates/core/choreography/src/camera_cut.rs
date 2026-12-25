//! Camera cuts: where a reference video switches to another camera or shot, found from the
//! frame histograms of its sampled frames.

use core::fmt;
use core::time::Duration;

use crate::Timestamp;

/// The colours of a whole frame of a reference video, as a few numbers: the share of its pixels
/// in each of [`FrameHistogram::BINS`] colour bins, red, green and blue each cut into
/// [`FrameHistogram::LEVELS`] equal levels.
///
/// The media adapter counts the pixels of a frame into bins with [`FrameHistogram::bin_of`];
/// only the counts leave it, never a pixel. Invariants, checked on construction: the shares are
/// finite, not negative, and add up to 1.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameHistogram {
    shares: [f32; Self::BINS],
}

/// Why a frame histogram cannot be made: no pixel was counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmptyFrameHistogram;

impl fmt::Display for EmptyFrameHistogram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a frame histogram needs at least one pixel")
    }
}

impl std::error::Error for EmptyFrameHistogram {}

impl FrameHistogram {
    /// How many equal levels each of red, green and blue is cut into.
    pub const LEVELS: usize = 4;
    /// How many colour bins a frame histogram has: one per level of red, green and blue.
    pub const BINS: usize = Self::LEVELS * Self::LEVELS * Self::LEVELS;

    /// The bin a pixel of red, green and blue values `rgb` counts in.
    #[must_use]
    pub fn bin_of([red, green, blue]: [u8; 3]) -> usize {
        // 256 / LEVELS values per level: the top two bits of each channel.
        let level = |value: u8| usize::from(value >> 6);
        (level(red) * Self::LEVELS + level(green)) * Self::LEVELS + level(blue)
    }

    /// The histogram of `counts`, how many pixels counted in each bin.
    ///
    /// # Errors
    ///
    /// Returns [`EmptyFrameHistogram`] when no pixel was counted.
    pub fn from_counts(counts: &[u32; Self::BINS]) -> Result<Self, EmptyFrameHistogram> {
        let total: u64 = counts.iter().map(|&count| u64::from(count)).sum();
        if total == 0 {
            return Err(EmptyFrameHistogram);
        }
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "pixel counts of a frame are far below 2^52; a share in [0, 1] fits an f32"
        )]
        let shares = counts.map(|count| (f64::from(count) / total as f64) as f32);
        Ok(Self { shares })
    }

    /// The share of the pixels in each bin, adding up to 1.
    #[must_use]
    pub const fn shares(&self) -> &[f32; Self::BINS] {
        &self.shares
    }

    /// The picture change from `self` to `other`: half the sum of the differences of their
    /// shares, from 0 (the same colours) to 1 (no colour in common).
    #[must_use]
    pub fn change_to(&self, other: &Self) -> f32 {
        let sum: f32 = self
            .shares
            .iter()
            .zip(&other.shares)
            .map(|(a, b)| (a - b).abs())
            .sum();
        (sum / 2.0).clamp(0.0, 1.0)
    }
}

/// The camera cuts of a reference video: the timestamps of the first sampled frame of each new
/// shot, in increasing order. A video without camera cuts is one shot.
///
/// Invariant, checked on construction: the timestamps strictly increase.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CameraCuts {
    cuts: Vec<Timestamp>,
}

/// Why camera cuts are not valid: two of them are not in strictly increasing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraCutsError {
    /// The cut before.
    pub previous: Timestamp,
    /// The cut that does not come after it.
    pub next: Timestamp,
}

impl fmt::Display for CameraCutsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "camera cuts must strictly increase, but {:?} follows {:?}",
            self.next.offset(),
            self.previous.offset()
        )
    }
}

impl std::error::Error for CameraCutsError {}

impl CameraCuts {
    /// No camera cut: the whole video is one shot.
    #[must_use]
    pub const fn none() -> Self {
        Self { cuts: Vec::new() }
    }

    /// The camera cuts at `cuts`.
    ///
    /// # Errors
    ///
    /// Returns [`CameraCutsError`] when the timestamps do not strictly increase.
    pub fn new(cuts: Vec<Timestamp>) -> Result<Self, CameraCutsError> {
        if let Some(pair) = cuts.windows(2).find(|pair| pair[1] <= pair[0]) {
            return Err(CameraCutsError {
                previous: pair[0],
                next: pair[1],
            });
        }
        Ok(Self { cuts })
    }

    /// The timestamps of the cuts, in increasing order.
    #[must_use]
    pub fn timestamps(&self) -> &[Timestamp] {
        &self.cuts
    }

    /// Whether there is no camera cut.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cuts.is_empty()
    }

    /// How many camera cuts there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cuts.len()
    }

    /// Whether a camera cut lies at `timestamp`: the frame there starts a new shot.
    #[must_use]
    pub fn is_cut(&self, timestamp: Timestamp) -> bool {
        self.cuts.binary_search(&timestamp).is_ok()
    }

    /// The shot `timestamp` lies in, counted from 0: how many cuts lie at or before it.
    #[must_use]
    pub fn shot_of(&self, timestamp: Timestamp) -> usize {
        self.cuts.partition_point(|&cut| cut <= timestamp)
    }

    /// Whether a camera cut lies between `from` and `to`, two moments in either order: they
    /// are in different shots.
    #[must_use]
    pub fn between(&self, from: Timestamp, to: Timestamp) -> bool {
        self.shot_of(from) != self.shot_of(to)
    }
}

/// When picture changes make a camera cut:
///
/// - the **cut change**: the picture change of a hard cut, and between the frames before and
///   after a soft transition, at least this (0.3 by default);
/// - the **transition step**: each picture change of a soft transition at least this (0.12 by
///   default), at most the cut change;
/// - the **transition length**: a soft transition lasts at most this long (2 s by default), from
///   its frame before to its frame after.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutLimits {
    cut_change: f32,
    transition_step: f32,
    transition_length: Duration,
}

/// Why cut limits are not valid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CutLimitsError {
    /// The cut change is not in (0, 1]. Holds the value.
    CutChange(f32),
    /// The transition step is not in (0, cut change]. Holds the value.
    TransitionStep(f32),
}

impl fmt::Display for CutLimitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CutChange(value) => {
                write!(
                    f,
                    "a cut change must be more than 0 and at most 1, not {value}"
                )
            }
            Self::TransitionStep(value) => write!(
                f,
                "a transition step must be more than 0 and at most the cut change, not {value}"
            ),
        }
    }
}

impl std::error::Error for CutLimitsError {}

impl CutLimits {
    /// The cut change used by default.
    pub const DEFAULT_CUT_CHANGE: f32 = 0.3;
    /// The transition step used by default.
    pub const DEFAULT_TRANSITION_STEP: f32 = 0.12;
    /// The transition length used by default.
    pub const DEFAULT_TRANSITION_LENGTH: Duration = Duration::from_secs(2);
    /// The limits used by default.
    pub const DEFAULT: Self = Self {
        cut_change: Self::DEFAULT_CUT_CHANGE,
        transition_step: Self::DEFAULT_TRANSITION_STEP,
        transition_length: Self::DEFAULT_TRANSITION_LENGTH,
    };

    /// Limits of a cut change of `cut_change`, a transition step of `transition_step` and a
    /// transition length of `transition_length`.
    ///
    /// # Errors
    ///
    /// Returns [`CutLimitsError::CutChange`] unless `cut_change` lies in (0, 1], and
    /// [`CutLimitsError::TransitionStep`] unless `transition_step` lies in (0, `cut_change`].
    pub fn new(
        cut_change: f32,
        transition_step: f32,
        transition_length: Duration,
    ) -> Result<Self, CutLimitsError> {
        if !(cut_change > 0.0 && cut_change <= 1.0) {
            return Err(CutLimitsError::CutChange(cut_change));
        }
        if !(transition_step > 0.0 && transition_step <= cut_change) {
            return Err(CutLimitsError::TransitionStep(transition_step));
        }
        Ok(Self {
            cut_change,
            transition_step,
            transition_length,
        })
    }

    /// The cut change.
    #[must_use]
    pub const fn cut_change(self) -> f32 {
        self.cut_change
    }

    /// The transition step.
    #[must_use]
    pub const fn transition_step(self) -> f32 {
        self.transition_step
    }

    /// The transition length.
    #[must_use]
    pub const fn transition_length(self) -> Duration {
        self.transition_length
    }
}

impl Default for CutLimits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Finds the camera cuts of a reference video from the frame histograms of its sampled frames,
/// by the [`CutLimits`].
///
/// - A **hard cut** is a picture change of at least the cut change between two consecutive
///   frames that lasts: the frame after them still differs from the frame before by the cut
///   change. A flash, a frame unlike the frames on both sides of it, is no cut.
/// - A **soft transition** is a run of consecutive picture changes, each of at least the
///   transition step and none a hard cut, lasting at most the transition length from the frame
///   before it to the frame after it, which differ by at least the cut change. It gives a camera
///   cut at its first changed frame and another at its last, so that the frames in between,
///   which show neither shot clearly, are a short shot of their own.
/// - A longer run is the camera or the people moving, not a transition: only its hard cuts
///   count.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CutDetection {
    limits: CutLimits,
}

impl CutDetection {
    /// Cut detection with `limits`.
    #[must_use]
    pub const fn new(limits: CutLimits) -> Self {
        Self { limits }
    }

    /// The cut limits.
    #[must_use]
    pub const fn limits(self) -> CutLimits {
        self.limits
    }

    /// The camera cuts among `frames`, the sampled frames of a video with their frame
    /// histograms, in strictly increasing timestamp order. A frame without a histogram (it
    /// could not be read) breaks the picture changes: no cut is found next to it.
    #[must_use]
    pub fn detect(self, frames: &[(Timestamp, Option<FrameHistogram>)]) -> CameraCuts {
        // `changes[i]` is the picture change from frame i - 1 to frame i; none for frame 0.
        let changes: Vec<Option<f32>> = (0..frames.len())
            .map(|index| Self::change(frames, index.checked_sub(1)?, index))
            .collect();
        let active = |index: usize| {
            changes
                .get(index)
                .copied()
                .flatten()
                .is_some_and(|change| change >= self.limits.transition_step)
        };
        let mut cuts = Vec::new();
        let mut start = 1;
        while start < frames.len() {
            if !active(start) {
                start += 1;
                continue;
            }
            let mut end = start;
            while active(end + 1) {
                end += 1;
            }
            self.cuts_in_run(frames, &changes, start, end, &mut cuts);
            start = end + 1;
        }
        CameraCuts::new(cuts)
            .unwrap_or_else(|_| unreachable!("cuts are found in increasing frame order"))
    }

    /// Adds to `cuts` the camera cuts of the run of picture changes from frame `start` to frame
    /// `end`, each into its frame from the one before.
    fn cuts_in_run(
        self,
        frames: &[(Timestamp, Option<FrameHistogram>)],
        changes: &[Option<f32>],
        start: usize,
        end: usize,
        cuts: &mut Vec<Timestamp>,
    ) {
        let hard: Vec<usize> = (start..=end)
            .filter(|&index| self.is_hard_cut(frames, changes, index))
            .collect();
        if !hard.is_empty() {
            cuts.extend(hard.into_iter().map(|index| frames[index].0));
            return;
        }
        if end == start {
            return;
        }
        let before = start - 1;
        let length = frames[end]
            .0
            .offset()
            .saturating_sub(frames[before].0.offset());
        let differs = Self::change(frames, before, end)
            .is_some_and(|change| change >= self.limits.cut_change);
        if length <= self.limits.transition_length && differs {
            cuts.push(frames[start].0);
            cuts.push(frames[end].0);
        }
    }

    /// Whether the picture change into frame `index` is a hard cut: at least the cut change,
    /// and lasting: the frame after it, if any, still that different from the frame before,
    /// and it still that different from the frame two before, if any. Neither a flash nor the
    /// frame after a flash is a cut.
    fn is_hard_cut(
        self,
        frames: &[(Timestamp, Option<FrameHistogram>)],
        changes: &[Option<f32>],
        index: usize,
    ) -> bool {
        let cut_change = self.limits.cut_change;
        let differs = |from: usize, to: usize| {
            Self::change(frames, from, to).is_some_and(|change| change >= cut_change)
        };
        changes[index].is_some_and(|change| change >= cut_change)
            && (index + 1 >= frames.len() || differs(index - 1, index + 1))
            && (index < 2 || differs(index - 2, index))
    }

    /// The picture change from frame `from` to frame `to`, when both have a histogram.
    fn change(
        frames: &[(Timestamp, Option<FrameHistogram>)],
        from: usize,
        to: usize,
    ) -> Option<f32> {
        let from = frames.get(from)?.1.as_ref()?;
        let to = frames.get(to)?.1.as_ref()?;
        Some(from.change_to(to))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(index: u64) -> Timestamp {
        Timestamp::from_millis(index * 100)
    }

    /// A dissolve from colour bin `from` to colour bin `to`, `progress` of the way.
    fn blend(from: usize, to: usize, progress: f32) -> FrameHistogram {
        let mut counts = [0_u32; FrameHistogram::BINS];
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "test progress lies in [0, 1]"
        )]
        let moved = (progress * 1000.0).round() as u32;
        counts[from] += 1000 - moved;
        counts[to] += moved;
        FrameHistogram::from_counts(&counts).unwrap()
    }

    /// A shot that shows only colour bin `bin`.
    fn shot(bin: usize) -> FrameHistogram {
        blend(bin, bin, 0.0)
    }

    /// Frames 100 ms apart with the histograms `histograms`.
    fn frames(histograms: Vec<FrameHistogram>) -> Vec<(Timestamp, Option<FrameHistogram>)> {
        histograms
            .into_iter()
            .enumerate()
            .map(|(index, histogram)| (at(index as u64), Some(histogram)))
            .collect()
    }

    fn detect(histograms: Vec<FrameHistogram>) -> Vec<Timestamp> {
        CutDetection::default()
            .detect(&frames(histograms))
            .timestamps()
            .to_vec()
    }

    #[test]
    fn bins_a_pixel_by_the_level_of_each_channel() {
        assert_eq!(FrameHistogram::bin_of([0, 0, 0]), 0);
        assert_eq!(FrameHistogram::bin_of([0, 0, 255]), 3);
        assert_eq!(FrameHistogram::bin_of([0, 64, 0]), 4);
        assert_eq!(FrameHistogram::bin_of([255, 0, 0]), 48);
        assert_eq!(FrameHistogram::bin_of([255, 255, 255]), 63);
        assert_eq!(FrameHistogram::bin_of([63, 127, 191]), 6);
    }

    #[test]
    fn makes_shares_that_add_up_to_one_from_counts() {
        let mut counts = [0_u32; FrameHistogram::BINS];
        counts[0] = 3;
        counts[63] = 1;
        let histogram = FrameHistogram::from_counts(&counts).unwrap();
        assert!((histogram.shares()[0] - 0.75).abs() < 1e-6);
        assert!((histogram.shares()[63] - 0.25).abs() < 1e-6);
        assert!((histogram.shares().iter().sum::<f32>() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn refuses_a_histogram_without_pixels() {
        assert_eq!(
            FrameHistogram::from_counts(&[0; FrameHistogram::BINS]),
            Err(EmptyFrameHistogram)
        );
        assert_eq!(
            EmptyFrameHistogram.to_string(),
            "a frame histogram needs at least one pixel"
        );
    }

    #[test]
    fn counts_a_huge_frame_without_overflow() {
        let histogram = FrameHistogram::from_counts(&[u32::MAX; FrameHistogram::BINS]).unwrap();
        assert!((histogram.shares()[7] - 1.0 / 64.0).abs() < 1e-6);
    }

    #[test]
    fn measures_the_picture_change_from_zero_to_one() {
        assert_eq!(shot(1).change_to(&shot(1)), 0.0);
        assert_eq!(shot(1).change_to(&shot(2)), 1.0);
        assert!((blend(1, 0, 0.5).change_to(&shot(1)) - 0.5).abs() < 1e-6);
        assert!((shot(1).change_to(&blend(1, 0, 0.5)) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn finds_a_hard_cut_at_the_first_frame_of_the_new_shot() {
        let cuts = detect(vec![shot(1), shot(1), shot(1), shot(2), shot(2), shot(2)]);
        assert_eq!(cuts, vec![at(3)]);
    }

    #[test]
    fn finds_no_cut_when_the_picture_changes_little() {
        let histograms = (0..30)
            .map(|index: u8| blend(1, 0, 0.5 + 0.01 * f32::from(index % 5)))
            .collect();
        assert_eq!(detect(histograms).len(), 0);
    }

    #[test]
    fn finds_nothing_in_no_frame_or_a_single_frame() {
        assert_eq!(detect(Vec::new()).len(), 0);
        assert_eq!(detect(vec![shot(1)]).len(), 0);
    }

    #[test]
    fn a_flash_is_no_cut() {
        let cuts = detect(vec![shot(1), shot(1), shot(2), shot(1), shot(1)]);
        assert_eq!(cuts.len(), 0, "{cuts:?}");
    }

    #[test]
    fn finds_a_cut_into_the_last_frame() {
        assert_eq!(detect(vec![shot(1), shot(1), shot(2)]), vec![at(2)]);
    }

    #[test]
    fn finds_a_hard_cut_exactly_at_the_cut_change() {
        let cuts = detect(vec![shot(1), shot(1), blend(1, 0, 0.3), blend(1, 0, 0.3)]);
        assert_eq!(cuts, vec![at(2)]);
        assert_eq!(
            detect(vec![shot(1), shot(1), blend(1, 0, 0.29), blend(1, 0, 0.29)]).len(),
            0
        );
    }

    #[test]
    fn turns_a_soft_transition_into_cuts_at_its_first_and_last_frame() {
        // A dissolve from bin 1 to bin 2 in five steps of 0.2, frames 2 to 6.
        let mut histograms = vec![shot(1), shot(1)];
        histograms.extend((1..=5_u8).map(|step| blend(1, 2, 0.2 * f32::from(step))));
        histograms.extend([shot(2), shot(2)]);
        assert_eq!(detect(histograms), vec![at(2), at(6)]);
    }

    #[test]
    fn a_long_run_of_changes_is_motion_not_a_transition() {
        // 31 steps of 0.15 back and forth: 3.1 s of moving colours, beyond the transition
        // length, ending 0.75 away from where it started.
        let wave = [
            0.0, 0.15, 0.3, 0.45, 0.6, 0.75, 0.9, 0.75, 0.6, 0.45, 0.3, 0.15,
        ];
        let histograms = (0..32)
            .map(|index| blend(1, 2, wave[index % wave.len()]))
            .collect();
        assert_eq!(detect(histograms).len(), 0);
    }

    #[test]
    fn finds_a_hard_cut_inside_a_run_of_motion() {
        // Moderate changes around a hard cut: only the hard cut counts.
        let histograms = vec![
            shot(1),
            blend(1, 0, 0.15),
            blend(1, 0, 0.3),
            shot(3),
            blend(3, 0, 0.15),
            blend(3, 0, 0.3),
            blend(3, 0, 0.3),
        ];
        assert_eq!(detect(histograms), vec![at(3)]);
    }

    #[test]
    fn a_run_that_comes_back_to_the_same_picture_is_no_transition() {
        let histograms = vec![
            shot(1),
            shot(1),
            blend(1, 0, 0.2),
            blend(1, 0, 0.4),
            blend(1, 0, 0.2),
            shot(1),
            shot(1),
        ];
        assert_eq!(detect(histograms).len(), 0);
    }

    #[test]
    fn finds_no_cut_next_to_a_frame_without_a_histogram() {
        let mut frames = frames(vec![shot(1), shot(1), shot(2), shot(2)]);
        frames[2].1 = None;
        assert_eq!(CutDetection::default().detect(&frames).len(), 0);
    }

    #[test]
    fn tells_the_shot_of_a_timestamp() {
        let cuts = CameraCuts::new(vec![at(3), at(7)]).unwrap();
        assert_eq!(cuts.shot_of(at(0)), 0);
        assert_eq!(cuts.shot_of(at(2)), 0);
        assert_eq!(cuts.shot_of(at(3)), 1, "a cut starts the new shot");
        assert_eq!(cuts.shot_of(at(6)), 1);
        assert_eq!(cuts.shot_of(at(7)), 2);
        assert_eq!(cuts.shot_of(at(100)), 2);
        assert!(cuts.between(at(2), at(3)));
        assert!(cuts.between(at(8), at(1)));
        assert!(!cuts.between(at(3), at(6)));
        assert!(cuts.is_cut(at(7)));
        assert!(!cuts.is_cut(at(6)));
        assert_eq!(cuts.len(), 2);
        assert!(!cuts.is_empty());
    }

    #[test]
    fn a_video_without_cuts_is_one_shot() {
        let cuts = CameraCuts::none();
        assert_eq!(cuts.len(), 0);
        assert_eq!(cuts.shot_of(at(50)), 0);
        assert!(!cuts.between(at(0), at(50)));
        assert_eq!(cuts, CameraCuts::default());
    }

    #[test]
    fn refuses_cuts_out_of_order_or_twice() {
        assert_eq!(
            CameraCuts::new(vec![at(5), at(5)]),
            Err(CameraCutsError {
                previous: at(5),
                next: at(5)
            })
        );
        assert!(CameraCuts::new(vec![at(5), at(4)]).is_err());
        assert!(
            CameraCutsError {
                previous: at(5),
                next: at(4)
            }
            .to_string()
            .contains("strictly increase")
        );
    }

    #[test]
    fn validates_the_cut_limits() {
        let limits = CutLimits::new(0.5, 0.1, Duration::from_secs(1)).unwrap();
        assert_eq!(limits.cut_change(), 0.5);
        assert_eq!(limits.transition_step(), 0.1);
        assert_eq!(limits.transition_length(), Duration::from_secs(1));
        assert!(CutLimits::new(1.0, 1.0, Duration::ZERO).is_ok());
        assert_eq!(
            CutLimits::new(0.0, 0.1, Duration::ZERO),
            Err(CutLimitsError::CutChange(0.0))
        );
        assert_eq!(
            CutLimits::new(1.5, 0.1, Duration::ZERO),
            Err(CutLimitsError::CutChange(1.5))
        );
        assert!(matches!(
            CutLimits::new(f32::NAN, 0.1, Duration::ZERO),
            Err(CutLimitsError::CutChange(_))
        ));
        assert_eq!(
            CutLimits::new(0.3, 0.4, Duration::ZERO),
            Err(CutLimitsError::TransitionStep(0.4))
        );
        assert_eq!(
            CutLimits::new(0.3, 0.0, Duration::ZERO),
            Err(CutLimitsError::TransitionStep(0.0))
        );
        assert_eq!(CutLimits::default(), CutLimits::DEFAULT);
        assert_eq!(CutDetection::default().limits(), CutLimits::DEFAULT);
        assert!(
            CutLimitsError::CutChange(2.0)
                .to_string()
                .contains("cut change")
        );
        assert!(
            CutLimitsError::TransitionStep(2.0)
                .to_string()
                .contains("transition step")
        );
    }

    #[test]
    fn a_soft_transition_longer_than_the_transition_length_is_not_one() {
        let limits = CutLimits::new(0.3, 0.12, Duration::from_millis(300)).unwrap();
        let histograms = vec![
            shot(1),
            blend(1, 0, 0.2),
            blend(1, 0, 0.4),
            blend(1, 0, 0.6),
            blend(1, 0, 0.8),
            shot(0),
        ];
        let cuts = CutDetection::new(limits).detect(&frames(histograms));
        assert_eq!(cuts.len(), 0, "{cuts:?}");
    }
}
