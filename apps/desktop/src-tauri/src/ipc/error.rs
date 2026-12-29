//! The error every IPC command rejects with, and how domain errors map to it.

use core::fmt;

use body::PoseEstimatorError;
use choreography::{
    CandidateJoinError, CastError, ChoreographyStoreError, DanceTrimError, ExtractionError,
    FrameDecoderError, TimelineError, VideoSourceError, VideoUrlError,
};
use media::LiveError;
use serde::{Deserialize, Serialize};
use session::{BibError, CameraError, PlayerCountError, RoundError};
use sharing::{ConnectError, InvitationError, SwitchError};

/// Why a command failed, as a stable code the UI can switch on.
///
/// The UI chooses what to show from the code; the message of an [`IpcError`] is an English
/// explanation for logs and details.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The engine side of the command is not written yet.
    NotImplemented,
    /// The request is malformed: a missing field, a wrong type or a number out of range.
    InvalidRequest,
    /// The video URL is not a valid http or https address.
    InvalidUrl,
    /// The dance trim does not fit: its end is not after its start, or it lies beyond the
    /// video.
    InvalidTrim,
    /// A round setting is out of range.
    InvalidSettings,
    /// Another preparation or round is in progress.
    Busy,
    /// The preparation was cancelled.
    Cancelled,
    /// The address does not point to a video the video source can handle.
    VideoUnsupported,
    /// The video is private, removed, blocked or age-restricted.
    VideoUnavailable,
    /// The network failed: while downloading the video, while checking for or downloading an
    /// update of the app, or while reaching the colleagues' server.
    Network,
    /// The video site refused the download for now, for example after the same video was
    /// downloaded many times in a row. Trying again later often works; a stored choreography
    /// of the video is kept.
    DownloadRefused,
    /// A tool the engine relies on (yt-dlp, ffmpeg) is not installed.
    ToolMissing,
    /// The video download failed for another reason.
    DownloadFailed,
    /// The downloaded video cannot be read: corrupted, truncated, without frames.
    VideoUnreadable,
    /// The pose models could not be found, downloaded or loaded.
    PoseModelUnavailable,
    /// Pose estimation failed while running.
    PoseEstimationFailed,
    /// The reference dancer was found in no sampled frame of the video.
    NoDancerFound,
    /// Choreography extraction failed for another reason.
    ExtractionFailed,
    /// No choreography is prepared, so no round can start.
    NoChoreography,
    /// The choreography store cannot be changed: an entry cannot be deleted. Or the colleagues'
    /// server's access cannot be kept on this computer.
    StoreUnavailable,
    /// Nothing in the video is danced: the teacher sets a dance trim instead.
    NoDanceSegment,
    /// There is no camera, or none at the requested index.
    CameraNotFound,
    /// The camera exists but cannot be opened, for example because another app uses it.
    CameraUnavailable,
    /// The camera failed or was disconnected while filming.
    CameraFailed,
    /// A bug or an unexpected failure in the engine.
    Internal,
    /// No update of the app could be found, downloaded, verified or installed, for another
    /// reason than the network: the installed version stays.
    UpdateFailed,
    /// The text pasted is not an invitation to a colleagues' server: no `https://` address, or
    /// no access key after its `#`, or a key with a symbol mistyped.
    InvalidInvitation,
    /// The colleagues' server does not know the access key: revoked, or never given.
    AccessKeyRefused,
    /// The address answers, but it is not a colleagues' server this version of the app can use.
    ServerIncompatible,
}

impl ErrorCode {
    /// Every error code, in declaration order.
    pub const ALL: [Self; 29] = [
        Self::NotImplemented,
        Self::InvalidRequest,
        Self::InvalidUrl,
        Self::InvalidTrim,
        Self::InvalidSettings,
        Self::Busy,
        Self::Cancelled,
        Self::VideoUnsupported,
        Self::VideoUnavailable,
        Self::Network,
        Self::DownloadRefused,
        Self::ToolMissing,
        Self::DownloadFailed,
        Self::VideoUnreadable,
        Self::PoseModelUnavailable,
        Self::PoseEstimationFailed,
        Self::NoDancerFound,
        Self::ExtractionFailed,
        Self::NoChoreography,
        Self::StoreUnavailable,
        Self::NoDanceSegment,
        Self::CameraNotFound,
        Self::CameraUnavailable,
        Self::CameraFailed,
        Self::Internal,
        Self::UpdateFailed,
        Self::InvalidInvitation,
        Self::AccessKeyRefused,
        Self::ServerIncompatible,
    ];
}

/// The error a command rejects with: a stable code and an English explanation.
///
/// On the wire: `{ "code": "invalidUrl", "message": "the video address is empty" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct IpcError {
    /// Why the command failed.
    pub code: ErrorCode,
    /// An English explanation, for logs and details. Never shown as the only feedback.
    pub message: String,
}

impl IpcError {
    /// An error with `code` and `message`.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// The engine side of `command` is not written yet.
    #[must_use]
    pub fn not_implemented(command: &str) -> Self {
        Self::new(
            ErrorCode::NotImplemented,
            format!("the `{command}` command is not implemented yet"),
        )
    }

    /// Another preparation or round is in progress.
    #[must_use]
    pub fn busy() -> Self {
        Self::new(
            ErrorCode::Busy,
            "another preparation or round is in progress",
        )
    }

    /// The preparation was cancelled.
    #[must_use]
    pub fn cancelled() -> Self {
        Self::new(ErrorCode::Cancelled, "the preparation was cancelled")
    }

    /// No choreography is prepared.
    #[must_use]
    pub fn no_choreography() -> Self {
        Self::new(
            ErrorCode::NoChoreography,
            "no choreography is prepared: prepare a video first",
        )
    }

    /// A bug or an unexpected failure, explained by `message`.
    #[must_use]
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// A playback report or another request carried an invalid timestamp.
    #[must_use]
    pub fn invalid_timestamp(error: TimelineError) -> Self {
        Self::new(ErrorCode::InvalidRequest, error.to_string())
    }
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for IpcError {}

impl From<VideoUrlError> for IpcError {
    fn from(error: VideoUrlError) -> Self {
        Self::new(ErrorCode::InvalidUrl, error.to_string())
    }
}

impl From<VideoSourceError> for IpcError {
    fn from(error: VideoSourceError) -> Self {
        let code = match error {
            VideoSourceError::Unsupported => ErrorCode::VideoUnsupported,
            VideoSourceError::Unavailable(_) => ErrorCode::VideoUnavailable,
            VideoSourceError::Network(_) => ErrorCode::Network,
            VideoSourceError::Refused(_) => ErrorCode::DownloadRefused,
            VideoSourceError::ToolMissing => ErrorCode::ToolMissing,
            VideoSourceError::Cancelled => ErrorCode::Cancelled,
            VideoSourceError::Failed(_) => ErrorCode::DownloadFailed,
        };
        Self::new(code, error.to_string())
    }
}

impl From<FrameDecoderError> for IpcError {
    fn from(error: FrameDecoderError) -> Self {
        let code = match error {
            FrameDecoderError::ToolMissing => ErrorCode::ToolMissing,
            FrameDecoderError::Unreadable(_) => ErrorCode::VideoUnreadable,
            FrameDecoderError::Cancelled => ErrorCode::Cancelled,
            FrameDecoderError::Failed(_) => ErrorCode::ExtractionFailed,
        };
        Self::new(code, error.to_string())
    }
}

impl From<PoseEstimatorError> for IpcError {
    fn from(error: PoseEstimatorError) -> Self {
        let code = match error {
            PoseEstimatorError::ModelUnavailable(_) => ErrorCode::PoseModelUnavailable,
            PoseEstimatorError::Failed(_) => ErrorCode::PoseEstimationFailed,
        };
        Self::new(code, error.to_string())
    }
}

impl From<ExtractionError> for IpcError {
    fn from(error: ExtractionError) -> Self {
        match error {
            ExtractionError::Decoder(error) => error.into(),
            ExtractionError::Estimator(error) => error.into(),
            ExtractionError::EmptyVideo => Self::new(ErrorCode::VideoUnreadable, error.to_string()),
            ExtractionError::NoDancerFound => {
                Self::new(ErrorCode::NoDancerFound, error.to_string())
            }
            ExtractionError::InconsistentFrames(_) | ExtractionError::InvalidCast(_) => {
                Self::new(ErrorCode::ExtractionFailed, error.to_string())
            }
            ExtractionError::Cancelled => Self::new(ErrorCode::Cancelled, error.to_string()),
        }
    }
}

impl From<CastError> for IpcError {
    fn from(error: CastError) -> Self {
        let code = match error {
            CastError::UnknownCandidate(_) => ErrorCode::InvalidRequest,
            _ => ErrorCode::Internal,
        };
        Self::new(code, error.to_string())
    }
}

impl From<CandidateJoinError> for IpcError {
    fn from(error: CandidateJoinError) -> Self {
        Self::new(ErrorCode::InvalidRequest, error.to_string())
    }
}

impl From<ChoreographyStoreError> for IpcError {
    fn from(error: ChoreographyStoreError) -> Self {
        Self::new(ErrorCode::StoreUnavailable, error.to_string())
    }
}

impl From<DanceTrimError> for IpcError {
    fn from(error: DanceTrimError) -> Self {
        Self::new(ErrorCode::InvalidTrim, error.to_string())
    }
}

impl From<RoundError> for IpcError {
    fn from(error: RoundError) -> Self {
        let code = match error {
            RoundError::NoDanceSegment => ErrorCode::NoDanceSegment,
            RoundError::Trim(_) => ErrorCode::InvalidTrim,
            // The engine pairs a choreography with its own dance segments, and takes every
            // player's part from one cast: this is a bug.
            RoundError::SegmentsOfAnotherVideo { .. } | RoundError::PartsOfAnotherVideo { .. } => {
                ErrorCode::Internal
            }
        };
        Self::new(code, error.to_string())
    }
}

impl From<PlayerCountError> for IpcError {
    fn from(error: PlayerCountError) -> Self {
        Self::new(ErrorCode::InvalidSettings, error.to_string())
    }
}

impl From<BibError> for IpcError {
    fn from(error: BibError) -> Self {
        Self::new(ErrorCode::InvalidSettings, error.to_string())
    }
}

impl From<CameraError> for IpcError {
    fn from(error: CameraError) -> Self {
        let code = match error {
            CameraError::NotFound => ErrorCode::CameraNotFound,
            CameraError::Unavailable(_) => ErrorCode::CameraUnavailable,
            CameraError::Disconnected | CameraError::Stalled | CameraError::Failed(_) => {
                ErrorCode::CameraFailed
            }
        };
        Self::new(code, error.to_string())
    }
}

impl From<LiveError> for IpcError {
    fn from(error: LiveError) -> Self {
        match error {
            LiveError::Camera(error) => error.into(),
            LiveError::Estimator(error) => error.into(),
        }
    }
}

impl From<InvitationError> for IpcError {
    fn from(error: InvitationError) -> Self {
        Self::new(ErrorCode::InvalidInvitation, error.to_string())
    }
}

impl From<ConnectError> for IpcError {
    fn from(error: ConnectError) -> Self {
        let code = match error {
            ConnectError::Unreachable(_) => ErrorCode::Network,
            ConnectError::KeyRefused => ErrorCode::AccessKeyRefused,
            ConnectError::NotAServer(_) => ErrorCode::ServerIncompatible,
            ConnectError::NotSaved(_) => ErrorCode::StoreUnavailable,
        };
        Self::new(code, error.to_string())
    }
}

impl From<SwitchError> for IpcError {
    fn from(error: SwitchError) -> Self {
        let code = match error {
            SwitchError::NotConnected => ErrorCode::InvalidRequest,
            SwitchError::NotSaved(_) => ErrorCode::StoreUnavailable,
        };
        Self::new(code, error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use choreography::{ChoreographyError, Timestamp};
    use serde_json::json;

    use super::*;

    fn code_of(error: impl Into<IpcError>) -> ErrorCode {
        error.into().code
    }

    #[test]
    fn serializes_as_a_camel_case_code_and_a_message() {
        let error = IpcError::new(ErrorCode::InvalidUrl, "the video address is empty");
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({ "code": "invalidUrl", "message": "the video address is empty" })
        );
    }

    #[test]
    fn lists_every_code_once() {
        let mut codes: Vec<_> = ErrorCode::ALL
            .iter()
            .map(|code| format!("{code:?}"))
            .collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), ErrorCode::ALL.len());
    }

    #[test]
    fn rejects_an_unknown_code_or_extra_fields() {
        assert!(
            serde_json::from_value::<IpcError>(json!({ "code": "oops", "message": "" })).is_err()
        );
        assert!(
            serde_json::from_value::<IpcError>(
                json!({ "code": "busy", "message": "", "extra": 1 })
            )
            .is_err()
        );
    }

    #[test]
    fn names_the_command_that_is_not_implemented() {
        let error = IpcError::not_implemented("start_round");
        assert_eq!(error.code, ErrorCode::NotImplemented);
        assert_eq!(
            error.to_string(),
            "the `start_round` command is not implemented yet"
        );
    }

    #[test]
    fn reports_an_invalid_timestamp_as_an_invalid_request() {
        let error = IpcError::invalid_timestamp(TimelineError::InvalidTimestamp(-1.0));
        assert_eq!(error.code, ErrorCode::InvalidRequest);
        assert!(error.message.contains("-1"));
    }

    #[test]
    fn maps_url_errors_to_invalid_url() {
        assert_eq!(code_of(VideoUrlError::Empty), ErrorCode::InvalidUrl);
        assert_eq!(
            code_of(VideoUrlError::UnsupportedScheme),
            ErrorCode::InvalidUrl
        );
    }

    #[test]
    fn maps_each_video_source_error() {
        let cases = [
            (VideoSourceError::Unsupported, ErrorCode::VideoUnsupported),
            (
                VideoSourceError::Unavailable("private".into()),
                ErrorCode::VideoUnavailable,
            ),
            (
                VideoSourceError::Network("offline".into()),
                ErrorCode::Network,
            ),
            (
                VideoSourceError::Refused("HTTP Error 403: Forbidden".into()),
                ErrorCode::DownloadRefused,
            ),
            (VideoSourceError::ToolMissing, ErrorCode::ToolMissing),
            (VideoSourceError::Cancelled, ErrorCode::Cancelled),
            (
                VideoSourceError::Failed("?".into()),
                ErrorCode::DownloadFailed,
            ),
        ];
        for (error, code) in cases {
            assert_eq!(code_of(error), code);
        }
    }

    #[test]
    fn keeps_the_explanation_of_the_domain_error() {
        let error = IpcError::from(VideoSourceError::Unavailable("video removed".into()));
        assert_eq!(error.message, "the video is not available: video removed");
    }

    #[test]
    fn maps_each_extraction_error_through_its_cause() {
        let cases = [
            (ExtractionError::EmptyVideo, ErrorCode::VideoUnreadable),
            (ExtractionError::NoDancerFound, ErrorCode::NoDancerFound),
            (
                ExtractionError::Decoder(FrameDecoderError::ToolMissing),
                ErrorCode::ToolMissing,
            ),
            (
                ExtractionError::Decoder(FrameDecoderError::Unreadable("x".into())),
                ErrorCode::VideoUnreadable,
            ),
            (
                ExtractionError::Decoder(FrameDecoderError::Failed("x".into())),
                ErrorCode::ExtractionFailed,
            ),
            (
                ExtractionError::Decoder(FrameDecoderError::Cancelled),
                ErrorCode::Cancelled,
            ),
            (
                ExtractionError::Estimator(PoseEstimatorError::ModelUnavailable("x".into())),
                ErrorCode::PoseModelUnavailable,
            ),
            (
                ExtractionError::Estimator(PoseEstimatorError::Failed("x".into())),
                ErrorCode::PoseEstimationFailed,
            ),
            (
                ExtractionError::InconsistentFrames(ChoreographyError::NoPose),
                ErrorCode::ExtractionFailed,
            ),
            (ExtractionError::Cancelled, ErrorCode::Cancelled),
            (
                ExtractionError::InvalidCast(CastError::NoCandidate),
                ErrorCode::ExtractionFailed,
            ),
        ];
        for (error, code) in cases {
            assert_eq!(code_of(error), code);
        }
    }

    #[test]
    fn maps_an_unknown_candidate_to_an_invalid_request() {
        use choreography::TrackId;
        assert_eq!(
            code_of(CastError::UnknownCandidate(TrackId::new(3))),
            ErrorCode::InvalidRequest
        );
        assert_eq!(code_of(CastError::NoCandidate), ErrorCode::Internal);
    }

    #[test]
    fn maps_every_choreography_store_failure_to_store_unavailable() {
        for failure in [
            ChoreographyStoreError::Unavailable("access denied".into()),
            ChoreographyStoreError::Corrupted("bad json".into()),
            ChoreographyStoreError::UnsupportedVersion(9),
        ] {
            let error = IpcError::from(failure.clone());
            assert_eq!(error.code, ErrorCode::StoreUnavailable);
            assert_eq!(error.message, failure.to_string());
        }
    }

    #[test]
    fn maps_a_trim_error_to_invalid_trim() {
        let error = DanceTrimError::EndNotAfterStart {
            start: Timestamp::from_millis(2_000),
            end: Timestamp::from_millis(1_000),
        };
        assert_eq!(code_of(error), ErrorCode::InvalidTrim);
    }

    #[test]
    fn maps_round_errors() {
        assert_eq!(
            code_of(RoundError::NoDanceSegment),
            ErrorCode::NoDanceSegment
        );
        let mismatch = RoundError::SegmentsOfAnotherVideo {
            segments: Duration::from_secs(1),
            choreography: Duration::from_secs(2),
        };
        assert_eq!(code_of(mismatch), ErrorCode::Internal);
        let parts = RoundError::PartsOfAnotherVideo {
            first: Duration::from_secs(1),
            other: Duration::from_secs(2),
        };
        assert_eq!(code_of(parts), ErrorCode::Internal);
        let trim = RoundError::Trim(DanceTrimError::EndNotAfterStart {
            start: Timestamp::from_millis(2_000),
            end: Timestamp::from_millis(1_000),
        });
        assert_eq!(code_of(trim), ErrorCode::InvalidTrim);
    }

    #[test]
    fn maps_a_player_count_error_to_invalid_settings() {
        let error = IpcError::from(PlayerCountError(5));
        assert_eq!(error.code, ErrorCode::InvalidSettings);
        assert_eq!(error.message, "a round has from 1 to 4 players, got 5");
    }

    #[test]
    fn maps_a_bib_colour_error_to_invalid_settings() {
        let error = IpcError::from(BibError::Repeated(session::BibColour::Blue));
        assert_eq!(error.code, ErrorCode::InvalidSettings);
        assert_eq!(
            error.message,
            "each player needs a bib colour of their own, blue is given twice"
        );
    }

    #[test]
    fn maps_each_camera_error() {
        let cases = [
            (CameraError::NotFound, ErrorCode::CameraNotFound),
            (
                CameraError::Unavailable("in use".into()),
                ErrorCode::CameraUnavailable,
            ),
            (CameraError::Disconnected, ErrorCode::CameraFailed),
            (CameraError::Stalled, ErrorCode::CameraFailed),
            (CameraError::Failed("?".into()), ErrorCode::CameraFailed),
        ];
        for (error, code) in cases {
            assert_eq!(code_of(error), code);
        }
    }

    #[test]
    fn maps_a_live_failure_through_its_cause() {
        assert_eq!(
            code_of(LiveError::Camera(CameraError::Disconnected)),
            ErrorCode::CameraFailed
        );
        assert_eq!(
            code_of(LiveError::Estimator(PoseEstimatorError::Failed("x".into()))),
            ErrorCode::PoseEstimationFailed
        );
        assert_eq!(
            code_of(LiveError::Estimator(PoseEstimatorError::ModelUnavailable(
                "x".into()
            ))),
            ErrorCode::PoseModelUnavailable
        );
    }

    #[test]
    fn names_the_engine_errors_by_their_codes() {
        assert_eq!(IpcError::busy().code, ErrorCode::Busy);
        assert_eq!(IpcError::cancelled().code, ErrorCode::Cancelled);
        assert_eq!(IpcError::no_choreography().code, ErrorCode::NoChoreography);
        let internal = IpcError::internal("the round thread panicked");
        assert_eq!(internal.code, ErrorCode::Internal);
        assert_eq!(internal.message, "the round thread panicked");
    }

    #[test]
    fn maps_a_pasted_text_that_is_no_invitation_to_invalid_invitation() {
        for text in [
            "",
            "https://example.org/",
            "ftp://example.org/#BCM0",
            "hello",
        ] {
            let error = sharing::ServerInvitation::parse(text).unwrap_err();
            assert_eq!(code_of(error), ErrorCode::InvalidInvitation, "{text}");
        }
    }

    #[test]
    fn maps_each_failure_to_connect_to_its_own_code() {
        let cases = [
            (
                ConnectError::Unreachable("timed out".into()),
                ErrorCode::Network,
            ),
            (ConnectError::KeyRefused, ErrorCode::AccessKeyRefused),
            (
                ConnectError::NotAServer("404".into()),
                ErrorCode::ServerIncompatible,
            ),
            (
                ConnectError::NotSaved(std::io::Error::other("disk full")),
                ErrorCode::StoreUnavailable,
            ),
        ];
        for (error, code) in cases {
            assert_eq!(code_of(error), code);
        }
    }

    #[test]
    fn maps_a_sharing_switch_without_a_server_to_an_invalid_request() {
        assert_eq!(
            code_of(SwitchError::NotConnected),
            ErrorCode::InvalidRequest
        );
        assert_eq!(
            code_of(SwitchError::NotSaved(std::io::Error::other("read-only"))),
            ErrorCode::StoreUnavailable
        );
    }

    #[test]
    fn writes_the_new_codes_in_camel_case() {
        for (code, wire) in [
            (ErrorCode::InvalidInvitation, "invalidInvitation"),
            (ErrorCode::AccessKeyRefused, "accessKeyRefused"),
            (ErrorCode::ServerIncompatible, "serverIncompatible"),
        ] {
            assert_eq!(serde_json::to_value(code).unwrap(), json!(wire));
        }
    }
}
