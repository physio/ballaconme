//! The record of one cached video: a small text file next to the video, written last, so that a
//! folder without a readable record is never taken for a cached video.
//!
//! The format is one `key value` pair a line, after a first line that names the format:
//!
//! ```text
//! ballaconme-playback-cache 1
//! source youtube:cK-nxKOJUY8
//! video video.mp4
//! video-bytes 73400320
//! last-used 1798027200
//! thumbnail thumbnail.webp
//! title Kids group dance
//! ```
//!
//! `thumbnail` and `title` are optional. Every value is one line: file names are plain names,
//! and a video title never holds a line break.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use choreography::{CacheTime, VideoSourceId, VideoTitle};

/// The name of the record inside the folder of a cached video.
pub const RECORD_FILE: &str = "cache-entry.txt";
/// The first line of a record: the format and its version.
const HEADER: &str = "ballaconme-playback-cache 1";

/// What the playback cache knows of one cached video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryRecord {
    /// The reference video it is a copy of.
    pub source: VideoSourceId,
    /// The name of the video file in the folder.
    pub video: String,
    /// The size of the video file when it was kept: a file of another size is damaged.
    pub video_bytes: u64,
    /// When it was last prepared or danced.
    pub last_used: CacheTime,
    /// The name of the picture the video site published for it, in the folder, if any.
    pub thumbnail: Option<String>,
    /// Its title, as the video source reported it, if known.
    pub title: Option<VideoTitle>,
}

impl EntryRecord {
    /// The record as text.
    pub fn to_text(&self) -> String {
        let mut text = format!(
            "{HEADER}\nsource {}\nvideo {}\nvideo-bytes {}\nlast-used {}\n",
            self.source.as_str(),
            self.video,
            self.video_bytes,
            self.last_used.unix_secs()
        );
        if let Some(thumbnail) = &self.thumbnail {
            let _ = writeln!(text, "thumbnail {thumbnail}");
        }
        if let Some(title) = &self.title {
            let _ = writeln!(text, "title {}", title.as_str());
        }
        text
    }

    /// Reads a record written by [`to_text`](Self::to_text).
    ///
    /// # Errors
    ///
    /// Returns why `text` is not a record: another format, a missing, repeated or unknown key,
    /// or a value that is not valid.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err("not a playback cache record".into());
        }
        let mut source = None;
        let mut video = None;
        let mut video_bytes = None;
        let mut last_used = None;
        let mut thumbnail = None;
        let mut title = None;
        for line in lines {
            let (key, value) = line
                .split_once(' ')
                .ok_or_else(|| format!("a line without a value: {line:?}"))?;
            let repeated = match key {
                "source" => source
                    .replace(VideoSourceId::parse(value).map_err(|error| error.to_string())?)
                    .is_some(),
                "video" => video.replace(plain_file_name(value)?).is_some(),
                "video-bytes" => video_bytes.replace(number(value)?).is_some(),
                "last-used" => last_used
                    .replace(CacheTime::from_unix_secs(number(value)?))
                    .is_some(),
                "thumbnail" => thumbnail.replace(plain_file_name(value)?).is_some(),
                "title" => title
                    .replace(VideoTitle::new(value).map_err(|error| error.to_string())?)
                    .is_some(),
                _ => return Err(format!("an unknown key: {key:?}")),
            };
            if repeated {
                return Err(format!("a repeated key: {key:?}"));
            }
        }
        let missing = |key: &str| format!("no {key}");
        Ok(Self {
            source: source.ok_or_else(|| missing("source"))?,
            video: video.ok_or_else(|| missing("video"))?,
            video_bytes: video_bytes.ok_or_else(|| missing("video-bytes"))?,
            last_used: last_used.ok_or_else(|| missing("last-used"))?,
            thumbnail,
            title,
        })
    }

    /// Writes the record into `folder`, replacing any earlier one at once: a record is never
    /// half written.
    ///
    /// # Errors
    ///
    /// Returns the operating system error when it cannot be written.
    pub fn write(&self, folder: &Path) -> io::Result<()> {
        let fresh = folder.join(format!("{RECORD_FILE}.new"));
        fs::write(&fresh, self.to_text())?;
        fs::rename(&fresh, folder.join(RECORD_FILE))
    }

    /// Reads the record in `folder`.
    ///
    /// # Errors
    ///
    /// Returns the operating system error when it cannot be read, and an `InvalidData` error
    /// when it is not a record.
    pub fn read(folder: &Path) -> io::Result<Self> {
        let text = fs::read_to_string(folder.join(RECORD_FILE))?;
        Self::parse(&text).map_err(|reason| io::Error::new(io::ErrorKind::InvalidData, reason))
    }
}

/// A file name that stays inside its folder: no separator, not `.` or `..`, not empty.
fn plain_file_name(value: &str) -> Result<String, String> {
    let plain = !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains(['/', '\\', ':'])
        && !value.chars().any(char::is_control);
    if plain {
        Ok(value.to_owned())
    } else {
        Err(format!("not a plain file name: {value:?}"))
    }
}

/// A whole number of digits only.
fn number(value: &str) -> Result<u64, String> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("not a number: {value:?}"));
    }
    value
        .parse()
        .map_err(|_| format!("not a number: {value:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use choreography::VideoUrl;

    fn record() -> EntryRecord {
        EntryRecord {
            source: VideoSourceId::from_url(
                &VideoUrl::parse("https://youtu.be/cK-nxKOJUY8").unwrap(),
            ),
            video: "video.mp4".into(),
            video_bytes: 73_400_320,
            last_used: CacheTime::from_unix_secs(1_798_027_200),
            thumbnail: Some("thumbnail.webp".into()),
            title: Some(VideoTitle::new("Kids group dance").unwrap()),
        }
    }

    #[test]
    fn writes_one_value_a_line_after_the_format() {
        assert_eq!(
            record().to_text(),
            "ballaconme-playback-cache 1\nsource youtube:cK-nxKOJUY8\nvideo video.mp4\n\
             video-bytes 73400320\nlast-used 1798027200\nthumbnail thumbnail.webp\n\
             title Kids group dance\n"
        );
    }

    #[test]
    fn reads_back_what_it_wrote() {
        let full = record();
        assert_eq!(EntryRecord::parse(&full.to_text()), Ok(full.clone()));
        let bare = EntryRecord {
            thumbnail: None,
            title: None,
            ..full
        };
        assert_eq!(EntryRecord::parse(&bare.to_text()), Ok(bare));
    }

    #[test]
    fn reads_a_title_with_spaces_and_accents() {
        let titled = EntryRecord {
            title: Some(VideoTitle::new("Ballò  di gruppo: 2ª parte").unwrap()),
            ..record()
        };
        assert_eq!(EntryRecord::parse(&titled.to_text()), Ok(titled));
    }

    #[test]
    fn refuses_text_that_is_not_a_record() {
        assert!(EntryRecord::parse("").is_err());
        assert!(EntryRecord::parse("something else\nsource youtube:cK-nxKOJUY8").is_err());
        let text = record().to_text();
        assert!(EntryRecord::parse(&text.replace("1\n", "2\n")).is_err());
    }

    #[test]
    fn refuses_a_record_without_a_required_value() {
        for key in ["source ", "video ", "video-bytes ", "last-used "] {
            let text: String = record()
                .to_text()
                .lines()
                .filter(|line| !line.starts_with(key))
                .flat_map(|line| [line, "\n"])
                .collect();
            assert!(EntryRecord::parse(&text).is_err(), "{key}");
        }
    }

    #[test]
    fn refuses_repeated_unknown_and_malformed_values() {
        let text = record().to_text();
        for bad in [
            format!("{text}video other.mp4\n"),
            format!("{text}colour red\n"),
            format!("{text}lonely\n"),
            text.replace("video-bytes 73400320", "video-bytes -1"),
            text.replace("video-bytes 73400320", "video-bytes 1e9"),
            text.replace(
                "video-bytes 73400320",
                "video-bytes 99999999999999999999999",
            ),
            text.replace("last-used 1798027200", "last-used +5"),
            text.replace("source youtube:cK-nxKOJUY8", "source C:/Windows"),
            text.replace("title Kids group dance", "title    "),
        ] {
            assert!(EntryRecord::parse(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn refuses_file_names_that_leave_the_folder() {
        let text = record().to_text();
        for name in [
            "../video.mp4",
            "..",
            ".",
            "C:video.mp4",
            "a\\b.mp4",
            "sub/video.mp4",
        ] {
            let bad = text.replace("video video.mp4", &format!("video {name}"));
            assert!(EntryRecord::parse(&bad).is_err(), "{name}");
            let bad = text.replace("thumbnail thumbnail.webp", &format!("thumbnail {name}"));
            assert!(EntryRecord::parse(&bad).is_err(), "{name}");
        }
    }

    #[test]
    fn writes_and_reads_a_record_in_a_folder() {
        let folder =
            std::env::temp_dir().join(format!("ballaconme-test-record-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        assert_eq!(
            EntryRecord::read(&folder).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        record().write(&folder).unwrap();
        let later = EntryRecord {
            last_used: CacheTime::from_unix_secs(1_798_100_000),
            ..record()
        };
        later.write(&folder).unwrap();
        assert_eq!(EntryRecord::read(&folder).unwrap(), later);
        let names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, [RECORD_FILE], "no leftover of the replaced record");
        fs::write(folder.join(RECORD_FILE), "garbage").unwrap();
        assert_eq!(
            EntryRecord::read(&folder).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        fs::remove_dir_all(&folder).unwrap();
    }
}
