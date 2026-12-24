//! Reading the headers of a JPEG image, without decoding its picture data: what the small
//! pictures the app shows (video thumbnails and candidate snapshots) are checked with.

/// Whether `jpeg` ends with the marker that ends a JPEG image.
pub(crate) fn is_complete(jpeg: &[u8]) -> bool {
    jpeg.ends_with(&[0xFF, END_OF_IMAGE])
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
pub(crate) fn size(jpeg: &[u8]) -> Option<(u16, u16)> {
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
    fn reads_the_size_a_jpeg_gives_in_its_frame_header() {
        assert_eq!(size(&jpeg_of(180, 240)), Some((180, 240)));
        assert!(is_complete(&jpeg_of(180, 240)));
    }

    #[test]
    fn reads_no_size_from_bytes_that_do_not_start_like_a_jpeg() {
        assert_eq!(size(&[]), None);
        assert_eq!(size(b"\x89PNG"), None);
        assert_eq!(size(&[0xFF, 0xD8]), None);
    }

    #[test]
    fn tells_a_cut_jpeg_from_a_complete_one() {
        let mut cut = jpeg_of(180, 240);
        cut.pop();
        assert!(!is_complete(&cut));
        assert!(!is_complete(&[]));
    }
}
