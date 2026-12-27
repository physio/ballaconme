//! The video source port: getting a local copy of a reference video.

use core::fmt;
use core::num::NonZeroU64;

use crate::{Cancellation, VideoUrl};

/// How many bytes of the current file a video source has received, and the total when it is
/// known.
///
/// A video may arrive as several files (picture and sound), so successive progress reports
/// can start again from zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    downloaded_bytes: u64,
    total_bytes: Option<NonZeroU64>,
}

impl DownloadProgress {
    /// Creates a progress report. A total of zero means the total is not known.
    #[must_use]
    pub fn new(downloaded_bytes: u64, total_bytes: Option<u64>) -> Self {
        Self {
            downloaded_bytes,
            total_bytes: total_bytes.and_then(NonZeroU64::new),
        }
    }

    /// The bytes received so far.
    #[must_use]
    pub const fn downloaded_bytes(self) -> u64 {
        self.downloaded_bytes
    }

    /// The expected size of the file, when known.
    #[must_use]
    pub fn total_bytes(self) -> Option<u64> {
        self.total_bytes.map(NonZeroU64::get)
    }

    /// The share of the file received so far, in [0, 1], when the total is known.
    ///
    /// The total is sometimes only an estimate, so the result is capped at 1.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "a progress fraction does not need byte precision"
    )]
    pub fn fraction(self) -> Option<f64> {
        let total = self.total_bytes?.get() as f64;
        Some((self.downloaded_bytes as f64 / total).min(1.0))
    }
}

/// Why a video source could not provide a reference video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoSourceError {
    /// The address does not point to a video the source can handle.
    Unsupported,
    /// The video exists in principle but cannot be obtained: private, removed, blocked or
    /// age-restricted. Holds the source's explanation.
    Unavailable(String),
    /// The network failed or could not be reached. Holds the source's explanation.
    Network(String),
    /// The video site refused the download for now, for example after the same video was
    /// downloaded many times in a row (HTTP 403 or 429). Trying again later often works. Holds
    /// the source's explanation.
    Refused(String),
    /// The program the source relies on is not installed.
    ToolMissing,
    /// The download was cancelled.
    Cancelled,
    /// Any other failure. Holds the source's explanation.
    Failed(String),
}

impl fmt::Display for VideoSourceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => write!(f, "the address does not point to a supported video"),
            Self::Unavailable(detail) => write!(f, "the video is not available: {detail}"),
            Self::Network(detail) => {
                write!(f, "network error while downloading the video: {detail}")
            }
            Self::Refused(detail) => {
                write!(f, "the video site refused the download for now: {detail}")
            }
            Self::ToolMissing => write!(f, "the video download tool is not installed"),
            Self::Cancelled => write!(f, "the download was cancelled"),
            Self::Failed(detail) => write!(f, "the video download failed: {detail}"),
        }
    }
}

impl std::error::Error for VideoSourceError {}

/// Port: gets a local copy of a reference video from a video URL.
///
/// The copy is meant for frame decoding and playback only. Dropping the returned video must
/// delete it, unless the playback cache keeps it (see [`CacheLimits`](crate::CacheLimits)):
/// nothing else keeps a reference video, and nothing ever shares it.
pub trait VideoSource {
    /// A local copy of a reference video. Dropping it deletes the copy.
    type Video;

    /// Gets a local copy of the video at `url`.
    ///
    /// Reports progress through `on_progress` while downloading, and stops as soon as
    /// possible once `cancellation` is cancelled. Nothing is left behind when it fails.
    ///
    /// # Errors
    ///
    /// Returns a [`VideoSourceError`] that says why the video could not be obtained,
    /// including [`VideoSourceError::Cancelled`] when the download was cancelled.
    fn fetch(
        &self,
        url: &VideoUrl,
        on_progress: &mut dyn FnMut(DownloadProgress),
        cancellation: &Cancellation,
    ) -> Result<Self::Video, VideoSourceError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_received_and_total_bytes() {
        let progress = DownloadProgress::new(250, Some(1000));
        assert_eq!(progress.downloaded_bytes(), 250);
        assert_eq!(progress.total_bytes(), Some(1000));
        assert_eq!(progress.fraction(), Some(0.25));
    }

    #[test]
    fn has_no_fraction_when_the_total_is_unknown() {
        let progress = DownloadProgress::new(250, None);
        assert_eq!(progress.total_bytes(), None);
        assert_eq!(progress.fraction(), None);
    }

    #[test]
    fn treats_a_zero_total_as_unknown() {
        let progress = DownloadProgress::new(0, Some(0));
        assert_eq!(progress.total_bytes(), None);
        assert_eq!(progress.fraction(), None);
    }

    #[test]
    fn starts_at_zero_and_ends_at_one() {
        assert_eq!(DownloadProgress::new(0, Some(1000)).fraction(), Some(0.0));
        assert_eq!(
            DownloadProgress::new(1000, Some(1000)).fraction(),
            Some(1.0)
        );
    }

    #[test]
    fn caps_the_fraction_when_the_estimated_total_is_exceeded() {
        assert_eq!(
            DownloadProgress::new(1500, Some(1000)).fraction(),
            Some(1.0)
        );
    }

    #[test]
    fn handles_the_largest_byte_counts() {
        let progress = DownloadProgress::new(u64::MAX, Some(u64::MAX));
        assert_eq!(progress.fraction(), Some(1.0));
    }

    #[test]
    fn explains_each_failure() {
        assert_eq!(
            VideoSourceError::Unsupported.to_string(),
            "the address does not point to a supported video"
        );
        assert_eq!(
            VideoSourceError::Unavailable("Private video".into()).to_string(),
            "the video is not available: Private video"
        );
        assert_eq!(
            VideoSourceError::Network("timed out".into()).to_string(),
            "network error while downloading the video: timed out"
        );
        assert_eq!(
            VideoSourceError::Refused("HTTP Error 403: Forbidden".into()).to_string(),
            "the video site refused the download for now: HTTP Error 403: Forbidden"
        );
        assert_eq!(
            VideoSourceError::ToolMissing.to_string(),
            "the video download tool is not installed"
        );
        assert_eq!(
            VideoSourceError::Cancelled.to_string(),
            "the download was cancelled"
        );
        assert_eq!(
            VideoSourceError::Failed("disk full".into()).to_string(),
            "the video download failed: disk full"
        );
    }

    #[test]
    fn is_a_standard_error_without_a_source() {
        let error: &dyn std::error::Error = &VideoSourceError::Cancelled;
        assert!(error.source().is_none());
    }
}
