//! Choreography extraction: turning a reference video into its cast, from which the
//! choreography is derived.

use core::fmt;
use core::ops::ControlFlow;
use core::time::Duration;

use body::{Confidence, PoseEstimator, PoseEstimatorError};

use crate::{
    AppearanceSampler, Cancellation, Cast, CastAssembly, CastError, ChoreographyError,
    FrameDecoder, FrameDecoderError, FrameRate, ObservedFrame, ObservedPerson, Timestamp,
    VideoInfo,
};

/// The default sampling rate of choreography extraction, in frames per second.
///
/// A move lasts 0.5–1 s, so 10 fps gives 5 to 10 pose samples per move on a 100 ms grid, finer
/// than the lag tolerance. A 3-minute video then costs about 1 800 pose estimations, about
/// 1–2 minutes on a CPU-only school laptop (see ADR 0002), instead of three times as many at a
/// native 30 fps.
pub const DEFAULT_SAMPLING_FPS: f64 = 10.0;

/// How far along the video timeline choreography extraction has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractionProgress {
    reached: Timestamp,
    duration: Duration,
}

impl ExtractionProgress {
    /// Extraction has processed the frame at `reached`, in a video of length `duration`.
    #[must_use]
    pub const fn new(reached: Timestamp, duration: Duration) -> Self {
        Self { reached, duration }
    }

    /// The timestamp of the last processed frame.
    #[must_use]
    pub const fn reached(self) -> Timestamp {
        self.reached
    }

    /// The length of the video.
    #[must_use]
    pub const fn duration(self) -> Duration {
        self.duration
    }

    /// The share of the video processed so far, in [0, 1]. A zero-length video counts as
    /// fully processed.
    #[must_use]
    pub fn fraction(self) -> f64 {
        if self.duration.is_zero() {
            return 1.0;
        }
        (self.reached.as_secs_f64() / self.duration.as_secs_f64()).min(1.0)
    }
}

/// Why choreography extraction failed.
#[derive(Debug, Clone, PartialEq)]
pub enum ExtractionError {
    /// The video has no frames.
    EmptyVideo,
    /// Nobody who could be the reference dancer was found in the video.
    NoDancerFound,
    /// The video could not be read or decoded.
    Decoder(FrameDecoderError),
    /// The pose estimator failed on a frame.
    Estimator(PoseEstimatorError),
    /// The frame decoder streamed frames out of order or beyond the end of the video.
    InconsistentFrames(ChoreographyError),
    /// The person tracks did not make a valid cast, which is a bug.
    InvalidCast(CastError),
    /// Extraction was cancelled.
    Cancelled,
}

impl From<FrameDecoderError> for ExtractionError {
    fn from(error: FrameDecoderError) -> Self {
        match error {
            FrameDecoderError::Cancelled => Self::Cancelled,
            other => Self::Decoder(other),
        }
    }
}

impl fmt::Display for ExtractionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyVideo => write!(f, "the video has no frames"),
            Self::NoDancerFound => write!(f, "nobody was found dancing in the video"),
            Self::Decoder(error) => write!(f, "{error}"),
            Self::Estimator(error) => write!(f, "{error}"),
            Self::InconsistentFrames(error) => {
                write!(f, "the video decoder returned inconsistent frames: {error}")
            }
            Self::InvalidCast(error) => write!(f, "the people found make no valid cast: {error}"),
            Self::Cancelled => write!(f, "processing the video was cancelled"),
        }
    }
}

impl std::error::Error for ExtractionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Decoder(error) => Some(error),
            Self::Estimator(error) => Some(error),
            Self::InconsistentFrames(error) => Some(error),
            Self::InvalidCast(error) => Some(error),
            Self::EmptyVideo | Self::NoDancerFound | Self::Cancelled => None,
        }
    }
}

/// Application service: extracts the cast of a reference video, from which its choreography
/// is derived.
///
/// It decodes the video at the sampling rate, runs the pose estimator on each frame and, with
/// an [`AppearanceSampler`], reads its frame histogram and each person's clothing sample, then
/// assembles the cast with a [`CastAssembly`]: cut detection, person tracking, track stitching,
/// re-linking across camera cuts and candidate ranking. Pose estimation, the slow part, runs
/// once: the teacher can then choose any candidate as the reference dancer without processing
/// the video again. Frames are processed one at a time and never kept; only the poses and the
/// few numbers the sampler reads are.
pub struct ChoreographyExtractor<'p, D: ?Sized, E: ?Sized> {
    decoder: &'p D,
    estimator: &'p mut E,
    threshold: Confidence,
    sampling_rate: FrameRate,
    appearance: Option<&'p dyn AppearanceSampler>,
}

impl<'p, D, E> ChoreographyExtractor<'p, D, E>
where
    D: FrameDecoder + ?Sized,
    E: PoseEstimator + ?Sized,
{
    /// An extractor using `decoder` and `estimator`, trusting only keypoints reliable under the
    /// pose model's `threshold`, sampling at [`DEFAULT_SAMPLING_FPS`].
    #[must_use]
    pub fn new(decoder: &'p D, estimator: &'p mut E, threshold: Confidence) -> Self {
        Self {
            decoder,
            estimator,
            threshold,
            sampling_rate: default_sampling_rate(),
            appearance: None,
        }
    }

    /// The same extractor, reading frame histograms and clothing samples with `appearance`, so
    /// that camera cuts are found and the tracks of one person re-linked across them. Without
    /// it, the video counts as one shot and nobody is re-linked.
    #[must_use]
    pub fn with_appearance(mut self, appearance: &'p dyn AppearanceSampler) -> Self {
        self.appearance = Some(appearance);
        self
    }

    /// The same extractor, sampling at `sampling_rate` instead.
    #[must_use]
    pub const fn with_sampling_rate(mut self, sampling_rate: FrameRate) -> Self {
        self.sampling_rate = sampling_rate;
        self
    }

    /// How often frames are sampled from the video.
    #[must_use]
    pub const fn sampling_rate(&self) -> FrameRate {
        self.sampling_rate
    }

    /// Extracts the cast of `video`: everyone found in it, tracked across frames, with the
    /// candidates for the reference dancer ranked and the best one proposed.
    ///
    /// Reports progress through `on_progress` after each processed frame. Stops at the first
    /// failure, and as soon as possible once `cancellation` is cancelled.
    ///
    /// # Errors
    ///
    /// - [`ExtractionError::EmptyVideo`] when the video has no frames;
    /// - [`ExtractionError::NoDancerFound`] when nobody could be the reference dancer;
    /// - [`ExtractionError::Decoder`] when the video cannot be read or decoded;
    /// - [`ExtractionError::Estimator`] when the pose estimator fails, which stops decoding;
    /// - [`ExtractionError::InconsistentFrames`] when the decoder breaks its contract;
    /// - [`ExtractionError::Cancelled`] when `cancellation` was cancelled.
    pub fn extract(
        &mut self,
        video: &D::Video,
        on_progress: &mut dyn FnMut(ExtractionProgress),
        cancellation: &Cancellation,
    ) -> Result<Cast, ExtractionError> {
        let info = self.decoder.probe(video)?;
        if info.duration().is_zero() {
            return Err(ExtractionError::EmptyVideo);
        }
        if cancellation.is_cancelled() {
            return Err(ExtractionError::Cancelled);
        }

        let estimator = &mut *self.estimator;
        let appearance = self.appearance;
        let threshold = self.threshold;
        let mut frames: Vec<ObservedFrame> = Vec::new();
        let mut failure = None;
        let decoded = self.decoder.decode(
            video,
            self.sampling_rate,
            &mut |decoded| {
                if cancellation.is_cancelled() {
                    failure = Some(ExtractionError::Cancelled);
                    return ControlFlow::Break(());
                }
                let (timestamp, frame) = decoded.into_parts();
                if let Err(error) = in_order(frames.last(), timestamp, info) {
                    failure = Some(ExtractionError::InconsistentFrames(error));
                    return ControlFlow::Break(());
                }
                let poses = match estimator.estimate(&frame) {
                    Ok(people) => people,
                    Err(error) => {
                        failure = Some(ExtractionError::Estimator(error));
                        return ControlFlow::Break(());
                    }
                };
                let people = poses
                    .into_iter()
                    .map(|pose| {
                        let clothing = appearance
                            .and_then(|sampler| sampler.clothing_sample(&frame, &pose, threshold));
                        ObservedPerson::new(pose, clothing)
                    })
                    .collect();
                let histogram = appearance.and_then(|sampler| sampler.frame_histogram(&frame));
                drop(frame);
                frames.push(ObservedFrame::new(timestamp, people, histogram));
                on_progress(ExtractionProgress::new(timestamp, info.duration()));
                ControlFlow::Continue(())
            },
            cancellation,
        );
        if let Some(failure) = failure {
            return Err(failure);
        }
        decoded?;
        CastAssembly::new(self.threshold, self.sampling_rate).assemble(info, frames)
    }
}

/// Whether a frame at `timestamp` may follow the frame `last` in a video described by `info`:
/// after it, and within the video.
fn in_order(
    last: Option<&ObservedFrame>,
    timestamp: Timestamp,
    info: VideoInfo,
) -> Result<(), ChoreographyError> {
    if let Some(previous) = last.map(ObservedFrame::timestamp)
        && timestamp <= previous
    {
        return Err(ChoreographyError::NotIncreasing {
            previous,
            next: timestamp,
        });
    }
    if !info.contains(timestamp) {
        return Err(ChoreographyError::BeyondVideo {
            timestamp,
            duration: info.duration(),
        });
    }
    Ok(())
}

/// [`DEFAULT_SAMPLING_FPS`] as a frame rate.
fn default_sampling_rate() -> FrameRate {
    FrameRate::new(DEFAULT_SAMPLING_FPS).expect("the default sampling rate is finite and positive")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pose_at, rate, threshold};
    use crate::{
        ClothingColour, ClothingSample, DecodedFrame, FrameHistogram, PoseSample, TrackId,
    };
    use body::{Confidence, Frame, Pose};
    use std::cell::Cell;

    /// What the fake estimator finds in a frame, encoded in the frame's single pixel.
    const NOBODY: u8 = 0;
    const DANCER: u8 = 1;
    const BROKEN: u8 = 2;

    /// A fake decoder whose video is a list of frames, each a timestamp in milliseconds and
    /// what the fake estimator will find in it. It ignores the sampling rate.
    struct FakeDecoder {
        duration: Duration,
        frames: Vec<(u64, u8)>,
        probe_error: Option<FrameDecoderError>,
        decode_error: Option<FrameDecoderError>,
        /// Cancels this request after handing over the frame with this index.
        cancel_after: Option<(usize, Cancellation)>,
        /// Whether the decoder leaves it to the consumer to notice cancellation.
        ignores_cancellation: bool,
        decoded: Cell<usize>,
    }

    impl FakeDecoder {
        fn new(duration_millis: u64, frames: &[(u64, u8)]) -> Self {
            Self {
                duration: Duration::from_millis(duration_millis),
                frames: frames.to_vec(),
                probe_error: None,
                decode_error: None,
                cancel_after: None,
                ignores_cancellation: false,
                decoded: Cell::new(0),
            }
        }

        /// A video of `count` frames, 100 ms apart, each with the dancer.
        fn dancing(count: u64) -> Self {
            let frames: Vec<_> = (0..count).map(|index| (index * 100, DANCER)).collect();
            Self::new(count * 100, &frames)
        }
    }

    impl FrameDecoder for FakeDecoder {
        type Video = ();

        fn probe(&self, (): &()) -> Result<VideoInfo, FrameDecoderError> {
            match &self.probe_error {
                Some(error) => Err(error.clone()),
                None => Ok(VideoInfo::new(self.duration, rate(25.0))),
            }
        }

        fn decode(
            &self,
            (): &(),
            _sampling: FrameRate,
            on_frame: &mut dyn FnMut(DecodedFrame) -> ControlFlow<()>,
            cancellation: &Cancellation,
        ) -> Result<(), FrameDecoderError> {
            for (index, &(millis, content)) in self.frames.iter().enumerate() {
                if !self.ignores_cancellation && cancellation.is_cancelled() {
                    return Err(FrameDecoderError::Cancelled);
                }
                let frame = Frame::new(1, 1, vec![content; 3]).unwrap();
                self.decoded.set(self.decoded.get() + 1);
                let flow = on_frame(DecodedFrame::new(Timestamp::from_millis(millis), frame));
                if let Some((after, request)) = &self.cancel_after
                    && *after == index
                {
                    request.cancel();
                }
                if flow.is_break() {
                    return Ok(());
                }
            }
            match &self.decode_error {
                Some(error) => Err(error.clone()),
                None => Ok(()),
            }
        }
    }

    /// A fake estimator that reads what it finds from the frame's pixel.
    #[derive(Default)]
    struct FakeEstimator {
        calls: usize,
    }

    impl PoseEstimator for FakeEstimator {
        fn estimate(&mut self, frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
            self.calls += 1;
            match frame.pixel(0, 0).map(|pixel| pixel[0]) {
                Some(DANCER) => Ok(vec![pose_at(0.2, 0.2), pose_at(0.8, 0.9)]),
                Some(BROKEN) => Err(PoseEstimatorError::Failed("out of memory".into())),
                _ => Ok(Vec::new()),
            }
        }
    }

    struct Run {
        result: Result<Cast, ExtractionError>,
        progress: Vec<ExtractionProgress>,
        estimations: usize,
    }

    fn run_with(decoder: &FakeDecoder, cancellation: &Cancellation) -> Run {
        let mut estimator = FakeEstimator::default();
        let mut progress = Vec::new();
        let result = ChoreographyExtractor::new(decoder, &mut estimator, threshold()).extract(
            &(),
            &mut |report| progress.push(report),
            cancellation,
        );
        Run {
            result,
            progress,
            estimations: estimator.calls,
        }
    }

    fn run(decoder: &FakeDecoder) -> Run {
        run_with(decoder, &Cancellation::new())
    }

    #[test]
    fn extracts_the_reference_dancer_from_every_frame() {
        let decoder = FakeDecoder::new(
            1000,
            &[(0, DANCER), (100, NOBODY), (200, DANCER), (300, DANCER)],
        );
        let run = run(&decoder);
        let cast = run.result.unwrap();
        let choreography = cast.choreography();
        assert_eq!(
            choreography.samples(),
            &[
                PoseSample::found(Timestamp::from_millis(0), pose_at(0.8, 0.9)),
                PoseSample::gap(Timestamp::from_millis(100)),
                PoseSample::found(Timestamp::from_millis(200), pose_at(0.8, 0.9)),
                PoseSample::found(Timestamp::from_millis(300), pose_at(0.8, 0.9)),
            ]
        );
        assert_eq!(choreography.video().duration(), Duration::from_secs(1));
        assert_eq!(run.estimations, 4);
    }

    /// A fake appearance sampler: the first `shot_length` frames it sees are one shot, the
    /// rest another; each person's clothes are told by where they stand.
    struct FakeAppearance {
        shot_length: usize,
        seen: Cell<usize>,
    }

    impl AppearanceSampler for FakeAppearance {
        fn frame_histogram(&self, _frame: &Frame) -> Option<FrameHistogram> {
            let index = self.seen.get();
            self.seen.set(index + 1);
            let mut counts = [0; FrameHistogram::BINS];
            counts[usize::from(index >= self.shot_length)] = 1;
            FrameHistogram::from_counts(&counts).ok()
        }

        fn clothing_sample(
            &self,
            _frame: &Frame,
            pose: &Pose,
            threshold: Confidence,
        ) -> Option<ClothingSample> {
            let x = pose.reliable_position(body::Landmark::Nose, threshold)?.x();
            let colour = ClothingColour::new(x.min(1.0), 0.0, 0.0).ok();
            ClothingSample::new(colour, colour)
        }
    }

    #[test]
    fn splits_tracks_at_a_camera_cut_and_re_links_them_by_their_clothes() {
        let decoder = FakeDecoder::dancing(60);
        let appearance = FakeAppearance {
            shot_length: 30,
            seen: Cell::new(0),
        };
        let mut estimator = FakeEstimator::default();
        let cast = ChoreographyExtractor::new(&decoder, &mut estimator, threshold())
            .with_appearance(&appearance)
            .extract(&(), &mut |_| {}, &Cancellation::new())
            .unwrap();
        assert_eq!(appearance.seen.get(), 60, "one histogram per frame");
        assert_eq!(
            cast.camera_cuts().timestamps(),
            &[Timestamp::from_millis(3000)]
        );
        assert_eq!(cast.candidates().len(), 2);
        assert_eq!(cast.joins().len(), 2, "each person joined across the cut");
        for join in cast.joins() {
            assert!(join.is_automatic());
            assert_eq!(join.parts().len(), 2);
        }
        assert_eq!(cast.choreography().pose_count(), 60);
        assert_eq!(cast.clothing_signatures().len(), 4);
    }

    #[test]
    fn finds_no_camera_cut_and_no_clothes_without_an_appearance_sampler() {
        let cast = run(&FakeDecoder::dancing(60)).result.unwrap();
        assert!(cast.camera_cuts().is_empty());
        assert_eq!(cast.clothing_signatures(), &[]);
        assert_eq!(cast.joins(), &[]);
        assert_eq!(cast.candidates().len(), 2);
    }

    #[test]
    fn reports_progress_after_each_frame() {
        let run = run(&FakeDecoder::dancing(4));
        let reached: Vec<_> = run.progress.iter().map(|p| p.reached()).collect();
        assert_eq!(
            reached,
            [0, 100, 200, 300].map(Timestamp::from_millis).to_vec()
        );
        assert!(
            run.progress
                .iter()
                .all(|p| p.duration() == Duration::from_millis(400))
        );
        assert_eq!(run.progress[2].fraction(), 0.5);
    }

    #[test]
    fn samples_at_ten_frames_per_second_by_default() {
        let mut estimator = FakeEstimator::default();
        let decoder = FakeDecoder::dancing(1);
        let extractor = ChoreographyExtractor::new(&decoder, &mut estimator, threshold());
        assert_eq!(extractor.sampling_rate(), rate(DEFAULT_SAMPLING_FPS));
        assert_eq!(rate(DEFAULT_SAMPLING_FPS), rate(10.0));
    }

    #[test]
    fn uses_and_records_the_configured_sampling_rate() {
        let mut estimator = FakeEstimator::default();
        let decoder = FakeDecoder::dancing(3);
        let mut extractor = ChoreographyExtractor::new(&decoder, &mut estimator, threshold())
            .with_sampling_rate(rate(5.0));
        assert_eq!(extractor.sampling_rate(), rate(5.0));
        let cast = extractor
            .extract(&(), &mut |_| {}, &Cancellation::new())
            .unwrap();
        assert_eq!(cast.sampling_rate(), rate(5.0));
        assert_eq!(cast.choreography().sampling_rate(), rate(5.0));
    }

    #[test]
    fn fails_on_a_zero_length_video_without_decoding() {
        let decoder = FakeDecoder::new(0, &[(0, DANCER)]);
        let run = run(&decoder);
        assert_eq!(run.result, Err(ExtractionError::EmptyVideo));
        assert_eq!(decoder.decoded.get(), 0);
    }

    #[test]
    fn fails_on_a_video_that_yields_no_frames() {
        let run = run(&FakeDecoder::new(1000, &[]));
        assert_eq!(run.result, Err(ExtractionError::EmptyVideo));
        assert_eq!(run.progress, Vec::new());
    }

    #[test]
    fn fails_when_nobody_is_found_anywhere() {
        let run = run(&FakeDecoder::new(
            300,
            &[(0, NOBODY), (100, NOBODY), (200, NOBODY)],
        ));
        assert_eq!(run.result, Err(ExtractionError::NoDancerFound));
        assert_eq!(run.estimations, 3);
    }

    #[test]
    fn fails_when_only_unreliable_people_are_found() {
        /// Finds only a person too faint to be the reference dancer.
        struct FaintEstimator;
        impl PoseEstimator for FaintEstimator {
            fn estimate(&mut self, _frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
                Ok(vec![crate::test_support::pose_with_confidence(
                    0.5, 0.9, 0.1,
                )])
            }
        }
        let decoder = FakeDecoder::dancing(3);
        let result = ChoreographyExtractor::new(&decoder, &mut FaintEstimator, threshold())
            .extract(&(), &mut |_| {}, &Cancellation::new());
        assert_eq!(result, Err(ExtractionError::NoDancerFound));
    }

    #[test]
    fn stops_decoding_when_the_estimator_fails_mid_way() {
        let decoder = FakeDecoder::new(
            1000,
            &[
                (0, DANCER),
                (100, DANCER),
                (200, BROKEN),
                (300, DANCER),
                (400, DANCER),
            ],
        );
        let run = run(&decoder);
        assert_eq!(
            run.result,
            Err(ExtractionError::Estimator(PoseEstimatorError::Failed(
                "out of memory".into()
            )))
        );
        assert_eq!(
            decoder.decoded.get(),
            3,
            "decoding should stop at the failure"
        );
        assert_eq!(run.progress.len(), 2);
    }

    #[test]
    fn fails_when_the_video_cannot_be_probed() {
        let mut decoder = FakeDecoder::dancing(3);
        decoder.probe_error = Some(FrameDecoderError::Unreadable("moov atom not found".into()));
        let run = run(&decoder);
        assert_eq!(
            run.result,
            Err(ExtractionError::Decoder(FrameDecoderError::Unreadable(
                "moov atom not found".into()
            )))
        );
        assert_eq!(decoder.decoded.get(), 0);
    }

    #[test]
    fn fails_when_decoding_fails_after_some_frames() {
        let mut decoder = FakeDecoder::dancing(3);
        decoder.decode_error = Some(FrameDecoderError::Failed("broken pipe".into()));
        let run = run(&decoder);
        assert_eq!(
            run.result,
            Err(ExtractionError::Decoder(FrameDecoderError::Failed(
                "broken pipe".into()
            )))
        );
    }

    #[test]
    fn fails_when_the_decoding_tool_is_missing() {
        let mut decoder = FakeDecoder::dancing(3);
        decoder.probe_error = Some(FrameDecoderError::ToolMissing);
        assert_eq!(
            run(&decoder).result,
            Err(ExtractionError::Decoder(FrameDecoderError::ToolMissing))
        );
    }

    #[test]
    fn does_not_start_when_already_cancelled() {
        let decoder = FakeDecoder::dancing(5);
        let cancellation = Cancellation::new();
        cancellation.cancel();
        let run = run_with(&decoder, &cancellation);
        assert_eq!(run.result, Err(ExtractionError::Cancelled));
        assert_eq!(decoder.decoded.get(), 0);
        assert_eq!(run.estimations, 0);
    }

    #[test]
    fn stops_when_the_decoder_notices_a_cancellation_mid_way() {
        let cancellation = Cancellation::new();
        let mut decoder = FakeDecoder::dancing(10);
        decoder.cancel_after = Some((2, cancellation.clone()));
        let run = run_with(&decoder, &cancellation);
        assert_eq!(run.result, Err(ExtractionError::Cancelled));
        assert_eq!(decoder.decoded.get(), 3);
        assert_eq!(run.estimations, 3);
    }

    #[test]
    fn stops_estimating_and_decoding_when_cancelled_mid_way() {
        let cancellation = Cancellation::new();
        let mut decoder = FakeDecoder::dancing(10);
        decoder.cancel_after = Some((2, cancellation.clone()));
        decoder.ignores_cancellation = true;
        let run = run_with(&decoder, &cancellation);
        assert_eq!(run.result, Err(ExtractionError::Cancelled));
        assert_eq!(
            run.estimations, 3,
            "no frame is estimated after the cancellation"
        );
        assert_eq!(decoder.decoded.get(), 4, "decoding stops at the next frame");
    }

    #[test]
    fn reports_cancellation_seen_by_the_decoder() {
        let mut decoder = FakeDecoder::dancing(3);
        decoder.decode_error = Some(FrameDecoderError::Cancelled);
        assert_eq!(run(&decoder).result, Err(ExtractionError::Cancelled));
    }

    #[test]
    fn rejects_frames_out_of_order() {
        let decoder = FakeDecoder::new(1000, &[(0, DANCER), (200, DANCER), (100, DANCER)]);
        let run = run(&decoder);
        assert!(matches!(
            run.result,
            Err(ExtractionError::InconsistentFrames(
                ChoreographyError::NotIncreasing { .. }
            ))
        ));
        assert_eq!(decoder.decoded.get(), 3);
    }

    #[test]
    fn rejects_frames_beyond_the_end_of_the_video() {
        let decoder = FakeDecoder::new(150, &[(0, DANCER), (100, DANCER), (200, DANCER)]);
        assert!(matches!(
            run(&decoder).result,
            Err(ExtractionError::InconsistentFrames(
                ChoreographyError::BeyondVideo { .. }
            ))
        ));
    }

    #[test]
    fn extracts_a_single_frame_video() {
        let cast = run(&FakeDecoder::new(40, &[(0, DANCER)])).result.unwrap();
        assert_eq!(cast.choreography().pose_count(), 1);
    }

    #[test]
    fn computes_the_progress_fraction() {
        let progress = ExtractionProgress::new(Timestamp::from_millis(250), Duration::from_secs(1));
        assert_eq!(progress.fraction(), 0.25);
        assert_eq!(
            ExtractionProgress::new(Timestamp::ZERO, Duration::from_secs(1)).fraction(),
            0.0
        );
        assert_eq!(
            ExtractionProgress::new(Timestamp::from_millis(1000), Duration::from_secs(1))
                .fraction(),
            1.0
        );
    }

    #[test]
    fn caps_the_progress_fraction_and_handles_a_zero_length_video() {
        assert_eq!(
            ExtractionProgress::new(Timestamp::from_millis(2000), Duration::from_secs(1))
                .fraction(),
            1.0
        );
        assert_eq!(
            ExtractionProgress::new(Timestamp::ZERO, Duration::ZERO).fraction(),
            1.0
        );
    }

    #[test]
    fn treats_a_decoder_cancellation_as_a_cancellation() {
        assert_eq!(
            ExtractionError::from(FrameDecoderError::Cancelled),
            ExtractionError::Cancelled
        );
        assert_eq!(
            ExtractionError::from(FrameDecoderError::ToolMissing),
            ExtractionError::Decoder(FrameDecoderError::ToolMissing)
        );
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            ExtractionError::EmptyVideo.to_string(),
            "the video has no frames"
        );
        assert_eq!(
            ExtractionError::NoDancerFound.to_string(),
            "nobody was found dancing in the video"
        );
        assert_eq!(
            ExtractionError::Decoder(FrameDecoderError::ToolMissing).to_string(),
            "the video decoding tool is not installed"
        );
        assert_eq!(
            ExtractionError::Estimator(PoseEstimatorError::Failed("boom".into())).to_string(),
            "pose estimation failed: boom"
        );
        assert_eq!(
            ExtractionError::InconsistentFrames(ChoreographyError::NoPose).to_string(),
            "the video decoder returned inconsistent frames: a choreography needs at least one pose"
        );
        assert_eq!(
            ExtractionError::Cancelled.to_string(),
            "processing the video was cancelled"
        );
    }

    #[test]
    fn exposes_the_underlying_failure_as_its_source() {
        use std::error::Error;
        assert!(
            ExtractionError::Decoder(FrameDecoderError::ToolMissing)
                .source()
                .is_some()
        );
        assert!(
            ExtractionError::Estimator(PoseEstimatorError::Failed("x".into()))
                .source()
                .is_some()
        );
        assert!(
            ExtractionError::InconsistentFrames(ChoreographyError::NoPose)
                .source()
                .is_some()
        );
        assert!(
            ExtractionError::InvalidCast(CastError::NoCandidate)
                .source()
                .is_some()
        );
        assert!(ExtractionError::EmptyVideo.source().is_none());
        assert!(ExtractionError::NoDancerFound.source().is_none());
        assert!(ExtractionError::Cancelled.source().is_none());
    }

    #[test]
    fn explains_an_invalid_cast() {
        assert_eq!(
            ExtractionError::InvalidCast(CastError::NoCandidate).to_string(),
            "the people found make no valid cast: nobody could be the reference dancer"
        );
    }

    /// Finds a large poster on the left and a smaller dancer swinging their arms on the right.
    #[derive(Default)]
    struct PosterAndDancer {
        calls: u32,
    }

    impl PoseEstimator for PosterAndDancer {
        fn estimate(&mut self, _frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
            self.calls += 1;
            let dancer = pose_at(1.2, 0.6);
            let dancer = Pose::from_fn(|landmark| {
                let keypoint = dancer.keypoint(landmark);
                if self.calls.is_multiple_of(2)
                    && matches!(
                        landmark,
                        body::Landmark::LeftWrist | body::Landmark::RightWrist
                    )
                {
                    body::Keypoint::from_raw(keypoint.position().x(), 0.03, 0.9).unwrap()
                } else {
                    keypoint
                }
            });
            Ok(vec![pose_at(0.3, 0.9), dancer])
        }
    }

    #[test]
    fn tracks_everyone_and_proposes_the_dancer_over_a_poster() {
        let decoder = FakeDecoder::dancing(40);
        let cast =
            ChoreographyExtractor::new(&decoder, &mut PosterAndDancer::default(), threshold())
                .extract(&(), &mut |_| {}, &Cancellation::new())
                .unwrap();
        assert_eq!(cast.timeline().len(), 40);
        let ids: Vec<TrackId> = cast
            .candidates()
            .iter()
            .map(crate::PersonTrack::id)
            .collect();
        assert_eq!(ids, [TrackId::new(1), TrackId::new(0)]);
        assert_eq!(cast.proposed().id(), TrackId::new(1));
        assert_eq!(cast.reference_dancer(), TrackId::new(1));
        assert!(
            cast.candidates()
                .iter()
                .all(|track| track.pose_count() == 40)
        );

        // Choosing the poster needs no new extraction.
        let mut cast = cast;
        cast.choose_reference_dancer(TrackId::new(0)).unwrap();
        assert_eq!(
            cast.choreography().samples()[0].pose(),
            Some(&pose_at(0.3, 0.9))
        );
    }

    /// Finds a single dancer, twice in every fifth frame (once with fewer keypoints), and
    /// nobody from 2 s to 4.5 s, longer than the track memory.
    #[derive(Default)]
    struct SoloWithGlitches {
        calls: u32,
    }

    impl PoseEstimator for SoloWithGlitches {
        fn estimate(&mut self, _frame: &Frame) -> Result<Vec<Pose>, PoseEstimatorError> {
            let index = self.calls;
            self.calls += 1;
            let dancer = pose_at(0.8, 0.9);
            if (20..45).contains(&index) {
                return Ok(Vec::new());
            }
            if index.is_multiple_of(5) {
                let ghost = Pose::from_fn(|landmark| {
                    let keypoint = pose_at(0.805, 0.9).keypoint(landmark);
                    let confidence = if landmark.index() < 11 { 0.9 } else { 0.0 };
                    body::Keypoint::from_raw(
                        keypoint.position().x(),
                        keypoint.position().y(),
                        confidence,
                    )
                    .unwrap()
                });
                return Ok(vec![ghost, dancer]);
            }
            Ok(vec![dancer])
        }
    }

    #[test]
    fn offers_a_dancer_found_twice_and_lost_for_a_while_as_one_candidate() {
        let decoder = FakeDecoder::dancing(80);
        let cast =
            ChoreographyExtractor::new(&decoder, &mut SoloWithGlitches::default(), threshold())
                .extract(&(), &mut |_| {}, &Cancellation::new())
                .unwrap();
        assert_eq!(cast.candidates().len(), 1, "{:?}", cast.candidates());
        let choreography = cast.choreography();
        assert_eq!(choreography.pose_count(), 55);
        assert_eq!(
            choreography.samples()[0].pose(),
            Some(&pose_at(0.8, 0.9)),
            "the full pose of the dancer, not the duplicate"
        );
        assert!(choreography.samples()[60].pose().is_some());
    }
}
