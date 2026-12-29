//! The pictures youtube.com publishes for its videos, fetched for the community library's tiles
//! (ADR 0033). A picture is read into memory and checked as a video thumbnail; it is never
//! written to a file, and nothing but the video id is sent.

use core::fmt;
use core::time::Duration;
use std::io::Read as _;

use choreography::{VideoSourceId, VideoThumbnail, VideoThumbnailError};

/// Where youtube.com publishes the pictures of its videos: `<base>/<video id>/mqdefault.jpg`,
/// 320×180 pixels.
pub const YOUTUBE_THUMBNAIL_BASE: &str = "https://i.ytimg.com/vi";

/// Why the published picture of a video could not be had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishedThumbnailError {
    /// The video is not a youtube.com video: no picture is published at a known address.
    NotYoutube,
    /// The site has no picture for the video (`404`, or another refusal). Holds the status.
    Missing(u16),
    /// The site could not be reached in time. Holds the explanation.
    Unreachable(String),
    /// The site sent something that is no video thumbnail: too large, not a JPEG.
    Invalid(VideoThumbnailError),
}

impl fmt::Display for PublishedThumbnailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotYoutube => write!(f, "only youtube.com videos have a published picture"),
            Self::Missing(status) => write!(f, "the video site has no picture: status {status}"),
            Self::Unreachable(detail) => {
                write!(f, "the video site cannot be reached: {detail}")
            }
            Self::Invalid(error) => write!(f, "the published picture is not usable: {error}"),
        }
    }
}

impl std::error::Error for PublishedThumbnailError {}

/// Fetches the picture youtube.com publishes for a video, over HTTPS with the operating
/// system's TLS, into memory: connecting within 3 s, the answer within 5 s, the whole picture
/// within 10 s, and at most [`VideoThumbnail::MAX_BYTES`] read.
#[derive(Debug, Clone)]
pub struct PublishedThumbnails {
    base: String,
    agent: ureq::Agent,
}

impl Default for PublishedThumbnails {
    fn default() -> Self {
        Self::new(YOUTUBE_THUMBNAIL_BASE)
    }
}

impl PublishedThumbnails {
    /// Connecting.
    pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
    /// The answer's headers.
    pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(5);
    /// The whole request.
    pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(10);

    /// The pictures published under `base` (no `/` at its end): [`YOUTUBE_THUMBNAIL_BASE`], or
    /// a local server in tests.
    #[must_use]
    pub fn new(base: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .build(),
            )
            .timeout_connect(Some(Self::CONNECT_TIMEOUT))
            .timeout_recv_response(Some(Self::ANSWER_TIMEOUT))
            .timeout_global(Some(Self::TOTAL_TIMEOUT))
            // A picture is never sent elsewhere than asked.
            .max_redirects(0)
            .build();
        Self {
            base: base.trim_end_matches('/').to_owned(),
            agent: config.into(),
        }
    }

    /// The address of the picture of the youtube.com video `source`, or `None` for another
    /// video. The video id holds letters, digits, `-` and `_` only, so the address is safe.
    #[must_use]
    pub fn address_of(&self, source: &VideoSourceId) -> Option<String> {
        source
            .youtube_video_id()
            .map(|id| format!("{}/{id}/mqdefault.jpg", self.base))
    }

    /// The picture published for `source`, read into memory and checked as a video thumbnail.
    ///
    /// # Errors
    ///
    /// Returns [`PublishedThumbnailError::NotYoutube`] without any network for another video,
    /// `Missing` when the site has none, `Unreachable` for a network failure or a timeout, and
    /// `Invalid` when what came is no video thumbnail (more than
    /// [`VideoThumbnail::MAX_BYTES`] are never read).
    pub fn fetch(&self, source: &VideoSourceId) -> Result<VideoThumbnail, PublishedThumbnailError> {
        let address = self
            .address_of(source)
            .ok_or(PublishedThumbnailError::NotYoutube)?;
        let response = self
            .agent
            .get(&address)
            .call()
            .map_err(|error| match error {
                ureq::Error::StatusCode(status) => PublishedThumbnailError::Missing(status),
                other => PublishedThumbnailError::Unreachable(other.to_string()),
            })?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(PublishedThumbnailError::Missing(status));
        }
        let mut jpeg = Vec::new();
        let limit = u64::try_from(VideoThumbnail::MAX_BYTES).unwrap_or(u64::MAX) + 1;
        response
            .into_body()
            .into_reader()
            .take(limit)
            .read_to_end(&mut jpeg)
            .map_err(|error| PublishedThumbnailError::Unreachable(error.to_string()))?;
        VideoThumbnail::from_jpeg(jpeg).map_err(PublishedThumbnailError::Invalid)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    use super::*;

    fn source(text: &str) -> VideoSourceId {
        VideoSourceId::parse(text).unwrap()
    }

    /// A JPEG of `width`×`height` with `padding` bytes of comment, as small as it can be.
    fn jpeg(width: u16, height: u16, padding: usize) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        if padding > 0 {
            // COM segments of at most 65533 bytes each.
            let mut left = padding;
            while left > 0 {
                let chunk = left.min(65_533);
                let length = u16::try_from(chunk + 2).unwrap();
                bytes.extend_from_slice(&[0xFF, 0xFE]);
                bytes.extend_from_slice(&length.to_be_bytes());
                bytes.extend(std::iter::repeat_n(b'x', chunk));
                left -= chunk;
            }
        }
        bytes.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&[0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01]);
        bytes.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x02, 0x00, 0xFF, 0xD9]);
        bytes
    }

    /// A server on the loopback address that answers one request with `status` and `body`,
    /// and tells the request line it got.
    fn serve_once(status: &'static str, body: Vec<u8>) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/vi", listener.local_addr().unwrap());
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request_line = String::new();
            reader.read_line(&mut request_line).unwrap();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                    break;
                }
            }
            let _ = sender.send(request_line.trim_end().to_owned());
            let mut stream = stream;
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        });
        (address, receiver)
    }

    #[test]
    fn builds_the_published_address_from_the_youtube_video_id() {
        let thumbnails = PublishedThumbnails::default();
        assert_eq!(
            thumbnails.address_of(&source("youtube:cK-nxKOJUY8")),
            Some("https://i.ytimg.com/vi/cK-nxKOJUY8/mqdefault.jpg".to_owned())
        );
        assert_eq!(
            PublishedThumbnails::new("http://127.0.0.1:9/vi/")
                .address_of(&source("youtube:tF8CtVyh--w")),
            Some("http://127.0.0.1:9/vi/tF8CtVyh--w/mqdefault.jpg".to_owned())
        );
    }

    #[test]
    fn fetches_the_published_picture_into_memory() {
        let picture = jpeg(320, 180, 0);
        let (base, requests) = serve_once("200 OK", picture.clone());
        let thumbnail = PublishedThumbnails::new(&base)
            .fetch(&source("youtube:cK-nxKOJUY8"))
            .unwrap();
        assert_eq!(thumbnail.as_jpeg(), picture.as_slice());
        assert_eq!((thumbnail.width(), thumbnail.height()), (320, 180));
        assert_eq!(
            requests.recv().unwrap(),
            "GET /vi/cK-nxKOJUY8/mqdefault.jpg HTTP/1.1"
        );
    }

    #[test]
    fn refuses_another_video_without_any_network() {
        // Port 9 (discard) is never asked: the address is refused before.
        let thumbnails = PublishedThumbnails::new("http://127.0.0.1:9/vi");
        let other = VideoSourceId::from_url(
            &choreography::VideoUrl::parse("https://example.com/dance.mp4").unwrap(),
        );
        assert_eq!(
            thumbnails.fetch(&other),
            Err(PublishedThumbnailError::NotYoutube)
        );
    }

    #[test]
    fn tells_a_picture_the_site_does_not_have() {
        let (base, _requests) = serve_once("404 Not Found", Vec::new());
        assert_eq!(
            PublishedThumbnails::new(&base).fetch(&source("youtube:cK-nxKOJUY8")),
            Err(PublishedThumbnailError::Missing(404))
        );
    }

    #[test]
    fn refuses_what_is_no_jpeg() {
        let (base, _requests) = serve_once("200 OK", b"<html>not a picture</html>".to_vec());
        assert_eq!(
            PublishedThumbnails::new(&base).fetch(&source("youtube:cK-nxKOJUY8")),
            Err(PublishedThumbnailError::Invalid(
                VideoThumbnailError::NotJpeg
            ))
        );
    }

    #[test]
    fn reads_no_more_than_a_video_thumbnail_may_hold() {
        let huge = jpeg(320, 180, VideoThumbnail::MAX_BYTES);
        let (base, _requests) = serve_once("200 OK", huge);
        assert_eq!(
            PublishedThumbnails::new(&base).fetch(&source("youtube:cK-nxKOJUY8")),
            Err(PublishedThumbnailError::Invalid(
                VideoThumbnailError::TooLarge {
                    bytes: VideoThumbnail::MAX_BYTES + 1
                }
            ))
        );
    }

    #[test]
    fn accepts_a_picture_of_exactly_the_largest_size() {
        let base_size = jpeg(320, 180, 0).len();
        // A comment segment adds 4 bytes besides its padding.
        let exact = jpeg(320, 180, VideoThumbnail::MAX_BYTES - base_size - 4);
        assert_eq!(exact.len(), VideoThumbnail::MAX_BYTES);
        let (base, _requests) = serve_once("200 OK", exact);
        assert!(
            PublishedThumbnails::new(&base)
                .fetch(&source("youtube:cK-nxKOJUY8"))
                .is_ok()
        );
    }

    #[test]
    fn tells_a_site_that_cannot_be_reached() {
        // A port nobody listens on: the connection is refused at once.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/vi", listener.local_addr().unwrap());
        drop(listener);
        let fetched = PublishedThumbnails::new(&base).fetch(&source("youtube:cK-nxKOJUY8"));
        assert!(
            matches!(fetched, Err(PublishedThumbnailError::Unreachable(_))),
            "{fetched:?}"
        );
    }

    #[test]
    fn explains_each_failure() {
        assert!(
            PublishedThumbnailError::NotYoutube
                .to_string()
                .contains("youtube.com")
        );
        assert!(
            PublishedThumbnailError::Missing(404)
                .to_string()
                .contains("404")
        );
        assert!(
            PublishedThumbnailError::Unreachable("timeout".into())
                .to_string()
                .contains("timeout")
        );
        assert!(
            PublishedThumbnailError::Invalid(VideoThumbnailError::NotJpeg)
                .to_string()
                .contains("JPEG")
        );
    }
}
