//! Reassembling the frames ffmpeg writes to a pipe in the binary PPM format.
//!
//! Each frame is a short text header, `P6 <width> <height> 255` with single whitespace
//! separators, followed by the RGB pixels row by row from the top-left corner: exactly the
//! layout of [`Frame`]. The header makes the stream self-describing, so frames keep their
//! true size even when ffmpeg rotates a video shot in portrait.

use std::fmt;
use std::ops::ControlFlow;

use body::Frame;

/// The longest header accepted. ffmpeg writes about 15 bytes.
const MAX_HEADER_LEN: usize = 64;

/// The largest width or height accepted, far beyond any reference video. It keeps a damaged
/// header from asking for gigabytes of memory.
const MAX_SIDE: u32 = 16_384;

/// The only maximum colour value accepted: one byte per channel.
const MAX_VALUE: &str = "255";

/// Reassembles PPM frames from a byte stream, whatever the chunks it arrives in.
#[derive(Debug, Default)]
pub(crate) struct PpmStream {
    state: State,
}

#[derive(Debug)]
enum State {
    /// Receiving the header of the next frame.
    Header(Vec<u8>),
    /// Receiving the pixels of a frame of the given size.
    Pixels {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
        expected: usize,
    },
}

impl Default for State {
    fn default() -> Self {
        Self::Header(Vec::new())
    }
}

/// Why a stream is not a valid sequence of PPM frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PpmError {
    /// A header is not a binary PPM header with one byte per channel. Holds the reason.
    InvalidHeader(String),
    /// The stream ended in the middle of a frame.
    Truncated,
}

impl fmt::Display for PpmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidHeader(reason) => write!(f, "invalid frame header: {reason}"),
            Self::Truncated => write!(f, "the stream ended in the middle of a frame"),
        }
    }
}

impl PpmStream {
    /// Takes the next chunk of the stream, and passes each frame it completes to `on_frame`.
    ///
    /// Returns [`ControlFlow::Break`] as soon as `on_frame` does, ignoring the rest of the
    /// chunk.
    ///
    /// # Errors
    ///
    /// Returns [`PpmError::InvalidHeader`] when a header is malformed. The stream is then
    /// unusable.
    pub(crate) fn push(
        &mut self,
        mut chunk: &[u8],
        on_frame: &mut dyn FnMut(Frame) -> ControlFlow<()>,
    ) -> Result<ControlFlow<()>, PpmError> {
        while !chunk.is_empty() {
            match &mut self.state {
                State::Header(header) => {
                    let (byte, rest) = (chunk[0], &chunk[1..]);
                    chunk = rest;
                    header.push(byte);
                    if let Some((width, height)) = parse_header(header)? {
                        let expected = frame_len(width, height);
                        self.state = State::Pixels {
                            width,
                            height,
                            pixels: Vec::with_capacity(expected),
                            expected,
                        };
                    }
                }
                State::Pixels {
                    width,
                    height,
                    pixels,
                    expected,
                } => {
                    let take = (*expected - pixels.len()).min(chunk.len());
                    pixels.extend_from_slice(&chunk[..take]);
                    chunk = &chunk[take..];
                    if pixels.len() == *expected {
                        let (width, height) = (*width, *height);
                        let pixels = std::mem::take(pixels);
                        self.state = State::default();
                        let frame = Frame::new(width, height, pixels)
                            .map_err(|error| PpmError::InvalidHeader(error.to_string()))?;
                        if on_frame(frame).is_break() {
                            return Ok(ControlFlow::Break(()));
                        }
                    }
                }
            }
        }
        Ok(ControlFlow::Continue(()))
    }

    /// Ends the stream.
    ///
    /// # Errors
    ///
    /// Returns [`PpmError::Truncated`] when the stream stopped in the middle of a frame,
    /// header included.
    pub(crate) fn finish(self) -> Result<(), PpmError> {
        match self.state {
            State::Header(header) if header.iter().all(u8::is_ascii_whitespace) => Ok(()),
            State::Header(_) | State::Pixels { .. } => Err(PpmError::Truncated),
        }
    }
}

/// The number of bytes of RGB pixels of a frame. Cannot overflow: both sides are at most
/// [`MAX_SIDE`].
fn frame_len(width: u32, height: u32) -> usize {
    let pixels = u64::from(width) * u64::from(height) * 3;
    usize::try_from(pixels).unwrap_or(usize::MAX)
}

/// Reads the header received so far. Returns the frame size once the header is complete,
/// which is right after the whitespace that ends its fourth field.
fn parse_header(header: &[u8]) -> Result<Option<(u32, u32)>, PpmError> {
    let invalid = |reason: &str| Err(PpmError::InvalidHeader(reason.to_owned()));
    if header.len() > MAX_HEADER_LEN {
        return invalid("too long");
    }
    let Ok(text) = std::str::from_utf8(header) else {
        return invalid("not text");
    };
    let fields: Vec<&str> = text.split_ascii_whitespace().collect();
    if fields
        .first()
        .is_some_and(|magic| magic.len() >= 2 && *magic != "P6")
    {
        return invalid("not a binary PPM image");
    }
    let complete = fields.len() == 4 && header.last().is_some_and(u8::is_ascii_whitespace);
    if !complete {
        return Ok(None);
    }
    let side = |field: &str| {
        field
            .parse::<u32>()
            .ok()
            .filter(|side| (1..=MAX_SIDE).contains(side))
    };
    let (Some(width), Some(height)) = (side(fields[1]), side(fields[2])) else {
        return invalid("the size is not between 1 and 16384 pixels");
    };
    if fields[3] != MAX_VALUE {
        return invalid("the colour depth is not one byte per channel");
    }
    Ok(Some((width, height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PPM frame of `width` × `height` pixels, all of the colour `rgb`.
    fn ppm(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        for _ in 0..width * height {
            bytes.extend_from_slice(&rgb);
        }
        bytes
    }

    /// Feeds `chunks` into a stream and collects the frames, stopping after `stop_after`.
    fn feed(
        chunks: &[&[u8]],
        stop_after: usize,
    ) -> (Vec<Frame>, Result<ControlFlow<()>, PpmError>, PpmStream) {
        let mut stream = PpmStream::default();
        let mut frames = Vec::new();
        let mut last = Ok(ControlFlow::Continue(()));
        for chunk in chunks {
            last = stream.push(chunk, &mut |frame| {
                frames.push(frame);
                if frames.len() == stop_after {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            });
            if !matches!(last, Ok(ControlFlow::Continue(()))) {
                break;
            }
        }
        (frames, last, stream)
    }

    #[test]
    fn reassembles_consecutive_frames_from_one_chunk() {
        let bytes = [ppm(2, 1, [1, 2, 3]), ppm(1, 2, [4, 5, 6])].concat();
        let (frames, result, stream) = feed(&[&bytes], usize::MAX);
        assert_eq!(result, Ok(ControlFlow::Continue(())));
        assert_eq!(stream.finish(), Ok(()));
        assert_eq!(frames.len(), 2);
        assert_eq!((frames[0].width(), frames[0].height()), (2, 1));
        assert_eq!(frames[0].pixel(1, 0), Some([1, 2, 3]));
        assert_eq!((frames[1].width(), frames[1].height()), (1, 2));
        assert_eq!(frames[1].pixel(0, 1), Some([4, 5, 6]));
    }

    #[test]
    fn reassembles_frames_cut_at_every_byte() {
        let bytes = [ppm(3, 2, [7, 8, 9]), ppm(3, 2, [10, 11, 12])].concat();
        let chunks: Vec<&[u8]> = bytes.chunks(1).collect();
        let (frames, result, stream) = feed(&chunks, usize::MAX);
        assert_eq!(result, Ok(ControlFlow::Continue(())));
        assert_eq!(stream.finish(), Ok(()));
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[1].pixel(2, 1), Some([10, 11, 12]));
    }

    #[test]
    fn accepts_any_whitespace_between_header_fields() {
        let mut bytes = b"P6 \r\n2\t1  255\n".to_vec();
        bytes.extend_from_slice(&[1, 2, 3, 4, 5, 6]);
        let (frames, _, stream) = feed(&[&bytes], usize::MAX);
        assert_eq!(stream.finish(), Ok(()));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].pixel(1, 0), Some([4, 5, 6]));
    }

    #[test]
    fn takes_pixel_bytes_that_look_like_whitespace_as_pixels() {
        // The single whitespace after the colour depth ends the header: the next byte, a
        // line feed here, is the first pixel byte.
        let mut bytes = b"P6\n1 1\n255\n".to_vec();
        bytes.extend_from_slice(b"\n \t");
        let (frames, _, stream) = feed(&[&bytes], usize::MAX);
        assert_eq!(stream.finish(), Ok(()));
        assert_eq!(frames[0].pixel(0, 0), Some(*b"\n \t"));
    }

    #[test]
    fn stops_as_soon_as_the_consumer_breaks() {
        let bytes = [ppm(1, 1, [1, 1, 1]), ppm(1, 1, [2, 2, 2])].concat();
        let (frames, result, _) = feed(&[&bytes], 1);
        assert_eq!(result, Ok(ControlFlow::Break(())));
        assert_eq!(frames.len(), 1);
    }

    #[test]
    fn yields_nothing_from_an_empty_stream() {
        let (frames, result, stream) = feed(&[], usize::MAX);
        assert_eq!(result, Ok(ControlFlow::Continue(())));
        assert_eq!(stream.finish(), Ok(()));
        assert_eq!(frames.len(), 0);
    }

    #[test]
    fn reports_a_stream_cut_inside_the_pixels() {
        let bytes = ppm(2, 2, [1, 2, 3]);
        let (frames, _, stream) = feed(&[&bytes[..bytes.len() - 1]], usize::MAX);
        assert_eq!(frames.len(), 0);
        assert_eq!(stream.finish(), Err(PpmError::Truncated));
    }

    #[test]
    fn reports_a_stream_cut_inside_the_header() {
        let (_, _, stream) = feed(&[b"P6\n2 2"], usize::MAX);
        assert_eq!(stream.finish(), Err(PpmError::Truncated));
    }

    #[test]
    fn reports_a_stream_cut_right_after_the_header() {
        let (_, _, stream) = feed(&[b"P6\n2 2\n255\n"], usize::MAX);
        assert_eq!(stream.finish(), Err(PpmError::Truncated));
    }

    #[test]
    fn rejects_another_image_format() {
        for header in [&b"P5\n1 1\n255\n"[..], b"GIF89a", b"\x89PNG"] {
            let (_, result, _) = feed(&[header], usize::MAX);
            assert!(
                matches!(result, Err(PpmError::InvalidHeader(_))),
                "{header:?}: {result:?}"
            );
        }
    }

    #[test]
    fn rejects_a_zero_or_absurd_size() {
        for header in [
            &b"P6\n0 1\n255\n"[..],
            b"P6\n1 0\n255\n",
            b"P6\n16385 1\n255\n",
            b"P6\n-1 1\n255\n",
            b"P6\nx 1\n255\n",
        ] {
            let (_, result, _) = feed(&[header], usize::MAX);
            assert!(
                matches!(result, Err(PpmError::InvalidHeader(_))),
                "{header:?}: {result:?}"
            );
        }
    }

    #[test]
    fn accepts_the_largest_size() {
        let (_, result, stream) = feed(&[b"P6\n16384 16384\n255\n"], usize::MAX);
        assert_eq!(result, Ok(ControlFlow::Continue(())));
        assert_eq!(stream.finish(), Err(PpmError::Truncated));
    }

    #[test]
    fn rejects_a_colour_depth_other_than_one_byte() {
        let (_, result, _) = feed(&[b"P6\n1 1\n65535\n"], usize::MAX);
        assert!(matches!(result, Err(PpmError::InvalidHeader(_))));
    }

    #[test]
    fn rejects_a_header_that_never_ends() {
        let header = [b"P6 ".as_slice(), &[b'1'; 100]].concat();
        let (_, result, _) = feed(&[&header], usize::MAX);
        assert_eq!(result, Err(PpmError::InvalidHeader("too long".into())));
    }

    #[test]
    fn rejects_a_header_that_is_not_text() {
        let (_, result, _) = feed(&[b"P6\n\xff"], usize::MAX);
        assert_eq!(result, Err(PpmError::InvalidHeader("not text".into())));
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            PpmError::InvalidHeader("too long".into()).to_string(),
            "invalid frame header: too long"
        );
        assert_eq!(
            PpmError::Truncated.to_string(),
            "the stream ended in the middle of a frame"
        );
    }
}
