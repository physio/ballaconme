//! The frame decoder port: turning a local copy of a reference video into frames.

use core::fmt;
use core::ops::ControlFlow;
use core::time::Duration;

use body::Frame;

use crate::{Cancellation, FrameRate, Timestamp};

/// What a frame decoder knows about a video before decoding it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoInfo {
    duration: Duration,
    native_frame_rate: FrameRate,
}

impl VideoInfo {
    /// Describes a video of the given length and native frame rate. A zero length is allowed:
    /// such a video simply has no frames.
    #[must_use]
    pub const fn new(duration: Duration, native_frame_rate: FrameRate) -> Self {
        Self {
            duration,
            native_frame_rate,
        }
    }

    /// The length of the video.
    #[must_use]
    pub const fn duration(self) -> Duration {
        self.duration
    }

    /// The frame rate the video was encoded with.
    #[must_use]
    pub const fn native_frame_rate(self) -> FrameRate {
        self.native_frame_rate
    }

    /// Whether `timestamp` lies within the video, from its start to its end included.
    #[must_use]
    pub fn contains(self, timestamp: Timestamp) -> bool {
        timestamp.offset() <= self.duration
    }
}

/// A frame of a reference video, with its position on the video timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    timestamp: Timestamp,
    frame: Frame,
}

impl DecodedFrame {
    /// Pairs a frame with its position on the video timeline.
    #[must_use]
    pub const fn new(timestamp: Timestamp, frame: Frame) -> Self {
        Self { timestamp, frame }
    }

    /// Where the frame sits on the video timeline.
    #[must_use]
    pub const fn timestamp(&self) -> Timestamp {
        self.timestamp
    }

    /// The image.
    #[must_use]
    pub const fn frame(&self) -> &Frame {
        &self.frame
    }

    /// Splits the pair, to reuse the frame's buffer.
    #[must_use]
    pub fn into_parts(self) -> (Timestamp, Frame) {
        (self.timestamp, self.frame)
    }
}

/// Why a frame decoder could not read or decode a video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameDecoderError {
    /// The program the decoder relies on is not installed.
    ToolMissing,
    /// The file is not a readable video: corrupted, truncated, or without a video stream.
    /// Holds the decoder's explanation.
    Unreadable(String),
    /// Decoding was cancelled.
    Cancelled,
    /// Any other failure. Holds the decoder's explanation.
    Failed(String),
}

impl fmt::Display for FrameDecoderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ToolMissing => write!(f, "the video decoding tool is not installed"),
            Self::Unreadable(detail) => write!(f, "the video cannot be read: {detail}"),
            Self::Cancelled => write!(f, "decoding was cancelled"),
            Self::Failed(detail) => write!(f, "decoding the video failed: {detail}"),
        }
    }
}

impl std::error::Error for FrameDecoderError {}

/// Port: reads a local copy of a reference video and streams its frames.
///
/// Frames are streamed one at a time rather than collected, because a whole video does not
/// fit in memory.
pub trait FrameDecoder {
    /// How the decoder is told which video to read, for example a file path.
    type Video: ?Sized;

    /// Reads the length and the native frame rate of `video` without decoding it.
    ///
    /// # Errors
    ///
    /// Returns a [`FrameDecoderError`] when the video cannot be read.
    fn probe(&self, video: &Self::Video) -> Result<VideoInfo, FrameDecoderError>;

    /// Decodes `video` at the `sampling` frame rate and hands each frame to `on_frame`, in
    /// strictly increasing timestamp order, every timestamp within the video's duration.
    ///
    /// Decoding stops early, without an error, when `on_frame` returns
    /// [`ControlFlow::Break`]. It stops as soon as possible once `cancellation` is cancelled.
    /// A video without frames calls `on_frame` zero times and succeeds.
    ///
    /// # Errors
    ///
    /// Returns a [`FrameDecoderError`] when the video cannot be decoded, including
    /// [`FrameDecoderError::Cancelled`] when decoding was cancelled.
    fn decode(
        &self,
        video: &Self::Video,
        sampling: FrameRate,
        on_frame: &mut dyn FnMut(DecodedFrame) -> ControlFlow<()>,
        cancellation: &Cancellation,
    ) -> Result<(), FrameDecoderError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(frames_per_second: f64) -> FrameRate {
        FrameRate::new(frames_per_second).unwrap()
    }

    fn pixel_frame(value: u8) -> Frame {
        Frame::new(1, 1, vec![value; 3]).unwrap()
    }

    /// A fake decoder whose "video" is a number of seconds of one-pixel frames at 10 fps.
    struct FakeDecoder;

    impl FrameDecoder for FakeDecoder {
        type Video = u64;

        fn probe(&self, seconds: &u64) -> Result<VideoInfo, FrameDecoderError> {
            Ok(VideoInfo::new(Duration::from_secs(*seconds), rate(10.0)))
        }

        fn decode(
            &self,
            seconds: &u64,
            sampling: FrameRate,
            on_frame: &mut dyn FnMut(DecodedFrame) -> ControlFlow<()>,
            cancellation: &Cancellation,
        ) -> Result<(), FrameDecoderError> {
            let info = self.probe(seconds)?;
            for index in 0.. {
                let timestamp = sampling.timestamp_of(index);
                if !info.contains(timestamp) || timestamp.offset() == info.duration() {
                    return Ok(());
                }
                if cancellation.is_cancelled() {
                    return Err(FrameDecoderError::Cancelled);
                }
                if on_frame(DecodedFrame::new(timestamp, pixel_frame(0))).is_break() {
                    return Ok(());
                }
            }
            Ok(())
        }
    }

    fn timestamps(
        decoder: &dyn FrameDecoder<Video = u64>,
        seconds: u64,
        stop_after: usize,
        cancellation: &Cancellation,
    ) -> (Vec<Timestamp>, Result<(), FrameDecoderError>) {
        let mut seen = Vec::new();
        let result = decoder.decode(
            &seconds,
            rate(2.0),
            &mut |decoded| {
                seen.push(decoded.timestamp());
                if seen.len() == stop_after {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
            cancellation,
        );
        (seen, result)
    }

    #[test]
    fn describes_a_video() {
        let info = VideoInfo::new(Duration::from_secs(90), rate(25.0));
        assert_eq!(info.duration(), Duration::from_secs(90));
        assert_eq!(info.native_frame_rate(), rate(25.0));
    }

    #[test]
    fn contains_timestamps_from_start_to_end_included() {
        let info = VideoInfo::new(Duration::from_secs(2), rate(25.0));
        assert!(info.contains(Timestamp::ZERO));
        assert!(info.contains(Timestamp::from_millis(2000)));
        assert!(!info.contains(Timestamp::from_millis(2001)));
    }

    #[test]
    fn a_zero_length_video_contains_only_its_start() {
        let info = VideoInfo::new(Duration::ZERO, rate(25.0));
        assert!(info.contains(Timestamp::ZERO));
        assert!(!info.contains(Timestamp::from_millis(1)));
    }

    #[test]
    fn pairs_a_frame_with_its_timestamp() {
        let decoded = DecodedFrame::new(Timestamp::from_millis(40), pixel_frame(7));
        assert_eq!(decoded.timestamp(), Timestamp::from_millis(40));
        assert_eq!(decoded.frame().pixel(0, 0), Some([7, 7, 7]));
        let (timestamp, frame) = decoded.into_parts();
        assert_eq!(timestamp, Timestamp::from_millis(40));
        assert_eq!(frame.into_pixels(), vec![7, 7, 7]);
    }

    #[test]
    fn streams_frames_in_timestamp_order() {
        let (seen, result) = timestamps(&FakeDecoder, 2, usize::MAX, &Cancellation::new());
        assert_eq!(result, Ok(()));
        assert_eq!(
            seen,
            [0, 500, 1000, 1500].map(Timestamp::from_millis).to_vec()
        );
    }

    #[test]
    fn streams_nothing_from_an_empty_video() {
        let (seen, result) = timestamps(&FakeDecoder, 0, usize::MAX, &Cancellation::new());
        assert_eq!(result, Ok(()));
        assert_eq!(seen, Vec::<Timestamp>::new());
    }

    #[test]
    fn stops_without_an_error_when_the_consumer_breaks() {
        let (seen, result) = timestamps(&FakeDecoder, 60, 3, &Cancellation::new());
        assert_eq!(result, Ok(()));
        assert_eq!(seen.len(), 3);
    }

    #[test]
    fn reports_cancellation_as_an_error() {
        let cancellation = Cancellation::new();
        cancellation.cancel();
        let (seen, result) = timestamps(&FakeDecoder, 60, usize::MAX, &cancellation);
        assert_eq!(result, Err(FrameDecoderError::Cancelled));
        assert_eq!(seen, Vec::<Timestamp>::new());
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            FrameDecoderError::ToolMissing.to_string(),
            "the video decoding tool is not installed"
        );
        assert_eq!(
            FrameDecoderError::Unreadable("moov atom not found".into()).to_string(),
            "the video cannot be read: moov atom not found"
        );
        assert_eq!(
            FrameDecoderError::Cancelled.to_string(),
            "decoding was cancelled"
        );
        assert_eq!(
            FrameDecoderError::Failed("broken pipe".into()).to_string(),
            "decoding the video failed: broken pipe"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &FrameDecoderError::Cancelled;
        assert!(error.source().is_none());
    }
}
