//! What the UI sends with its commands, and how it becomes domain values.
//!
//! Requests are validated here, on the engine side: the UI may send anything. Every optional
//! field may be left out, and unknown fields are rejected, so that a misspelt field fails
//! loudly instead of being ignored.

use core::time::Duration;

use choreography::{
    DanceTrim, DancerLineup, MoveLength, ReferenceMirroring, Timestamp, TrackId, VideoSourceId,
    VideoUrl,
};
use scoring::{LagTolerance, MoveJudge};
use serde::{Deserialize, Serialize};
use session::{BibColour, BibColours, CountdownDuration, PlayerCount, PlayerSlots, RoundSettings};

use super::{ErrorCode, IpcError};

/// `prepare_choreography`: the video URL the teacher pasted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PrepareChoreographyRequest {
    /// The video URL, as the teacher pasted it.
    pub url: String,
}

impl PrepareChoreographyRequest {
    /// The video URL.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidUrl`] when the URL is not a valid http or https address.
    pub fn video_url(&self) -> Result<VideoUrl, IpcError> {
        Ok(VideoUrl::parse(&self.url)?)
    }
}

/// `select_reference_dancer`: the candidate the teacher chose as the reference dancer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SelectReferenceDancerRequest {
    /// The track id of a candidate of the prepared choreography.
    pub track_id: u32,
}

impl SelectReferenceDancerRequest {
    /// The track id of the chosen candidate.
    #[must_use]
    pub const fn track_id(self) -> TrackId {
        TrackId::new(self.track_id)
    }
}

/// `select_reference_mirroring`: how the teacher wants the players to copy the reference dancer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SelectReferenceMirroringRequest {
    /// The reference mirroring of the prepared choreography from now on.
    pub mirroring: MirroringDto,
}

impl SelectReferenceMirroringRequest {
    /// The chosen reference mirroring.
    #[must_use]
    pub fn reference_mirroring(self) -> ReferenceMirroring {
        self.mirroring.into()
    }
}

/// `delete_choreography`: the library entry the teacher deletes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteChoreographyRequest {
    /// The video source id of a library entry.
    pub video_source_id: String,
}

impl DeleteChoreographyRequest {
    /// The video source id of the entry to delete.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidRequest`] when the text is not a video source id.
    pub fn video_source_id(&self) -> Result<VideoSourceId, IpcError> {
        VideoSourceId::parse(&self.video_source_id)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))
    }
}

/// `reanalyse_choreography`: the library entry the teacher wants analysed again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReanalyseChoreographyRequest {
    /// The video source id of a library entry.
    pub video_source_id: String,
}

impl ReanalyseChoreographyRequest {
    /// The video source id of the entry to analyse again.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidRequest`] when the text is not a video source id.
    pub fn video_source_id(&self) -> Result<VideoSourceId, IpcError> {
        VideoSourceId::parse(&self.video_source_id)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))
    }
}

/// `load_video_thumbnail`: the library entry whose video thumbnail the UI shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LoadVideoThumbnailRequest {
    /// The video source id of a library entry.
    pub video_source_id: String,
}

impl LoadVideoThumbnailRequest {
    /// The video source id of the entry.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidRequest`] when the text is not a video source id.
    pub fn video_source_id(&self) -> Result<VideoSourceId, IpcError> {
        VideoSourceId::parse(&self.video_source_id)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))
    }
}

/// `load_candidate_snapshot`: the candidate of the prepared choreography whose candidate
/// snapshot the ready screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LoadCandidateSnapshotRequest {
    /// The video source id of the prepared choreography, so that a late request for another
    /// video gets no snapshot.
    pub video_source_id: String,
    /// The track id of a candidate of the prepared choreography.
    pub track_id: u32,
}

impl LoadCandidateSnapshotRequest {
    /// The video source id of the prepared choreography the request is for.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidRequest`] when the text is not a video source id.
    pub fn video_source_id(&self) -> Result<VideoSourceId, IpcError> {
        VideoSourceId::parse(&self.video_source_id)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))
    }

    /// The track id of the candidate.
    #[must_use]
    pub const fn track_id(&self) -> TrackId {
        TrackId::new(self.track_id)
    }
}

/// `join_candidates`: the candidates of the prepared choreography that the teacher says are
/// one person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JoinCandidatesRequest {
    /// The video source id of the prepared choreography, so that a late request for another
    /// video changes nothing.
    pub video_source_id: String,
    /// The track ids of two candidates or more of the prepared choreography.
    pub track_ids: Vec<u32>,
}

impl JoinCandidatesRequest {
    /// The video source id of the prepared choreography the request is for.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidRequest`] when the text is not a video source id.
    pub fn video_source_id(&self) -> Result<VideoSourceId, IpcError> {
        VideoSourceId::parse(&self.video_source_id)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))
    }

    /// The track ids of the candidates to join.
    #[must_use]
    pub fn track_ids(&self) -> Vec<TrackId> {
        self.track_ids.iter().copied().map(TrackId::new).collect()
    }
}

/// `separate_candidate`: the joined candidate of the prepared choreography that the teacher
/// separates again into its parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SeparateCandidateRequest {
    /// The video source id of the prepared choreography, so that a late request for another
    /// video changes nothing.
    pub video_source_id: String,
    /// The track id of a joined candidate of the prepared choreography.
    pub track_id: u32,
}

impl SeparateCandidateRequest {
    /// The video source id of the prepared choreography the request is for.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidRequest`] when the text is not a video source id.
    pub fn video_source_id(&self) -> Result<VideoSourceId, IpcError> {
        VideoSourceId::parse(&self.video_source_id)
            .map_err(|error| IpcError::new(ErrorCode::InvalidRequest, error.to_string()))
    }

    /// The track id of the joined candidate.
    #[must_use]
    pub const fn track_id(&self) -> TrackId {
        TrackId::new(self.track_id)
    }
}

/// The dance trim the teacher set, in seconds from the start of the video. Both ends are
/// optional.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DanceTrimRequest {
    /// Where dancing begins, if the teacher set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_secs: Option<f64>,
    /// Where dancing ends, if the teacher set it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_secs: Option<f64>,
}

impl DanceTrimRequest {
    /// The dance trim. Whether it fits the video is checked when it is applied to the dance
    /// segments.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidTrim`] when an end is negative or not a finite number, or
    /// the end does not come after the start.
    pub fn to_trim(self) -> Result<DanceTrim, IpcError> {
        let timestamp = |seconds: Option<f64>| {
            seconds
                .map(Timestamp::from_secs_f64)
                .transpose()
                .map_err(|error| IpcError::new(ErrorCode::InvalidTrim, error.to_string()))
        };
        Ok(DanceTrim::new(
            timestamp(self.start_secs)?,
            timestamp(self.end_secs)?,
        )?)
    }
}

/// Whether the players copy the reference dancer as they are or like a mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MirroringDto {
    /// The reference is compared as it is.
    AsIs,
    /// The reference is mirrored before comparing.
    Mirrored,
}

impl From<MirroringDto> for ReferenceMirroring {
    fn from(mirroring: MirroringDto) -> Self {
        match mirroring {
            MirroringDto::AsIs => Self::AsIs,
            MirroringDto::Mirrored => Self::Mirrored,
        }
    }
}

impl From<ReferenceMirroring> for MirroringDto {
    fn from(mirroring: ReferenceMirroring) -> Self {
        match mirroring {
            ReferenceMirroring::AsIs => Self::AsIs,
            ReferenceMirroring::Mirrored => Self::Mirrored,
        }
    }
}

/// The colour of a player's PE bib.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BibColourDto {
    /// A red bib.
    Red,
    /// An orange bib.
    Orange,
    /// A yellow bib.
    Yellow,
    /// A green bib.
    Green,
    /// A blue bib.
    Blue,
}

impl From<BibColourDto> for BibColour {
    fn from(colour: BibColourDto) -> Self {
        match colour {
            BibColourDto::Red => Self::Red,
            BibColourDto::Orange => Self::Orange,
            BibColourDto::Yellow => Self::Yellow,
            BibColourDto::Green => Self::Green,
            BibColourDto::Blue => Self::Blue,
        }
    }
}

impl From<BibColour> for BibColourDto {
    fn from(colour: BibColour) -> Self {
        match colour {
            BibColour::Red => Self::Red,
            BibColour::Orange => Self::Orange,
            BibColour::Yellow => Self::Yellow,
            BibColour::Green => Self::Green,
            BibColour::Blue => Self::Blue,
        }
    }
}

impl BibColourDto {
    /// The bib colour of each player of `slots`, from player 1, or `None` when they are
    /// identified by zone.
    #[must_use]
    pub fn of(slots: &PlayerSlots) -> Option<Vec<Self>> {
        slots
            .bib_colours()
            .map(|bibs| bibs.iter().map(|(_, colour)| colour.into()).collect())
    }
}

/// The round settings the teacher changed. A field left out keeps the engine's default.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoundSettingsRequest {
    /// The countdown duration, from 0 to 10 s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub countdown_secs: Option<f64>,
    /// The move length, from 0.1 to 5 s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_length_secs: Option<f64>,
    /// The lag tolerance, from 0 to 2 s.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lag_tolerance_secs: Option<f64>,
}

impl RoundSettingsRequest {
    /// `base` with the settings of this request applied over it.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidSettings`] when a setting is negative, not a finite number
    /// or out of its range.
    pub fn apply_to(self, base: RoundSettings) -> Result<RoundSettings, IpcError> {
        let mut settings = base;
        if let Some(seconds) = self.countdown_secs {
            let countdown = CountdownDuration::new(duration("countdown", seconds)?)
                .map_err(invalid_settings)?;
            settings = settings.with_countdown(countdown);
        }
        if let Some(seconds) = self.move_length_secs {
            let move_length =
                MoveLength::new(duration("move length", seconds)?).map_err(invalid_settings)?;
            settings = settings.with_move_length(move_length);
        }
        if let Some(seconds) = self.lag_tolerance_secs {
            let lag_tolerance =
                LagTolerance::new(duration("lag tolerance", seconds)?).map_err(invalid_settings)?;
            let judge = MoveJudge::new(lag_tolerance, settings.judge().thresholds());
            settings = settings.with_judge(judge);
        }
        Ok(settings)
    }
}

/// A duration of `seconds`, for the setting called `name`.
fn duration(name: &str, seconds: f64) -> Result<Duration, IpcError> {
    Duration::try_from_secs_f64(seconds).map_err(|_| {
        IpcError::new(
            ErrorCode::InvalidSettings,
            format!("the {name} must be a finite, non-negative number of seconds, got {seconds}"),
        )
    })
}

fn invalid_settings(error: impl std::error::Error) -> IpcError {
    IpcError::new(ErrorCode::InvalidSettings, error.to_string())
}

/// `start_round`: the camera, the number of players and how they are identified, the dancer
/// each player follows, the dance trim and the round settings. Every field is optional.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StartRoundRequest {
    /// The index of the camera, from `list_cameras`. The first camera when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_index: Option<u32>,
    /// How many players dance, from 1 to 4, each in their own zone. One when left out, or as
    /// many as `bibs` when given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub players: Option<u8>,
    /// The bib colour of each player, from player 1, all different: the players are then
    /// identified by bib colour, with a zone fallback. By zone alone when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bibs: Option<Vec<BibColourDto>>,
    /// The track id of the candidate each player follows, from player 1, one per player: the
    /// dancer line-up. Every player follows the reference dancer when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dancers: Option<Vec<u32>>,
    /// The dance trim. Dance segment detection alone decides when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trim: Option<DanceTrimRequest>,
    /// The round settings that differ from the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<RoundSettingsRequest>,
}

impl StartRoundRequest {
    /// The camera to open: the first one unless the request names another.
    #[must_use]
    pub fn camera_index(&self) -> u32 {
        self.camera_index.unwrap_or(0)
    }

    /// How many players dance: one unless the request says otherwise.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidSettings`] when the request asks for no player or more
    /// than four.
    pub fn player_count(&self) -> Result<PlayerCount, IpcError> {
        Ok(self
            .players
            .map_or(Ok(PlayerCount::ONE), PlayerCount::new)?)
    }

    /// The player slots: by bib colour when the request gives bib colours, otherwise by zone,
    /// for [`StartRoundRequest::player_count`] players.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidSettings`] when the number of players is out of range,
    /// when two players are given the same bib colour, or when `players` and the number of
    /// bib colours differ.
    pub fn player_slots(&self) -> Result<PlayerSlots, IpcError> {
        let Some(bibs) = &self.bibs else {
            return Ok(PlayerSlots::Zones(self.player_count()?));
        };
        let colours: Vec<BibColour> = bibs.iter().map(|&colour| colour.into()).collect();
        let bibs = BibColours::new(&colours)?;
        match self.players {
            Some(players) if players != bibs.players().get() => Err(IpcError::new(
                ErrorCode::InvalidSettings,
                format!(
                    "{players} players need {players} bib colours, got {}",
                    colours.len()
                ),
            )),
            _ => Ok(PlayerSlots::Bibs(bibs)),
        }
    }

    /// The dancer line-up of `players`: the request's dancers, or none, every player following
    /// the reference dancer, when it gives none. Whether each one is a candidate is for the cast
    /// to tell.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidSettings`] when the number of dancers is not the number of
    /// players.
    pub fn dancer_lineup(&self, players: PlayerCount) -> Result<Option<DancerLineup>, IpcError> {
        let Some(dancers) = &self.dancers else {
            return Ok(None);
        };
        if dancers.len() != usize::from(players.get()) {
            return Err(IpcError::new(
                ErrorCode::InvalidSettings,
                format!(
                    "{} players need {} dancers, got {}",
                    players.get(),
                    players.get(),
                    dancers.len()
                ),
            ));
        }
        DancerLineup::new(dancers.iter().copied().map(TrackId::new).collect())
            .map(Some)
            .map_err(invalid_settings)
    }

    /// The dance trim: none unless the request sets one.
    ///
    /// # Errors
    ///
    /// As [`DanceTrimRequest::to_trim`].
    pub fn dance_trim(&self) -> Result<DanceTrim, IpcError> {
        self.trim
            .map_or(Ok(DanceTrim::NONE), DanceTrimRequest::to_trim)
    }

    /// The round settings: `base` with the request's settings applied over it.
    ///
    /// # Errors
    ///
    /// As [`RoundSettingsRequest::apply_to`].
    pub fn round_settings(&self, base: RoundSettings) -> Result<RoundSettings, IpcError> {
        self.settings.unwrap_or_default().apply_to(base)
    }
}

/// `report_playback`: what the `<video>` element just did, with its playback time.
///
/// On the wire: `{ "type": "timeUpdate", "positionSecs": 12.5 }`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PlaybackReport {
    /// The video started or resumed playing (the `playing` event).
    Playing {
        /// The playback time, in seconds.
        position_secs: f64,
    },
    /// The video paused (the `pause` event).
    Paused {
        /// The playback time, in seconds.
        position_secs: f64,
    },
    /// The teacher jumped to another time (the `seeked` event).
    Seeked {
        /// The playback time after the jump, in seconds.
        position_secs: f64,
    },
    /// The video is playing and reached this time (the `timeupdate` event while playing).
    TimeUpdate {
        /// The playback time, in seconds.
        position_secs: f64,
    },
    /// The video reached its end (the `ended` event).
    Ended {
        /// The playback time, in seconds.
        position_secs: f64,
    },
}

impl PlaybackReport {
    /// The playback time of the report.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidRequest`] when the position is negative or not a finite
    /// number.
    pub fn position(self) -> Result<Timestamp, IpcError> {
        let (Self::Playing { position_secs }
        | Self::Paused { position_secs }
        | Self::Seeked { position_secs }
        | Self::TimeUpdate { position_secs }
        | Self::Ended { position_secs }) = self;
        Timestamp::from_secs_f64(position_secs).map_err(IpcError::invalid_timestamp)
    }
}

#[cfg(test)]
mod tests {
    use body::Confidence;
    use scoring::PoseComparison;
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_the_video_source_id_of_an_entry_to_delete() {
        let request: DeleteChoreographyRequest =
            serde_json::from_value(json!({ "videoSourceId": "youtube:abcdefghijk" })).unwrap();
        assert_eq!(
            request.video_source_id().unwrap().as_str(),
            "youtube:abcdefghijk"
        );
    }

    #[test]
    fn rejects_an_entry_to_delete_that_is_no_video_source_id() {
        for text in ["", "abcdefghijk", "youtube:short", "url:file:///C:/v.mp4"] {
            let request = DeleteChoreographyRequest {
                video_source_id: text.into(),
            };
            assert_eq!(
                request.video_source_id().unwrap_err().code,
                ErrorCode::InvalidRequest,
                "{text}"
            );
        }
        assert!(
            serde_json::from_value::<DeleteChoreographyRequest>(json!({ "url": "x" })).is_err()
        );
        assert!(serde_json::from_value::<DeleteChoreographyRequest>(json!({})).is_err());
    }

    #[test]
    fn reads_the_video_source_id_of_an_entry_to_analyse_again() {
        let request: ReanalyseChoreographyRequest =
            serde_json::from_value(json!({ "videoSourceId": "youtube:abcdefghijk" })).unwrap();
        assert_eq!(
            request.video_source_id().unwrap().as_str(),
            "youtube:abcdefghijk"
        );
    }

    #[test]
    fn rejects_an_entry_to_analyse_again_that_is_no_video_source_id() {
        for text in ["", "abcdefghijk", "youtube:short", "url:file:///C:/v.mp4"] {
            let request = ReanalyseChoreographyRequest {
                video_source_id: text.into(),
            };
            assert_eq!(
                request.video_source_id().unwrap_err().code,
                ErrorCode::InvalidRequest,
                "{text}"
            );
        }
        assert!(serde_json::from_value::<ReanalyseChoreographyRequest>(json!({})).is_err());
        assert!(
            serde_json::from_value::<ReanalyseChoreographyRequest>(
                json!({ "videoSourceId": "youtube:abcdefghijk", "url": "x" })
            )
            .is_err()
        );
    }

    #[test]
    fn reads_the_video_source_id_of_an_entry_whose_thumbnail_is_shown() {
        let request: LoadVideoThumbnailRequest =
            serde_json::from_value(json!({ "videoSourceId": "url:https://example.org/a.mp4" }))
                .unwrap();
        assert_eq!(
            request.video_source_id().unwrap().as_str(),
            "url:https://example.org/a.mp4"
        );
    }

    #[test]
    fn rejects_a_thumbnail_request_that_is_no_video_source_id() {
        for text in ["", "youtube:short", "url:file:///C:/v.mp4"] {
            let request = LoadVideoThumbnailRequest {
                video_source_id: text.into(),
            };
            assert_eq!(
                request.video_source_id().unwrap_err().code,
                ErrorCode::InvalidRequest,
                "{text}"
            );
        }
        assert!(
            serde_json::from_value::<LoadVideoThumbnailRequest>(
                json!({ "videoSourceId": "youtube:abcdefghijk", "size": 2 })
            )
            .is_err()
        );
    }

    #[test]
    fn reads_the_candidate_whose_snapshot_is_shown() {
        let request: LoadCandidateSnapshotRequest =
            serde_json::from_value(json!({ "videoSourceId": "youtube:abcdefghijk", "trackId": 4 }))
                .unwrap();
        assert_eq!(
            request.video_source_id().unwrap().as_str(),
            "youtube:abcdefghijk"
        );
        assert_eq!(request.track_id(), TrackId::new(4));
    }

    #[test]
    fn rejects_a_snapshot_request_that_is_incomplete_or_names_no_video_source() {
        let request = LoadCandidateSnapshotRequest {
            video_source_id: "youtube:short".into(),
            track_id: 1,
        };
        assert_eq!(
            request.video_source_id().unwrap_err().code,
            ErrorCode::InvalidRequest
        );
        for body in [
            json!({ "videoSourceId": "youtube:abcdefghijk" }),
            json!({ "trackId": 1 }),
            json!({ "videoSourceId": "youtube:abcdefghijk", "trackId": -1 }),
            json!({ "videoSourceId": "youtube:abcdefghijk", "trackId": 1, "path": "C:/v.mp4" }),
        ] {
            assert!(
                serde_json::from_value::<LoadCandidateSnapshotRequest>(body.clone()).is_err(),
                "{body}"
            );
        }
    }

    fn base_settings() -> RoundSettings {
        RoundSettings::new(PoseComparison::new(Confidence::new(0.3).unwrap()))
    }

    fn secs(seconds: f64) -> Timestamp {
        Timestamp::from_secs_f64(seconds).unwrap()
    }

    #[test]
    fn parses_a_pasted_video_url() {
        let request: PrepareChoreographyRequest =
            serde_json::from_value(json!({ "url": "https://youtu.be/abc" })).unwrap();
        assert_eq!(
            request.video_url().unwrap().as_str(),
            "https://youtu.be/abc"
        );
    }

    #[test]
    fn rejects_an_invalid_video_url() {
        let request = PrepareChoreographyRequest { url: "  ".into() };
        assert_eq!(request.video_url().unwrap_err().code, ErrorCode::InvalidUrl);
    }

    #[test]
    fn rejects_a_misspelt_field() {
        let error = serde_json::from_value::<PrepareChoreographyRequest>(json!({ "URL": "x" }));
        assert!(error.is_err());
        let error = serde_json::from_value::<StartRoundRequest>(json!({ "camera_index": 1 }));
        assert!(error.is_err());
    }

    #[test]
    fn builds_a_trim_with_both_ends() {
        let trim = DanceTrimRequest {
            start_secs: Some(5.0),
            end_secs: Some(60.5),
        }
        .to_trim()
        .unwrap();
        assert_eq!(trim.start(), Some(secs(5.0)));
        assert_eq!(trim.end(), Some(secs(60.5)));
    }

    #[test]
    fn builds_an_open_trim_from_missing_ends() {
        let request: DanceTrimRequest = serde_json::from_value(json!({})).unwrap();
        assert_eq!(request.to_trim().unwrap(), DanceTrim::NONE);
        let request: DanceTrimRequest = serde_json::from_value(json!({ "endSecs": 3 })).unwrap();
        assert_eq!(request.to_trim().unwrap().end(), Some(secs(3.0)));
    }

    #[test]
    fn rejects_a_trim_that_ends_before_it_starts_or_is_negative() {
        let backwards = DanceTrimRequest {
            start_secs: Some(10.0),
            end_secs: Some(10.0),
        };
        assert_eq!(
            backwards.to_trim().unwrap_err().code,
            ErrorCode::InvalidTrim
        );
        for bad in [-1.0, f64::NAN, f64::INFINITY] {
            let request = DanceTrimRequest {
                start_secs: Some(bad),
                end_secs: None,
            };
            assert_eq!(request.to_trim().unwrap_err().code, ErrorCode::InvalidTrim);
        }
    }

    #[test]
    fn keeps_the_defaults_when_no_setting_is_sent() {
        let settings = RoundSettingsRequest::default()
            .apply_to(base_settings())
            .unwrap();
        assert_eq!(settings, base_settings());
    }

    #[test]
    fn applies_every_setting_sent() {
        let request = RoundSettingsRequest {
            countdown_secs: Some(5.0),
            move_length_secs: Some(0.5),
            lag_tolerance_secs: Some(0.25),
        };
        let settings = request.apply_to(base_settings()).unwrap();
        assert_eq!(settings.countdown().duration(), Duration::from_secs(5));
        assert_eq!(
            settings.move_length().duration(),
            Duration::from_millis(500)
        );
        assert_eq!(
            settings.judge().lag_tolerance().duration(),
            Duration::from_millis(250)
        );
        assert_eq!(
            settings.judge().thresholds(),
            base_settings().judge().thresholds()
        );
        assert_eq!(settings.mirroring(), base_settings().mirroring());
    }

    #[test]
    fn accepts_the_limits_of_each_setting() {
        let request = RoundSettingsRequest {
            countdown_secs: Some(0.0),
            move_length_secs: Some(5.0),
            lag_tolerance_secs: Some(2.0),
        };
        let settings = request.apply_to(base_settings()).unwrap();
        assert_eq!(settings.countdown(), CountdownDuration::NONE);
        assert_eq!(settings.judge().lag_tolerance(), LagTolerance::MAX);
    }

    #[test]
    fn rejects_settings_out_of_range() {
        let cases = [
            RoundSettingsRequest {
                countdown_secs: Some(10.5),
                ..RoundSettingsRequest::default()
            },
            RoundSettingsRequest {
                move_length_secs: Some(0.0),
                ..RoundSettingsRequest::default()
            },
            RoundSettingsRequest {
                lag_tolerance_secs: Some(2.5),
                ..RoundSettingsRequest::default()
            },
            RoundSettingsRequest {
                countdown_secs: Some(-1.0),
                ..RoundSettingsRequest::default()
            },
            RoundSettingsRequest {
                lag_tolerance_secs: Some(f64::NAN),
                ..RoundSettingsRequest::default()
            },
        ];
        for request in cases {
            let error = request.apply_to(base_settings()).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidSettings, "{request:?}");
        }
    }

    #[test]
    fn maps_mirroring_both_ways() {
        for mirroring in ReferenceMirroring::ALL {
            assert_eq!(
                ReferenceMirroring::from(MirroringDto::from(mirroring)),
                mirroring
            );
        }
        assert_eq!(
            serde_json::to_value(MirroringDto::AsIs).unwrap(),
            json!("asIs")
        );
        assert_eq!(
            serde_json::to_value(MirroringDto::Mirrored).unwrap(),
            json!("mirrored")
        );
    }

    #[test]
    fn reads_the_reference_mirroring_the_teacher_chose() {
        for (wire, mirroring) in [
            ("asIs", ReferenceMirroring::AsIs),
            ("mirrored", ReferenceMirroring::Mirrored),
        ] {
            let request: SelectReferenceMirroringRequest =
                serde_json::from_value(json!({ "mirroring": wire })).unwrap();
            assert_eq!(request.reference_mirroring(), mirroring);
        }
    }

    #[test]
    fn rejects_an_unknown_or_missing_reference_mirroring() {
        for value in [
            json!({}),
            json!({ "mirroring": "sideways" }),
            json!({ "mirroring": "as_is" }),
            json!({ "mirroring": true }),
            json!({ "mirroring": "mirrored", "extra": 1 }),
        ] {
            assert!(
                serde_json::from_value::<SelectReferenceMirroringRequest>(value.clone()).is_err(),
                "{value}"
            );
        }
    }

    #[test]
    fn no_longer_takes_the_mirroring_with_the_round_settings() {
        let request = serde_json::from_value::<StartRoundRequest>(json!({
            "settings": { "mirroring": "mirrored" }
        }));
        assert!(request.is_err(), "it belongs to the choreography now");
    }

    #[test]
    fn starts_a_round_with_defaults_from_an_empty_request() {
        let request: StartRoundRequest = serde_json::from_value(json!({})).unwrap();
        assert_eq!(request.camera_index(), 0);
        assert_eq!(request.player_count().unwrap(), PlayerCount::ONE);
        assert_eq!(request.dance_trim().unwrap(), DanceTrim::NONE);
        assert_eq!(
            request.round_settings(base_settings()).unwrap(),
            base_settings()
        );
    }

    #[test]
    fn starts_a_round_with_everything_set() {
        let request: StartRoundRequest = serde_json::from_value(json!({
            "cameraIndex": 1,
            "players": 4,
            "trim": { "startSecs": 2.0 },
            "settings": { "countdownSecs": 0 }
        }))
        .unwrap();
        assert_eq!(request.camera_index(), 1);
        assert_eq!(request.player_count().unwrap(), PlayerCount::MAX);
        assert_eq!(request.dance_trim().unwrap().start(), Some(secs(2.0)));
        let settings = request.round_settings(base_settings()).unwrap();
        assert_eq!(settings.countdown(), CountdownDuration::NONE);
    }

    #[test]
    fn lets_every_player_follow_the_reference_dancer_unless_given_dancers() {
        let request: StartRoundRequest = serde_json::from_value(json!({ "players": 2 })).unwrap();
        assert_eq!(
            request.dancer_lineup(PlayerCount::new(2).unwrap()),
            Ok(None)
        );
    }

    #[test]
    fn gives_each_player_the_dancer_of_the_request() {
        let request: StartRoundRequest = serde_json::from_value(json!({
            "players": 3,
            "dancers": [4, 1, 4]
        }))
        .unwrap();
        let lineup = request
            .dancer_lineup(request.player_count().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(
            lineup.dancers(),
            [TrackId::new(4), TrackId::new(1), TrackId::new(4)]
        );
    }

    #[test]
    fn rejects_a_number_of_dancers_other_than_the_players() {
        for (players, dancers) in [(2, json!([1])), (1, json!([1, 2])), (2, json!([]))] {
            let request: StartRoundRequest = serde_json::from_value(json!({
                "players": players,
                "dancers": dancers
            }))
            .unwrap();
            let error = request
                .dancer_lineup(request.player_count().unwrap())
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidSettings, "{dancers}");
        }
    }

    #[test]
    fn rejects_dancers_that_are_no_track_ids() {
        for dancers in [json!([-1]), json!([1.5]), json!("1"), json!([null])] {
            let request =
                serde_json::from_value::<StartRoundRequest>(json!({ "dancers": dancers }));
            assert!(request.is_err(), "{dancers}");
        }
    }

    #[test]
    fn accepts_one_to_four_players() {
        for players in 1..=4 {
            let request = StartRoundRequest {
                players: Some(players),
                ..StartRoundRequest::default()
            };
            assert_eq!(request.player_count().unwrap().get(), players);
        }
    }

    #[test]
    fn rejects_no_player_or_more_than_four_as_invalid_settings() {
        for players in [0, 5, 255] {
            let request = StartRoundRequest {
                players: Some(players),
                ..StartRoundRequest::default()
            };
            let error = request.player_count().unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidSettings, "{players}");
        }
    }

    #[test]
    fn rejects_a_number_of_players_that_is_not_a_small_whole_number() {
        for players in [json!(-1), json!(1.5), json!(300), json!("2")] {
            let request =
                serde_json::from_value::<StartRoundRequest>(json!({ "players": players }));
            assert!(request.is_err(), "{players}");
        }
    }

    #[test]
    fn identifies_players_by_zone_unless_given_bib_colours() {
        let request: StartRoundRequest = serde_json::from_value(json!({ "players": 3 })).unwrap();
        assert_eq!(
            request.player_slots().unwrap(),
            PlayerSlots::Zones(PlayerCount::new(3).unwrap())
        );
        assert_eq!(
            StartRoundRequest::default().player_slots().unwrap(),
            PlayerSlots::Zones(PlayerCount::ONE)
        );
    }

    #[test]
    fn identifies_players_by_bib_colour_when_given() {
        let request: StartRoundRequest = serde_json::from_value(json!({
            "players": 2,
            "bibs": ["yellow", "blue"]
        }))
        .unwrap();
        let slots = request.player_slots().unwrap();
        assert_eq!(
            slots,
            PlayerSlots::Bibs(BibColours::new(&[BibColour::Yellow, BibColour::Blue]).unwrap())
        );
        assert_eq!(
            BibColourDto::of(&slots),
            Some(vec![BibColourDto::Yellow, BibColourDto::Blue])
        );
        assert_eq!(BibColourDto::of(&PlayerSlots::default()), None);
    }

    #[test]
    fn counts_one_player_per_bib_colour_when_the_number_is_left_out() {
        let request: StartRoundRequest =
            serde_json::from_value(json!({ "bibs": ["red", "orange", "yellow", "green"] }))
                .unwrap();
        assert_eq!(request.player_slots().unwrap().players(), PlayerCount::MAX);
    }

    #[test]
    fn rejects_bib_colours_that_do_not_fit_the_players_as_invalid_settings() {
        for value in [
            json!({ "bibs": [] }),
            json!({ "bibs": ["red", "blue", "green", "yellow", "orange"] }),
            json!({ "bibs": ["red", "blue", "red"] }),
            json!({ "players": 3, "bibs": ["red", "blue"] }),
            json!({ "players": 0, "bibs": [] }),
        ] {
            let request: StartRoundRequest = serde_json::from_value(value.clone()).unwrap();
            let error = request.player_slots().unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidSettings, "{value}");
        }
    }

    #[test]
    fn explains_a_bib_colour_count_that_differs_from_the_players() {
        let request: StartRoundRequest =
            serde_json::from_value(json!({ "players": 3, "bibs": ["red", "blue"] })).unwrap();
        assert_eq!(
            request.player_slots().unwrap_err().message,
            "3 players need 3 bib colours, got 2"
        );
    }

    #[test]
    fn rejects_an_unknown_bib_colour_as_an_invalid_request() {
        for value in [
            json!({ "bibs": ["purple"] }),
            json!({ "bibs": "red" }),
            json!({ "bibs": ["Red"] }),
        ] {
            assert!(
                serde_json::from_value::<StartRoundRequest>(value.clone()).is_err(),
                "{value}"
            );
        }
    }

    #[test]
    fn converts_every_bib_colour_both_ways() {
        for colour in BibColour::ALL {
            assert_eq!(BibColour::from(BibColourDto::from(colour)), colour);
        }
        assert_eq!(
            serde_json::to_value(BibColourDto::Orange).unwrap(),
            json!("orange")
        );
    }

    #[test]
    fn reads_every_kind_of_playback_report() {
        let cases = [
            ("playing", PlaybackReport::Playing { position_secs: 1.5 }),
            ("paused", PlaybackReport::Paused { position_secs: 1.5 }),
            ("seeked", PlaybackReport::Seeked { position_secs: 1.5 }),
            (
                "timeUpdate",
                PlaybackReport::TimeUpdate { position_secs: 1.5 },
            ),
            ("ended", PlaybackReport::Ended { position_secs: 1.5 }),
        ];
        for (tag, expected) in cases {
            let report: PlaybackReport =
                serde_json::from_value(json!({ "type": tag, "positionSecs": 1.5 })).unwrap();
            assert_eq!(report, expected);
            assert_eq!(report.position().unwrap(), secs(1.5));
        }
    }

    #[test]
    fn accepts_a_report_at_the_very_start() {
        let report = PlaybackReport::Playing { position_secs: 0.0 };
        assert_eq!(report.position().unwrap(), Timestamp::ZERO);
    }

    #[test]
    fn rejects_a_report_with_an_invalid_position() {
        for position_secs in [-0.1, f64::NAN, f64::INFINITY] {
            let report = PlaybackReport::TimeUpdate { position_secs };
            assert_eq!(
                report.position().unwrap_err().code,
                ErrorCode::InvalidRequest
            );
        }
    }

    #[test]
    fn rejects_an_unknown_playback_report() {
        let report = serde_json::from_value::<PlaybackReport>(
            json!({ "type": "rewound", "positionSecs": 1 }),
        );
        assert!(report.is_err());
        let report = serde_json::from_value::<PlaybackReport>(json!({ "type": "playing" }));
        assert!(report.is_err());
    }
}
