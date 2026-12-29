//! A stable key that identifies a reference video by where it comes from.

use core::fmt;

use crate::VideoUrl;

/// The prefix of the id of a youtube.com video.
const YOUTUBE_PREFIX: &str = "youtube:";
/// The prefix of the id of any other address.
const URL_PREFIX: &str = "url:";

/// Why a text is not a [`VideoSourceId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoSourceIdError {
    /// The text is not an id any video URL gives. Holds the text.
    NotAnId(String),
}

impl fmt::Display for VideoSourceIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnId(text) => write!(f, "{text:?} is not a video source id"),
        }
    }
}

impl std::error::Error for VideoSourceIdError {}

/// A stable key that identifies a reference video by where it comes from, whichever way its
/// address was written.
///
/// - Addresses of the same video on youtube.com (watch page, short link, Shorts, embed or live page,
///   with or without a start time or a playlist) give `youtube:<video id>`.
/// - Any other address gives `url:<address>`, without its fragment and with the scheme and
///   the host in lower case.
///
/// The same address always gives the same id, so a choreography can be found again later.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VideoSourceId(String);

impl VideoSourceId {
    /// The id of the reference video at `url`.
    #[must_use]
    pub fn from_url(url: &VideoUrl) -> Self {
        let parts = UrlParts::split(url.as_str());
        match youtube_video_id(&parts) {
            Some(video_id) => Self(format!("{YOUTUBE_PREFIX}{video_id}")),
            None => Self(format!(
                "{URL_PREFIX}{}://{}{}",
                parts.scheme, parts.authority, parts.path_and_query
            )),
        }
    }

    /// The id written as text by [`as_str`](Self::as_str), read back, for example from the
    /// choreography store.
    ///
    /// # Errors
    ///
    /// Returns [`VideoSourceIdError::NotAnId`] when no video URL gives `text` as its id: an
    /// unknown prefix, a malformed youtube.com video id, or an address that is not in the
    /// normalized form [`from_url`](Self::from_url) writes.
    pub fn parse(text: &str) -> Result<Self, VideoSourceIdError> {
        let not_an_id = || VideoSourceIdError::NotAnId(text.to_owned());
        if let Some(video_id) = text.strip_prefix(YOUTUBE_PREFIX) {
            return if is_youtube_video_id(video_id) {
                Ok(Self(text.to_owned()))
            } else {
                Err(not_an_id())
            };
        }
        let address = text.strip_prefix(URL_PREFIX).ok_or_else(not_an_id)?;
        let url = VideoUrl::parse(address).map_err(|_| not_an_id())?;
        let id = Self::from_url(&url);
        if id.0 == text {
            Ok(id)
        } else {
            Err(not_an_id())
        }
    }

    /// An address of the video: the watch page of a youtube.com video, or the address the id
    /// was made of. Its id is this id again.
    #[must_use]
    pub fn video_url(&self) -> VideoUrl {
        let address = match self.0.strip_prefix(YOUTUBE_PREFIX) {
            Some(video_id) => format!("https://www.youtube.com/watch?v={video_id}"),
            None => self
                .0
                .strip_prefix(URL_PREFIX)
                .unwrap_or(&self.0)
                .to_owned(),
        };
        // Every id is made from a valid video URL, and the address it holds is one too.
        VideoUrl::parse(&address)
            .unwrap_or_else(|_| unreachable!("a video source id always holds a valid address"))
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the id names a youtube.com video (`youtube:<video id>`), rather than any other
    /// address (`url:<address>`).
    #[must_use]
    pub fn is_youtube(&self) -> bool {
        self.0.starts_with(YOUTUBE_PREFIX)
    }

    /// The id youtube.com gives the video, 11 letters, digits, `-` or `_`, for a youtube.com
    /// video; `None` for any other address.
    #[must_use]
    pub fn youtube_video_id(&self) -> Option<&str> {
        self.0.strip_prefix(YOUTUBE_PREFIX)
    }
}

impl fmt::Display for VideoSourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The parts of a video URL that matter for its id.
struct UrlParts<'a> {
    /// The scheme, in lower case.
    scheme: String,
    /// User information, host and port, in lower case.
    authority: String,
    /// Everything after the authority up to the fragment, as written.
    path_and_query: &'a str,
}

impl<'a> UrlParts<'a> {
    /// Splits a valid video URL. A [`VideoUrl`] always has `://` after its scheme.
    fn split(url: &'a str) -> Self {
        let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
        let without_fragment = rest.split('#').next().unwrap_or_default();
        let authority_end = without_fragment
            .find(['/', '?'])
            .unwrap_or(without_fragment.len());
        let (authority, path_and_query) = without_fragment.split_at(authority_end);
        Self {
            scheme: scheme.to_ascii_lowercase(),
            authority: authority.to_ascii_lowercase(),
            path_and_query,
        }
    }

    /// The host, without user information, port or a leading `www.`, `m.` or `music.`.
    fn host(&self) -> &str {
        let host_and_port = self.authority.rsplit('@').next().unwrap_or_default();
        let host = host_and_port.split(':').next().unwrap_or_default();
        ["www.", "m.", "music."]
            .iter()
            .find_map(|prefix| host.strip_prefix(prefix))
            .unwrap_or(host)
    }

    /// The path, without the query.
    fn path(&self) -> &str {
        self.path_and_query.split('?').next().unwrap_or_default()
    }

    /// The value of the query parameter `name`, if present.
    fn query_parameter(&self, name: &str) -> Option<&str> {
        let (_, query) = self.path_and_query.split_once('?')?;
        query.split('&').find_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            (key == name).then_some(value)
        })
    }
}

/// The id of the youtube.com video that `parts` point to, if they point to one.
fn youtube_video_id<'a>(parts: &'a UrlParts<'_>) -> Option<&'a str> {
    let path = parts.path();
    let candidate = match parts.host() {
        "youtu.be" => path.strip_prefix('/')?.split('/').next()?,
        "youtube.com" | "youtube-nocookie.com" => {
            if path == "/watch" {
                parts.query_parameter("v")?
            } else {
                ["/shorts/", "/embed/", "/live/", "/v/"]
                    .iter()
                    .find_map(|prefix| path.strip_prefix(prefix))?
                    .split('/')
                    .next()?
            }
        }
        _ => return None,
    };
    is_youtube_video_id(candidate).then_some(candidate)
}

/// Whether `text` has the shape of a youtube.com video id: 11 letters, digits, `-` or `_`.
fn is_youtube_video_id(text: &str) -> bool {
    text.len() == 11
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id_of(text: &str) -> String {
        VideoSourceId::from_url(&VideoUrl::parse(text).unwrap())
            .as_str()
            .to_owned()
    }

    #[test]
    fn identifies_a_youtube_watch_page_by_its_video_id() {
        assert_eq!(
            id_of("https://www.youtube.com/watch?v=cK-nxKOJUY8"),
            "youtube:cK-nxKOJUY8"
        );
    }

    #[test]
    fn gives_every_address_of_the_same_youtube_video_the_same_id() {
        for text in [
            "https://youtube.com/watch?v=cK-nxKOJUY8",
            "http://m.youtube.com/watch?v=cK-nxKOJUY8",
            "https://music.youtube.com/watch?v=cK-nxKOJUY8",
            "https://www.youtube.com/watch?feature=share&v=cK-nxKOJUY8&t=30s",
            "https://www.youtube.com/watch?v=cK-nxKOJUY8&list=PL123#comments",
            "https://WWW.YouTube.COM/watch?v=cK-nxKOJUY8",
            "HTTPS://youtu.be/cK-nxKOJUY8?si=abcdef",
            "https://youtu.be/cK-nxKOJUY8",
            "https://www.youtube.com/shorts/cK-nxKOJUY8",
            "https://www.youtube.com/embed/cK-nxKOJUY8?start=10",
            "https://www.youtube-nocookie.com/embed/cK-nxKOJUY8",
            "https://www.youtube.com/live/cK-nxKOJUY8",
            "https://www.youtube.com/v/cK-nxKOJUY8",
            "https://www.youtube.com:443/watch?v=cK-nxKOJUY8",
        ] {
            assert_eq!(id_of(text), "youtube:cK-nxKOJUY8", "{text}");
        }
    }

    #[test]
    fn keeps_the_case_of_the_youtube_video_id() {
        assert_ne!(
            id_of("https://youtu.be/ck-nxkojuy8"),
            id_of("https://youtu.be/cK-nxKOJUY8")
        );
    }

    #[test]
    fn falls_back_to_the_address_for_youtube_pages_that_are_not_one_video() {
        for (text, expected) in [
            (
                "https://www.youtube.com/watch?list=PL123",
                "url:https://www.youtube.com/watch?list=PL123",
            ),
            (
                "https://www.youtube.com/watch?v=short",
                "url:https://www.youtube.com/watch?v=short",
            ),
            (
                "https://www.youtube.com/watch?v=cK-nxKOJUY8x",
                "url:https://www.youtube.com/watch?v=cK-nxKOJUY8x",
            ),
            (
                "https://www.youtube.com/@channel",
                "url:https://www.youtube.com/@channel",
            ),
            ("https://youtu.be/", "url:https://youtu.be/"),
            (
                "https://youtu.be/cK-nxKOJU!8",
                "url:https://youtu.be/cK-nxKOJU!8",
            ),
            ("https://www.youtube.com", "url:https://www.youtube.com"),
        ] {
            assert_eq!(id_of(text), expected, "{text}");
        }
    }

    #[test]
    fn does_not_mistake_look_alike_hosts_for_youtube() {
        assert_eq!(
            id_of("https://notyoutube.com/watch?v=cK-nxKOJUY8"),
            "url:https://notyoutube.com/watch?v=cK-nxKOJUY8"
        );
        assert_eq!(
            id_of("https://youtube.com.example.org/watch?v=cK-nxKOJUY8"),
            "url:https://youtube.com.example.org/watch?v=cK-nxKOJUY8"
        );
    }

    #[test]
    fn identifies_other_addresses_by_the_address_without_its_fragment() {
        assert_eq!(
            id_of("https://example.com/videos/dance.mp4#t=10"),
            "url:https://example.com/videos/dance.mp4"
        );
        assert_eq!(
            id_of("https://example.com/v?id=7"),
            "url:https://example.com/v?id=7"
        );
    }

    #[test]
    fn ignores_the_case_of_the_scheme_and_host_but_not_of_the_path() {
        assert_eq!(
            id_of("HTTPS://Example.COM/Videos/Dance.mp4"),
            "url:https://example.com/Videos/Dance.mp4"
        );
        assert_ne!(
            id_of("https://example.com/Dance.mp4"),
            id_of("https://example.com/dance.mp4")
        );
    }

    #[test]
    fn keeps_http_and_https_apart_for_other_addresses() {
        assert_ne!(
            id_of("http://example.com/v"),
            id_of("https://example.com/v")
        );
    }

    #[test]
    fn handles_addresses_with_only_a_host_or_only_a_query() {
        assert_eq!(id_of("https://example.com"), "url:https://example.com");
        assert_eq!(
            id_of("https://example.com?x=1"),
            "url:https://example.com?x=1"
        );
        assert_eq!(id_of("http://[::1]:8080/v"), "url:http://[::1]:8080/v");
    }

    #[test]
    fn reads_back_every_id_it_writes() {
        for text in [
            "https://youtu.be/cK-nxKOJUY8?t=3",
            "https://www.youtube.com/watch?list=PL123",
            "HTTPS://Example.COM/Videos/Dance.mp4#t=10",
            "http://[::1]:8080/v",
            "https://example.com",
        ] {
            let id = VideoSourceId::from_url(&VideoUrl::parse(text).unwrap());
            assert_eq!(VideoSourceId::parse(id.as_str()), Ok(id.clone()), "{text}");
        }
    }

    #[test]
    fn refuses_text_that_no_video_url_gives_as_its_id() {
        for text in [
            "",
            "youtube:",
            "youtube:short",
            "youtube:cK-nxKOJU!8",
            "url:",
            "url:ftp://example.com/v",
            "url:https://Example.com/v",
            "url:https://example.com/v#fragment",
            "url:https://youtu.be/cK-nxKOJUY8",
            "vimeo:12345",
            "https://example.com/v",
        ] {
            assert_eq!(
                VideoSourceId::parse(text),
                Err(VideoSourceIdError::NotAnId(text.to_owned())),
                "{text}"
            );
        }
        assert_eq!(
            VideoSourceIdError::NotAnId("vimeo:1".into()).to_string(),
            "\"vimeo:1\" is not a video source id"
        );
    }

    #[test]
    fn gives_the_watch_page_of_a_youtube_video() {
        let id = VideoSourceId::parse("youtube:cK-nxKOJUY8").unwrap();
        assert_eq!(
            id.video_url().as_str(),
            "https://www.youtube.com/watch?v=cK-nxKOJUY8"
        );
        assert_eq!(VideoSourceId::from_url(&id.video_url()), id);
    }

    #[test]
    fn gives_the_normalized_address_of_any_other_video() {
        let id = id_of("HTTPS://Example.COM/Videos/Dance.mp4#t=10");
        let id = VideoSourceId::parse(&id).unwrap();
        assert_eq!(
            id.video_url().as_str(),
            "https://example.com/Videos/Dance.mp4"
        );
        assert_eq!(VideoSourceId::from_url(&id.video_url()), id);
    }

    #[test]
    fn is_deterministic_and_displays_as_text() {
        let url = VideoUrl::parse("https://youtu.be/cK-nxKOJUY8").unwrap();
        let id = VideoSourceId::from_url(&url);
        assert_eq!(id, VideoSourceId::from_url(&url));
        assert_eq!(id.to_string(), "youtube:cK-nxKOJUY8");
    }

    #[test]
    fn tells_youtube_videos_from_other_addresses() {
        let of = |text: &str| VideoSourceId::from_url(&VideoUrl::parse(text).unwrap());
        assert!(of("https://www.youtube.com/watch?v=cK-nxKOJUY8").is_youtube());
        assert!(of("https://youtube.com/shorts/cK-nxKOJUY8").is_youtube());
        assert!(!of("https://example.com/youtube:cK-nxKOJUY8").is_youtube());
        assert!(!of("https://www.youtube.com/feed/trending").is_youtube());
    }

    #[test]
    fn gives_the_youtube_video_id_of_a_youtube_video_only() {
        let of = |text: &str| VideoSourceId::from_url(&VideoUrl::parse(text).unwrap());
        assert_eq!(
            of("https://youtube.com/shorts/cK-nxKOJUY8?t=3").youtube_video_id(),
            Some("cK-nxKOJUY8")
        );
        assert_eq!(
            VideoSourceId::parse("youtube:tF8CtVyh--w")
                .unwrap()
                .youtube_video_id(),
            Some("tF8CtVyh--w")
        );
        assert_eq!(
            of("https://example.com/youtube:cK-nxKOJUY8").youtube_video_id(),
            None
        );
        assert_eq!(of("https://example.com/v.mp4").youtube_video_id(), None);
    }
}
