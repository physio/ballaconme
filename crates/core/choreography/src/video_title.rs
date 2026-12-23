//! The title of a reference video, as its video source reports it.

use core::fmt;

/// Why a text is not a valid [`VideoTitle`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoTitleError {
    /// The text was empty, or only whitespace and control characters.
    Empty,
}

impl fmt::Display for VideoTitleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "the video title is empty"),
        }
    }
}

impl std::error::Error for VideoTitleError {}

/// The title of a reference video, as its video source reports it when it downloads the video.
///
/// It is kept with the cast, so that the teacher recognises the video in the choreography
/// library. Invariants, established on construction: it is on one line, without control
/// characters, runs of whitespace or surrounding whitespace, never empty, and at most
/// [`MAX_CHARS`](Self::MAX_CHARS) characters long (a longer title is cut, ending with `…`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VideoTitle(String);

impl VideoTitle {
    /// The longest title kept, in characters.
    pub const MAX_CHARS: usize = 200;

    /// The title `text`, on one line: control characters and runs of whitespace become a single
    /// space, surrounding whitespace is dropped, and a title longer than
    /// [`MAX_CHARS`](Self::MAX_CHARS) is cut to that length, its last character replaced by `…`.
    ///
    /// # Errors
    ///
    /// Returns [`VideoTitleError::Empty`] when nothing is left.
    pub fn new(text: &str) -> Result<Self, VideoTitleError> {
        let words: Vec<&str> = text
            .split(|c: char| c.is_whitespace() || c.is_control())
            .filter(|word| !word.is_empty())
            .collect();
        if words.is_empty() {
            return Err(VideoTitleError::Empty);
        }
        let single_line = words.join(" ");
        if single_line.chars().count() <= Self::MAX_CHARS {
            return Ok(Self(single_line));
        }
        let mut cut: String = single_line.chars().take(Self::MAX_CHARS - 1).collect();
        cut.truncate(cut.trim_end().len());
        cut.push('…');
        Ok(Self(cut))
    }

    /// The title as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for VideoTitle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_an_ordinary_title_as_it_is() {
        let title = VideoTitle::new("Dance class — Level 2 (Official)").unwrap();
        assert_eq!(title.as_str(), "Dance class — Level 2 (Official)");
        assert_eq!(title.to_string(), "Dance class — Level 2 (Official)");
    }

    #[test]
    fn puts_the_title_on_one_line_without_extra_whitespace() {
        let title = VideoTitle::new("  First line\r\nsecond\tline \u{7}  end  ").unwrap();
        assert_eq!(title.as_str(), "First line second line end");
    }

    #[test]
    fn refuses_a_title_without_any_text() {
        for text in ["", "   ", "\n\t\r", "\u{0}\u{1b}"] {
            assert_eq!(
                VideoTitle::new(text),
                Err(VideoTitleError::Empty),
                "{text:?}"
            );
        }
        assert_eq!(
            VideoTitleError::Empty.to_string(),
            "the video title is empty"
        );
    }

    #[test]
    fn keeps_a_title_of_exactly_the_longest_length() {
        let longest = "é".repeat(VideoTitle::MAX_CHARS);
        assert_eq!(VideoTitle::new(&longest).unwrap().as_str(), longest);
    }

    #[test]
    fn cuts_a_longer_title_with_an_ellipsis_on_a_character_boundary() {
        let long = "è".repeat(VideoTitle::MAX_CHARS + 50);
        let title = VideoTitle::new(&long).unwrap();
        assert_eq!(title.as_str().chars().count(), VideoTitle::MAX_CHARS);
        assert!(title.as_str().ends_with('…'));
        assert!(title.as_str().starts_with("èè"));
    }

    #[test]
    fn does_not_leave_a_space_before_the_ellipsis() {
        let text = format!(
            "{} {}",
            "a".repeat(VideoTitle::MAX_CHARS - 2),
            "b".repeat(10)
        );
        let title = VideoTitle::new(&text).unwrap();
        assert_eq!(
            title.as_str(),
            format!("{}…", "a".repeat(VideoTitle::MAX_CHARS - 2))
        );
    }
}
