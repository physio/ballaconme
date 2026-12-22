//! The web address of a reference video.

use core::fmt;

/// Why a text is not a valid [`VideoUrl`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoUrlError {
    /// The text was empty or only whitespace.
    Empty,
    /// The text was longer than [`VideoUrl::MAX_LEN`] bytes.
    TooLong,
    /// The address did not start with `http://` or `https://`.
    UnsupportedScheme,
    /// The address had no host after the scheme.
    MissingHost,
    /// The address contained whitespace or a control character.
    ForbiddenCharacter,
}

impl fmt::Display for VideoUrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the video address is empty"),
            Self::TooLong => write!(
                f,
                "the video address is longer than {} characters",
                VideoUrl::MAX_LEN
            ),
            Self::UnsupportedScheme => {
                write!(f, "the video address must start with http:// or https://")
            }
            Self::MissingHost => write!(f, "the video address has no host"),
            Self::ForbiddenCharacter => {
                write!(f, "the video address contains spaces or control characters")
            }
        }
    }
}

impl std::error::Error for VideoUrlError {}

/// The web address (http or https) the teacher pastes to identify a reference video.
///
/// Only the shape of the address is checked here. Whether it points to a video is up to the
/// video source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VideoUrl(String);

impl VideoUrl {
    /// The longest accepted address, in bytes.
    pub const MAX_LEN: usize = 2048;

    /// Parses an address, ignoring surrounding whitespace such as a pasted line break.
    ///
    /// # Errors
    ///
    /// Returns a [`VideoUrlError`] when the text is empty, too long, contains whitespace or
    /// control characters, does not use http or https, or has no host.
    pub fn parse(text: &str) -> Result<Self, VideoUrlError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(VideoUrlError::Empty);
        }
        if text.len() > Self::MAX_LEN {
            return Err(VideoUrlError::TooLong);
        }
        if text.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(VideoUrlError::ForbiddenCharacter);
        }
        let rest = strip_scheme(text).ok_or(VideoUrlError::UnsupportedScheme)?;
        if host(rest).is_empty() {
            return Err(VideoUrlError::MissingHost);
        }
        Ok(Self(text.to_owned()))
    }

    /// The address as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for VideoUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Returns what follows `http://` or `https://`, ignoring the scheme's case.
fn strip_scheme(text: &str) -> Option<&str> {
    ["https://", "http://"].iter().find_map(|scheme| {
        let prefix = text.get(..scheme.len())?;
        prefix
            .eq_ignore_ascii_case(scheme)
            .then(|| &text[scheme.len()..])
    })
}

/// The host part of what follows the scheme: no user information and no port.
fn host(after_scheme: &str) -> &str {
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host_and_port = authority.rsplit('@').next().unwrap_or_default();
    if host_and_port.starts_with('[') {
        // An IPv6 literal such as [::1]:8080 keeps its colons.
        return host_and_port
            .split_inclusive(']')
            .next()
            .unwrap_or_default();
    }
    host_and_port.split(':').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_typical_video_address() {
        let url = VideoUrl::parse("https://www.youtube.com/watch?v=cK-nxKOJUY8").unwrap();
        assert_eq!(url.as_str(), "https://www.youtube.com/watch?v=cK-nxKOJUY8");
    }

    #[test]
    fn accepts_plain_http_and_short_links() {
        assert!(VideoUrl::parse("http://example.com/video").is_ok());
        assert!(VideoUrl::parse("https://youtu.be/cK-nxKOJUY8").is_ok());
    }

    #[test]
    fn accepts_the_scheme_in_any_case() {
        assert!(VideoUrl::parse("HTTPS://example.com/v").is_ok());
        assert!(VideoUrl::parse("Http://example.com/v").is_ok());
    }

    #[test]
    fn trims_whitespace_around_a_pasted_address() {
        let url = VideoUrl::parse("  https://example.com/v \r\n").unwrap();
        assert_eq!(url.as_str(), "https://example.com/v");
    }

    #[test]
    fn accepts_a_host_with_port_user_information_or_ipv6_literal() {
        assert!(VideoUrl::parse("https://example.com:8443/v").is_ok());
        assert!(VideoUrl::parse("https://user@example.com/v").is_ok());
        assert!(VideoUrl::parse("http://[::1]:8080/v").is_ok());
    }

    #[test]
    fn rejects_an_empty_or_blank_text() {
        assert_eq!(VideoUrl::parse(""), Err(VideoUrlError::Empty));
        assert_eq!(VideoUrl::parse(" \t\n"), Err(VideoUrlError::Empty));
    }

    #[test]
    fn rejects_text_without_an_http_scheme() {
        for text in [
            "notaurl",
            "ftp://example.com/v",
            "www.youtube.com/watch?v=x",
            "--exec=calc",
            "file:///C:/videos/v.mp4",
        ] {
            assert_eq!(
                VideoUrl::parse(text),
                Err(VideoUrlError::UnsupportedScheme),
                "{text}"
            );
        }
    }

    #[test]
    fn rejects_an_address_without_a_host() {
        for text in [
            "https://",
            "https:///path",
            "https://?q=1",
            "https://user@/v",
            "https://:443/v",
        ] {
            assert_eq!(
                VideoUrl::parse(text),
                Err(VideoUrlError::MissingHost),
                "{text}"
            );
        }
    }

    #[test]
    fn rejects_inner_whitespace_and_control_characters() {
        for text in [
            "https://example.com/a b",
            "https://example.com/a\nb",
            "https://example.com/a\u{7}",
        ] {
            assert_eq!(
                VideoUrl::parse(text),
                Err(VideoUrlError::ForbiddenCharacter),
                "{text:?}"
            );
        }
    }

    #[test]
    fn accepts_an_address_of_exactly_the_maximum_length() {
        let prefix = "https://example.com/";
        let text = format!("{prefix}{}", "a".repeat(VideoUrl::MAX_LEN - prefix.len()));
        assert_eq!(text.len(), VideoUrl::MAX_LEN);
        assert!(VideoUrl::parse(&text).is_ok());
    }

    #[test]
    fn rejects_an_address_one_byte_too_long() {
        let prefix = "https://example.com/";
        let text = format!(
            "{prefix}{}",
            "a".repeat(VideoUrl::MAX_LEN - prefix.len() + 1)
        );
        assert_eq!(VideoUrl::parse(&text), Err(VideoUrlError::TooLong));
    }

    #[test]
    fn does_not_panic_on_multibyte_text_shorter_than_the_scheme() {
        assert_eq!(
            VideoUrl::parse("èèèè"),
            Err(VideoUrlError::UnsupportedScheme)
        );
        assert_eq!(
            VideoUrl::parse("httpè://x"),
            Err(VideoUrlError::UnsupportedScheme)
        );
    }

    #[test]
    fn keeps_non_ascii_characters_in_the_path() {
        let url = VideoUrl::parse("https://example.com/ballo-è").unwrap();
        assert_eq!(url.as_str(), "https://example.com/ballo-è");
    }

    #[test]
    fn displays_the_address_itself() {
        let url = VideoUrl::parse("https://example.com/v").unwrap();
        assert_eq!(url.to_string(), "https://example.com/v");
    }

    #[test]
    fn explains_each_rejection() {
        assert_eq!(
            VideoUrlError::Empty.to_string(),
            "the video address is empty"
        );
        assert_eq!(
            VideoUrlError::TooLong.to_string(),
            "the video address is longer than 2048 characters"
        );
        assert_eq!(
            VideoUrlError::UnsupportedScheme.to_string(),
            "the video address must start with http:// or https://"
        );
        assert_eq!(
            VideoUrlError::MissingHost.to_string(),
            "the video address has no host"
        );
        assert_eq!(
            VideoUrlError::ForbiddenCharacter.to_string(),
            "the video address contains spaces or control characters"
        );
    }
}
