//! The small picture a video site publishes for a reference video.

use core::fmt;

/// Why some bytes are not a valid [`VideoThumbnail`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoThumbnailError {
    /// The picture holds more bytes than [`VideoThumbnail::MAX_BYTES`].
    TooLarge {
        /// How many bytes it holds.
        bytes: usize,
    },
    /// The bytes are not a complete JPEG image, or its size cannot be read.
    NotJpeg,
    /// The picture has no pixels, or a side longer than [`VideoThumbnail::MAX_SIDE`].
    BadSize {
        /// Its width, in pixels.
        width: u16,
        /// Its height, in pixels.
        height: u16,
    },
}

impl fmt::Display for VideoThumbnailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge { bytes } => write!(
                f,
                "the video thumbnail holds {bytes} bytes, more than {}",
                VideoThumbnail::MAX_BYTES
            ),
            Self::NotJpeg => write!(f, "the video thumbnail is not a complete JPEG image"),
            Self::BadSize { width, height } => write!(
                f,
                "the video thumbnail is {width}×{height} pixels, not between 1 and {} a side",
                VideoThumbnail::MAX_SIDE
            ),
        }
    }
}

impl std::error::Error for VideoThumbnailError {}

/// The picture a video site publishes for a reference video, made small: what the teacher
/// recognises the video by in the choreography library. It is never a frame of the video.
///
/// Invariants, established on construction: the bytes are a complete JPEG image (they start
/// with its start marker, end with its end marker, and give its size before its picture data)
/// of at most [`MAX_BYTES`](Self::MAX_BYTES) bytes, between 1 and
/// [`MAX_SIDE`](Self::MAX_SIDE) pixels a side. The picture data itself is not decoded.
#[derive(Clone, PartialEq, Eq)]
pub struct VideoThumbnail {
    jpeg: Vec<u8>,
    width: u16,
    height: u16,
}

impl VideoThumbnail {
    /// The largest thumbnail kept, in bytes: a small JPEG is far below it.
    pub const MAX_BYTES: usize = 64 * 1024;

    /// The longest side of a thumbnail kept, in pixels.
    pub const MAX_SIDE: u16 = 640;

    /// The thumbnail whose JPEG image is `jpeg`.
    ///
    /// # Errors
    ///
    /// Returns [`VideoThumbnailError::TooLarge`] for more than [`MAX_BYTES`](Self::MAX_BYTES)
    /// bytes, [`VideoThumbnailError::NotJpeg`] when the bytes are not a complete JPEG image or
    /// its size cannot be read, and [`VideoThumbnailError::BadSize`] when it has no pixels or a
    /// side longer than [`MAX_SIDE`](Self::MAX_SIDE).
    pub fn from_jpeg(jpeg: Vec<u8>) -> Result<Self, VideoThumbnailError> {
        if jpeg.len() > Self::MAX_BYTES {
            return Err(VideoThumbnailError::TooLarge { bytes: jpeg.len() });
        }
        if !jpeg.ends_with(&[0xFF, END_OF_IMAGE]) {
            return Err(VideoThumbnailError::NotJpeg);
        }
        let (width, height) = jpeg_size(&jpeg).ok_or(VideoThumbnailError::NotJpeg)?;
        let fits = |side: u16| (1..=Self::MAX_SIDE).contains(&side);
        if !fits(width) || !fits(height) {
            return Err(VideoThumbnailError::BadSize { width, height });
        }
        Ok(Self {
            jpeg,
            width,
            height,
        })
    }

    /// The JPEG image.
    #[must_use]
    pub fn as_jpeg(&self) -> &[u8] {
        &self.jpeg
    }

    /// Its width, in pixels.
    #[must_use]
    pub const fn width(&self) -> u16 {
        self.width
    }

    /// Its height, in pixels.
    #[must_use]
    pub const fn height(&self) -> u16 {
        self.height
    }
}

impl fmt::Debug for VideoThumbnail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoThumbnail")
            .field("bytes", &self.jpeg.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

/// The marker that starts a JPEG image.
const START_OF_IMAGE: u8 = 0xD8;
/// The marker that ends a JPEG image.
const END_OF_IMAGE: u8 = 0xD9;
/// The marker that starts the picture data: the size comes before it.
const START_OF_SCAN: u8 = 0xDA;

/// Whether `marker` starts a frame header, which gives the image size: `C0` to `CF`, except
/// `C4` (Huffman tables), `C8` (reserved) and `CC` (arithmetic coding conditioning).
const fn is_frame_header(marker: u8) -> bool {
    matches!(marker, 0xC0..=0xCF) && !matches!(marker, 0xC4 | 0xC8 | 0xCC)
}

/// Whether `marker` stands alone, without a length: `TEM` and the restart markers.
const fn stands_alone(marker: u8) -> bool {
    matches!(marker, 0x01 | 0xD0..=0xD7)
}

/// The width and height a JPEG image gives in its frame header, walking its segments from the
/// start marker; `None` when the bytes do not start like a JPEG image, a segment runs past the
/// end, or the picture data starts first.
fn jpeg_size(jpeg: &[u8]) -> Option<(u16, u16)> {
    let read_u16 = |at: usize| -> Option<u16> {
        Some(u16::from_be_bytes([*jpeg.get(at)?, *jpeg.get(at + 1)?]))
    };
    if jpeg.get(..2)? != [0xFF, START_OF_IMAGE] {
        return None;
    }
    let mut at = 2;
    loop {
        if *jpeg.get(at)? != 0xFF {
            return None;
        }
        // Any number of fill bytes may come before a marker.
        while *jpeg.get(at)? == 0xFF {
            at += 1;
        }
        let marker = *jpeg.get(at)?;
        at += 1;
        if stands_alone(marker) {
            continue;
        }
        if matches!(marker, START_OF_SCAN | END_OF_IMAGE | START_OF_IMAGE) {
            return None;
        }
        let length = usize::from(read_u16(at)?);
        if length < 2 {
            return None;
        }
        if is_frame_header(marker) {
            // Length, sample precision, then height and width.
            let height = read_u16(at + 3)?;
            let width = read_u16(at + 5)?;
            return Some((width, height));
        }
        at += length;
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    /// A JPEG image of `width` × `height` pixels as far as its headers tell: the start marker,
    /// an application segment, a baseline frame header and the end marker, without picture
    /// data. Enough to pass the checks of a video thumbnail.
    pub fn jpeg_of(width: u16, height: u16) -> Vec<u8> {
        let mut jpeg = vec![0xFF, 0xD8];
        jpeg.extend([0xFF, 0xE0, 0x00, 0x06, b'J', b'F', b'I', b'F']);
        jpeg.extend([0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        jpeg.extend(height.to_be_bytes());
        jpeg.extend(width.to_be_bytes());
        jpeg.extend([0x01, 0x01, 0x11, 0x00]);
        jpeg.extend([0xFF, 0xD9]);
        jpeg
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::jpeg_of;
    use super::*;

    #[test]
    fn keeps_a_small_jpeg_and_reads_its_size() {
        let thumbnail = VideoThumbnail::from_jpeg(jpeg_of(320, 180)).unwrap();
        assert_eq!(thumbnail.width(), 320);
        assert_eq!(thumbnail.height(), 180);
        assert_eq!(thumbnail.as_jpeg(), jpeg_of(320, 180));
    }

    #[test]
    fn reads_the_size_of_a_progressive_jpeg_after_other_segments() {
        let mut jpeg = vec![0xFF, 0xD8];
        // A comment, a quantisation table header and a restart marker before the frame.
        jpeg.extend([0xFF, 0xFE, 0x00, 0x04, b'h', b'i']);
        jpeg.extend([0xFF, 0xDB, 0x00, 0x03, 0x00]);
        jpeg.extend([0xFF, 0xD0]);
        jpeg.extend([0xFF, 0xFF, 0xC2, 0x00, 0x0B, 0x08, 0x01, 0x40, 0x00, 0xB4]);
        jpeg.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        let thumbnail = VideoThumbnail::from_jpeg(jpeg).unwrap();
        assert_eq!((thumbnail.width(), thumbnail.height()), (180, 320));
    }

    #[test]
    fn accepts_the_smallest_and_largest_sides() {
        assert!(VideoThumbnail::from_jpeg(jpeg_of(1, 1)).is_ok());
        assert!(VideoThumbnail::from_jpeg(jpeg_of(640, 640)).is_ok());
    }

    #[test]
    fn refuses_a_picture_without_pixels_or_too_large_a_side() {
        for (width, height) in [(0, 180), (320, 0), (641, 360), (360, 641), (1280, 720)] {
            assert_eq!(
                VideoThumbnail::from_jpeg(jpeg_of(width, height)),
                Err(VideoThumbnailError::BadSize { width, height })
            );
        }
    }

    #[test]
    fn refuses_more_bytes_than_the_limit() {
        let mut jpeg = jpeg_of(320, 180);
        let end = jpeg.split_off(jpeg.len() - 2);
        jpeg.resize(VideoThumbnail::MAX_BYTES - 1, 0);
        jpeg.extend(&end);
        assert_eq!(
            VideoThumbnail::from_jpeg(jpeg),
            Err(VideoThumbnailError::TooLarge {
                bytes: VideoThumbnail::MAX_BYTES + 1
            })
        );
    }

    #[test]
    fn accepts_exactly_the_limit() {
        let mut jpeg = jpeg_of(320, 180);
        let end = jpeg.split_off(jpeg.len() - 2);
        jpeg.resize(VideoThumbnail::MAX_BYTES - 2, 0);
        jpeg.extend(&end);
        assert!(VideoThumbnail::from_jpeg(jpeg).is_ok());
    }

    #[test]
    fn refuses_what_is_not_a_complete_jpeg() {
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\xFF\xD9".to_vec();
        let mut truncated = jpeg_of(320, 180);
        truncated.truncate(truncated.len() - 1);
        let mut scan_first = vec![0xFF, 0xD8, 0xFF, 0xDA, 0x00, 0x02];
        scan_first.extend([0xFF, 0xD9]);
        let mut runs_past_the_end = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x40, 0x00];
        runs_past_the_end.extend([0xFF, 0xD9]);
        let mut short_length = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x01];
        short_length.extend([0xFF, 0xD9]);
        let mut garbage_between = vec![0xFF, 0xD8, 0x12, 0x34];
        garbage_between.extend([0xFF, 0xD9]);
        let header_cut = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0xFF, 0xD9];
        for bytes in [
            Vec::new(),
            vec![0xFF, 0xD9],
            vec![0xFF, 0xD8, 0xFF, 0xD9],
            png,
            truncated,
            scan_first,
            runs_past_the_end,
            short_length,
            garbage_between,
            header_cut,
        ] {
            assert_eq!(
                VideoThumbnail::from_jpeg(bytes.clone()),
                Err(VideoThumbnailError::NotJpeg),
                "{bytes:02x?}"
            );
        }
    }

    #[test]
    fn shows_its_size_but_not_its_bytes_when_debugged() {
        let thumbnail = VideoThumbnail::from_jpeg(jpeg_of(320, 180)).unwrap();
        assert_eq!(
            format!("{thumbnail:?}"),
            format!(
                "VideoThumbnail {{ bytes: {}, width: 320, height: 180 }}",
                jpeg_of(320, 180).len()
            )
        );
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            VideoThumbnailError::TooLarge { bytes: 70_000 }.to_string(),
            "the video thumbnail holds 70000 bytes, more than 65536"
        );
        assert_eq!(
            VideoThumbnailError::NotJpeg.to_string(),
            "the video thumbnail is not a complete JPEG image"
        );
        assert_eq!(
            VideoThumbnailError::BadSize {
                width: 1280,
                height: 720
            }
            .to_string(),
            "the video thumbnail is 1280×720 pixels, not between 1 and 640 a side"
        );
    }
}
