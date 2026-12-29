//! The shared analysis document: what the colleagues' server keeps of one video, and what the
//! app sends and receives.
//!
//! Format 1, JSON compressed with gzip:
//!
//! ```json
//! {
//!   "analysis_format": 1,
//!   "key": "6f647b24…64 hexadecimal digits",
//!   "profile": {
//!     "cast_format": 2,
//!     "revision": 1,
//!     "sampling_fps": 10.0,
//!     "pose_model": { "name": "rtmpose-s", "sha256": "7673…d802" },
//!     "person_detector": { "name": "yolox-tiny", "sha256": "36e0…4cfc" }
//!   },
//!   "video_source": "youtube:cK-nxKOJUY8",
//!   "video_title": "Kids group dance",
//!   "cast": {
//!     "format_version": 2,
//!     "video_source": "youtube:cK-nxKOJUY8",
//!     "video": { "duration_ns": 180000000000, "native_frame_rate": 29.97 },
//!     "sampling_rate": 10.0,
//!     "timeline_ns": ["…"],
//!     "reference_dancer": 3,
//!     "candidates": ["…"],
//!     "joins": [{ "parts": ["…"], "automatic": true }],
//!     "camera_cuts": ["…"],
//!     "clothing": ["…"]
//!   }
//! }
//! ```
//!
//! `cast` is a cast file of the choreography store (see the parent module) without the fields
//! that are never shared: the teacher's (`reference_mirroring`, `dancer_lineup`, `kept_apart`,
//! `last_danced_at`, and joins that are not automatic), and `video_title` and `extracted_at`,
//! the title going in the envelope. A document holding any of them is refused, not cleaned:
//! only what the extraction found is ever shared. `reference_dancer` is the proposed candidate.
//!
//! A document is at most [`MAX_COMPRESSED_BYTES`] compressed and [`MAX_DOCUMENT_BYTES`] once
//! decompressed; it is decompressed as a stream with a cap, so that a decompression bomb is
//! cut short. Decoding checks it as a local file is checked, and more: the key is recomputed
//! from the profile and the video, the cast keeps every invariant, and the domain builds the
//! [`SharedAnalysis`] with the same guard as for a fresh extraction. The document holds pose
//! data, a title and a duration only: never a picture, a frame or sound.

use core::fmt;
use std::io::{Read, Write};

use choreography::{
    AnalysisKey, AnalysisProfile, ChoreographyStoreError, FrameRate, ModelIdentity, NotShareable,
    Sha256Digest, SharedAnalysis, SharedAnalysisError, VideoSourceId, VideoTitle,
};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use super::{
    CastFile, ClothingDto, FORMAT_VERSION, JoinDto, TrackDto, VideoDto, cast_file, cast_of,
};

/// The analysis format this adapter writes, and the only one it reads.
pub const ANALYSIS_FORMAT: u64 = 1;

/// The largest document, compressed: 16 MiB.
pub const MAX_COMPRESSED_BYTES: usize = 16 * 1024 * 1024;

/// The largest document, once decompressed: 64 MiB, about 50 minutes of a group of seven.
pub const MAX_DOCUMENT_BYTES: usize = 64 * 1024 * 1024;

/// Why a shared analysis document cannot be written or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisDocumentError {
    /// The compressed document is larger than [`MAX_COMPRESSED_BYTES`]. Holds its size.
    CompressedTooLarge(usize),
    /// The decompressed document is larger than [`MAX_DOCUMENT_BYTES`].
    DocumentTooLarge,
    /// The bytes are no gzip, or the text no JSON of the expected shape. Holds the explanation.
    Malformed(String),
    /// The document is of an analysis format this app does not know. Holds the format.
    UnsupportedFormat(u64),
    /// The cast is in a cast format this app does not know. Holds the format.
    UnsupportedCastFormat(u64),
    /// The key is not the analysis key of the profile and the video.
    KeyMismatch,
    /// The video is not a youtube.com video.
    NotShareable(NotShareable),
    /// The cast holds a choice of the teacher. Holds which.
    TeacherChoices(String),
    /// The video title is empty, or not written as a video title is (one line, trimmed, at most
    /// 200 characters).
    InvalidTitle,
    /// The cast breaks the cast's invariants or the limits of a shared analysis, or does not
    /// match the envelope. Holds the explanation.
    InvalidCast(String),
}

impl AnalysisDocumentError {
    /// The stable code of the failure, as the colleagues' server answers it in its problem
    /// details: `tooLarge` (413), `malformed` (400), and for a document that reads but is not
    /// valid (422) `unsupportedFormat`, `keyMismatch`, `notShareable`, `teacherChoices`,
    /// `invalidTitle` or `invalidCast`.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::CompressedTooLarge(_) | Self::DocumentTooLarge => "tooLarge",
            Self::Malformed(_) => "malformed",
            Self::UnsupportedFormat(_) | Self::UnsupportedCastFormat(_) => "unsupportedFormat",
            Self::KeyMismatch => "keyMismatch",
            Self::NotShareable(_) => "notShareable",
            Self::TeacherChoices(_) => "teacherChoices",
            Self::InvalidTitle => "invalidTitle",
            Self::InvalidCast(_) => "invalidCast",
        }
    }
}

impl fmt::Display for AnalysisDocumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CompressedTooLarge(size) => write!(
                f,
                "the analysis is {size} bytes compressed, more than {MAX_COMPRESSED_BYTES}"
            ),
            Self::DocumentTooLarge => write!(
                f,
                "the analysis is more than {MAX_DOCUMENT_BYTES} bytes once decompressed"
            ),
            Self::Malformed(detail) => write!(f, "the analysis is malformed: {detail}"),
            Self::UnsupportedFormat(format) => {
                write!(f, "the analysis format {format} is not known to this app")
            }
            Self::UnsupportedCastFormat(format) => {
                write!(f, "the cast format {format} is not known to this app")
            }
            Self::KeyMismatch => write!(f, "the key does not match the profile and the source"),
            Self::NotShareable(not_shareable) => not_shareable.fmt(f),
            Self::TeacherChoices(which) => {
                write!(f, "the analysis holds a choice of the teacher: {which}")
            }
            Self::InvalidTitle => write!(f, "the video title is not valid"),
            Self::InvalidCast(detail) => write!(f, "the cast is not valid: {detail}"),
        }
    }
}

impl std::error::Error for AnalysisDocumentError {}

/// The whole document.
#[derive(Debug, Serialize, Deserialize)]
struct AnalysisDocument {
    analysis_format: u64,
    key: String,
    profile: ProfileDto,
    video_source: String,
    video_title: String,
    cast: SharedCastFile,
}

/// Only the format, read first so that a document in another format gets a clear error.
#[derive(Debug, Deserialize)]
struct FormatOnly {
    analysis_format: u64,
}

/// The analysis profile.
#[derive(Debug, Serialize, Deserialize)]
struct ProfileDto {
    cast_format: u64,
    revision: u32,
    sampling_fps: f64,
    pose_model: ModelDto,
    person_detector: ModelDto,
}

/// A model identity.
#[derive(Debug, Serialize, Deserialize)]
struct ModelDto {
    name: String,
    sha256: String,
}

/// A cast file without the fields that are never shared. Those are read only to refuse the
/// document that holds them.
#[derive(Debug, Serialize, Deserialize)]
struct SharedCastFile {
    format_version: u64,
    video_source: String,
    video: VideoDto,
    sampling_rate: f64,
    timeline_ns: Vec<u128>,
    reference_dancer: u32,
    candidates: Vec<TrackDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    joins: Vec<JoinDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    camera_cuts: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    clothing: Vec<ClothingDto>,
    #[serde(default, skip_serializing)]
    reference_mirroring: Option<IgnoredAny>,
    #[serde(default, skip_serializing)]
    dancer_lineup: Option<IgnoredAny>,
    #[serde(default, skip_serializing)]
    kept_apart: Option<IgnoredAny>,
    #[serde(default, skip_serializing)]
    last_danced_at: Option<IgnoredAny>,
    #[serde(default, skip_serializing)]
    video_title: Option<IgnoredAny>,
    #[serde(default, skip_serializing)]
    extracted_at: Option<IgnoredAny>,
}

impl SharedCastFile {
    /// The shared part of `file`.
    fn of(file: CastFile) -> Self {
        Self {
            format_version: file.format_version,
            video_source: file.video_source,
            video: file.video,
            sampling_rate: file.sampling_rate,
            timeline_ns: file.timeline_ns,
            reference_dancer: file.reference_dancer,
            candidates: file.candidates,
            joins: file.joins,
            camera_cuts: file.camera_cuts,
            clothing: file.clothing,
            reference_mirroring: None,
            dancer_lineup: None,
            kept_apart: None,
            last_danced_at: None,
            video_title: None,
            extracted_at: None,
        }
    }

    /// The cast file this holds, after refusing the fields that are never shared.
    fn into_cast_file(self) -> Result<CastFile, AnalysisDocumentError> {
        let teacher_fields = [
            ("reference_mirroring", self.reference_mirroring.is_some()),
            ("dancer_lineup", self.dancer_lineup.is_some()),
            ("kept_apart", self.kept_apart.is_some()),
            ("last_danced_at", self.last_danced_at.is_some()),
        ];
        if let Some((field, _)) = teacher_fields.iter().find(|(_, present)| *present) {
            return Err(AnalysisDocumentError::TeacherChoices(format!("`{field}`")));
        }
        if self.joins.iter().any(|join| !join.automatic) {
            return Err(AnalysisDocumentError::TeacherChoices(
                "a join that is not automatic".into(),
            ));
        }
        let local_fields = [
            ("video_title", self.video_title.is_some()),
            ("extracted_at", self.extracted_at.is_some()),
        ];
        if let Some((field, _)) = local_fields.iter().find(|(_, present)| *present) {
            return Err(AnalysisDocumentError::InvalidCast(format!(
                "`{field}` is never shared"
            )));
        }
        Ok(CastFile {
            format_version: self.format_version,
            video_source: self.video_source,
            video: self.video,
            sampling_rate: self.sampling_rate,
            timeline_ns: self.timeline_ns,
            reference_dancer: self.reference_dancer,
            reference_mirroring: None,
            video_title: None,
            extracted_at: None,
            last_danced_at: None,
            candidates: self.candidates,
            joins: self.joins,
            dancer_lineup: None,
            camera_cuts: self.camera_cuts,
            clothing: self.clothing,
            kept_apart: Vec::new(),
        })
    }
}

/// The gzip bytes of the document of `analysis`.
///
/// # Errors
///
/// Returns [`AnalysisDocumentError::DocumentTooLarge`] or
/// [`AnalysisDocumentError::CompressedTooLarge`] when the document is beyond the limits, which
/// the server would refuse.
pub fn encode_analysis(analysis: &SharedAnalysis) -> Result<Vec<u8>, AnalysisDocumentError> {
    let profile = analysis.profile();
    let model = |model: &ModelIdentity| ModelDto {
        name: model.name().to_owned(),
        sha256: model.sha256().to_string(),
    };
    let document = AnalysisDocument {
        analysis_format: ANALYSIS_FORMAT,
        key: analysis.key().to_string(),
        profile: ProfileDto {
            cast_format: profile.cast_format(),
            revision: profile.revision(),
            sampling_fps: profile.sampling_rate().frames_per_second(),
            pose_model: model(profile.pose_model()),
            person_detector: model(profile.person_detector()),
        },
        video_source: analysis.source().as_str().to_owned(),
        video_title: analysis.video_title().as_str().to_owned(),
        cast: SharedCastFile::of(cast_file(analysis.source(), analysis.cast())),
    };
    let json = serde_json::to_vec(&document).map_err(malformed)?;
    if json.len() > MAX_DOCUMENT_BYTES {
        return Err(AnalysisDocumentError::DocumentTooLarge);
    }
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&json).map_err(malformed)?;
    let gzip = encoder.finish().map_err(malformed)?;
    if gzip.len() > MAX_COMPRESSED_BYTES {
        return Err(AnalysisDocumentError::CompressedTooLarge(gzip.len()));
    }
    Ok(gzip)
}

/// The shared analysis in the gzip bytes `gzip`, checked as a local cast file is, and as a
/// fresh extraction is before it is shared.
///
/// # Errors
///
/// Returns, in this order:
/// - [`AnalysisDocumentError::CompressedTooLarge`] beyond [`MAX_COMPRESSED_BYTES`], before
///   reading anything;
/// - [`AnalysisDocumentError::DocumentTooLarge`] once more than [`MAX_DOCUMENT_BYTES`] come out;
/// - [`AnalysisDocumentError::Malformed`] for bytes that are no gzip, or no JSON of the
///   document's shape;
/// - [`AnalysisDocumentError::UnsupportedFormat`] for another analysis format, and
///   [`AnalysisDocumentError::UnsupportedCastFormat`] for another cast format;
/// - [`AnalysisDocumentError::NotShareable`] for a video that is not a youtube.com video, and
///   [`AnalysisDocumentError::KeyMismatch`] when the key is not the profile's and the video's;
/// - [`AnalysisDocumentError::TeacherChoices`], [`AnalysisDocumentError::InvalidTitle`] or
///   [`AnalysisDocumentError::InvalidCast`] for a cast that is no shared analysis.
pub fn decode_analysis(gzip: &[u8]) -> Result<SharedAnalysis, AnalysisDocumentError> {
    if gzip.len() > MAX_COMPRESSED_BYTES {
        return Err(AnalysisDocumentError::CompressedTooLarge(gzip.len()));
    }
    let json = gunzip_capped(gzip)?;
    let format: FormatOnly = serde_json::from_slice(&json).map_err(malformed)?;
    if format.analysis_format != ANALYSIS_FORMAT {
        return Err(AnalysisDocumentError::UnsupportedFormat(
            format.analysis_format,
        ));
    }
    let document: AnalysisDocument = serde_json::from_slice(&json).map_err(malformed)?;
    drop(json);
    analysis_of(document)
}

/// Decompresses `gzip`, stopping once more than [`MAX_DOCUMENT_BYTES`] come out.
fn gunzip_capped(gzip: &[u8]) -> Result<Vec<u8>, AnalysisDocumentError> {
    let mut json = Vec::new();
    GzDecoder::new(gzip)
        .take(MAX_DOCUMENT_BYTES as u64 + 1)
        .read_to_end(&mut json)
        .map_err(malformed)?;
    if json.len() > MAX_DOCUMENT_BYTES {
        return Err(AnalysisDocumentError::DocumentTooLarge);
    }
    Ok(json)
}

/// The shared analysis `document` holds.
fn analysis_of(document: AnalysisDocument) -> Result<SharedAnalysis, AnalysisDocumentError> {
    let profile = profile_of(&document.profile)?;
    if document.cast.format_version != FORMAT_VERSION {
        return Err(AnalysisDocumentError::UnsupportedCastFormat(
            document.cast.format_version,
        ));
    }
    if profile.cast_format() != document.cast.format_version {
        return Err(AnalysisDocumentError::InvalidCast(format!(
            "the profile says cast format {}, the cast is in format {}",
            profile.cast_format(),
            document.cast.format_version
        )));
    }
    let source = VideoSourceId::parse(&document.video_source).map_err(malformed)?;
    let key = profile
        .key_of(&source)
        .map_err(AnalysisDocumentError::NotShareable)?;
    if AnalysisKey::parse(&document.key).ok() != Some(key) {
        return Err(AnalysisDocumentError::KeyMismatch);
    }
    if document.cast.video_source != document.video_source {
        return Err(AnalysisDocumentError::InvalidCast(format!(
            "the cast is of {:?}, the analysis of {:?}",
            document.cast.video_source, document.video_source
        )));
    }
    let file = document.cast.into_cast_file()?;
    let cast = cast_of(&file).map_err(|error| match error {
        ChoreographyStoreError::Corrupted(detail) => AnalysisDocumentError::InvalidCast(detail),
        other => AnalysisDocumentError::InvalidCast(other.to_string()),
    })?;
    let title = VideoTitle::new(&document.video_title)
        .ok()
        .filter(|title| title.as_str() == document.video_title)
        .ok_or(AnalysisDocumentError::InvalidTitle)?;
    SharedAnalysis::of_extraction(profile, &source, cast.with_video_title(Some(title))).map_err(
        |error| match error {
            SharedAnalysisError::NotShareable(not_shareable) => {
                AnalysisDocumentError::NotShareable(not_shareable)
            }
            SharedAnalysisError::TeacherChoice(choice) => {
                AnalysisDocumentError::TeacherChoices(choice.to_string())
            }
            SharedAnalysisError::NoTitle => AnalysisDocumentError::InvalidTitle,
            other => AnalysisDocumentError::InvalidCast(other.to_string()),
        },
    )
}

/// The analysis profile `dto` describes.
fn profile_of(dto: &ProfileDto) -> Result<AnalysisProfile, AnalysisDocumentError> {
    let model = |dto: &ModelDto| {
        let sha256 = Sha256Digest::parse(&dto.sha256).map_err(malformed)?;
        ModelIdentity::new(&dto.name, sha256).map_err(malformed)
    };
    AnalysisProfile::new(
        dto.cast_format,
        dto.revision,
        FrameRate::new(dto.sampling_fps).map_err(malformed)?,
        model(&dto.pose_model)?,
        model(&dto.person_detector)?,
    )
    .map_err(malformed)
}

fn malformed(error: impl fmt::Display) -> AnalysisDocumentError {
    AnalysisDocumentError::Malformed(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{cast_with_two_candidates, relinked_cast, source, source_of};
    use choreography::{CandidateJoining, LastDanced, ReferenceMirroring, TrackId, VideoTitle};
    use serde_json::{Value, json};

    fn model(name: &str) -> ModelIdentity {
        ModelIdentity::new(name, Sha256Digest::of(name.as_bytes())).unwrap()
    }

    fn profile() -> AnalysisProfile {
        AnalysisProfile::new(
            FORMAT_VERSION,
            1,
            FrameRate::new(10.0).unwrap(),
            model("rtmpose-s"),
            model("yolox-tiny"),
        )
        .unwrap()
    }

    fn titled(cast: choreography::Cast) -> choreography::Cast {
        cast.with_video_title(Some(VideoTitle::new("Kids group dance").unwrap()))
    }

    /// The shared analysis of the re-linked cast: an automatic join, camera cuts and clothing
    /// signatures.
    fn analysis() -> SharedAnalysis {
        SharedAnalysis::of_extraction(profile(), &source(), titled(relinked_cast())).unwrap()
    }

    fn gzip(json: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(json).unwrap();
        encoder.finish().unwrap()
    }

    fn document() -> Value {
        let json = gunzip_capped(&encode_analysis(&analysis()).unwrap()).unwrap();
        serde_json::from_slice(&json).unwrap()
    }

    fn decode_value(value: &Value) -> Result<SharedAnalysis, AnalysisDocumentError> {
        decode_analysis(&gzip(&serde_json::to_vec(value).unwrap()))
    }

    #[test]
    fn round_trips_a_shared_analysis() {
        let analysis = analysis();
        let decoded = decode_analysis(&encode_analysis(&analysis).unwrap()).unwrap();
        assert_eq!(decoded, analysis);
        assert_eq!(decoded.cast().joins().len(), 1);
        assert!(!decoded.cast().camera_cuts().is_empty());
        assert_eq!(decoded.cast().clothing_signatures().len(), 2);
    }

    #[test]
    fn round_trips_awkward_values_exactly() {
        let analysis =
            SharedAnalysis::of_extraction(profile(), &source(), titled(cast_with_two_candidates()))
                .unwrap();
        let decoded = decode_analysis(&encode_analysis(&analysis).unwrap()).unwrap();
        assert_eq!(decoded, analysis);
    }

    #[test]
    fn writes_the_envelope_and_a_cast_without_the_teachers_fields() {
        let document = document();
        assert_eq!(document["analysis_format"], 1);
        assert_eq!(document["key"], analysis().key().to_string());
        assert_eq!(
            document["profile"],
            json!({
                "cast_format": 2,
                "revision": 1,
                "sampling_fps": 10.0,
                "pose_model": { "name": "rtmpose-s", "sha256": Sha256Digest::of(b"rtmpose-s").to_string() },
                "person_detector": { "name": "yolox-tiny", "sha256": Sha256Digest::of(b"yolox-tiny").to_string() },
            })
        );
        assert_eq!(document["video_source"], "youtube:cK-nxKOJUY8");
        assert_eq!(document["video_title"], "Kids group dance");
        let cast = document["cast"].as_object().unwrap();
        let mut fields: Vec<&str> = cast.keys().map(String::as_str).collect();
        fields.sort_unstable();
        assert_eq!(
            fields,
            [
                "camera_cuts",
                "candidates",
                "clothing",
                "format_version",
                "joins",
                "reference_dancer",
                "sampling_rate",
                "timeline_ns",
                "video",
                "video_source",
            ]
        );
        assert_eq!(cast["joins"][0]["automatic"], true);
    }

    #[test]
    fn compresses_with_gzip() {
        let bytes = encode_analysis(&analysis()).unwrap();
        assert_eq!(&bytes[..2], &[0x1f, 0x8b], "the gzip magic number");
    }

    #[test]
    fn refuses_a_document_with_a_teacher_field() {
        for (field, value) in [
            ("reference_mirroring", json!("as_is")),
            ("dancer_lineup", json!([2])),
            ("kept_apart", json!([[2, 5]])),
            ("last_danced_at", json!(1_799_000_000)),
        ] {
            let mut document = document();
            document["cast"][field] = value;
            assert_eq!(
                decode_value(&document),
                Err(AnalysisDocumentError::TeacherChoices(format!("`{field}`"))),
                "{field}"
            );
        }
    }

    #[test]
    fn refuses_a_document_with_a_teachers_join() {
        let mut document = document();
        document["cast"]["joins"][0]
            .as_object_mut()
            .unwrap()
            .remove("automatic");
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("teacherChoices")
        );
    }

    #[test]
    fn refuses_a_document_whose_reference_dancer_is_not_the_proposed_one() {
        let analysis =
            SharedAnalysis::of_extraction(profile(), &source(), titled(cast_with_two_candidates()))
                .unwrap();
        let json = gunzip_capped(&encode_analysis(&analysis).unwrap()).unwrap();
        let mut document: Value = serde_json::from_slice(&json).unwrap();
        document["cast"]["reference_dancer"] = json!(2);
        assert_eq!(
            decode_value(&document),
            Err(AnalysisDocumentError::TeacherChoices(
                "the reference dancer #2".into()
            ))
        );
    }

    #[test]
    fn refuses_the_title_or_extraction_time_inside_the_cast() {
        for field in ["video_title", "extracted_at"] {
            let mut document = document();
            document["cast"][field] = json!("x");
            assert_eq!(
                decode_value(&document).map_err(|error| error.code()),
                Err("invalidCast"),
                "{field}"
            );
        }
    }

    #[test]
    fn ignores_a_teacher_field_written_as_null() {
        let mut document = document();
        document["cast"]["reference_mirroring"] = Value::Null;
        assert_eq!(decode_value(&document), Ok(analysis()));
    }

    #[test]
    fn never_encodes_a_cast_with_teacher_choices_since_the_domain_refuses_it() {
        let joined = CandidateJoining::new(body::Confidence::new(0.3).unwrap())
            .join(
                &cast_with_two_candidates(),
                &[TrackId::new(5), TrackId::new(2)],
            )
            .unwrap();
        for cast in [
            joined,
            cast_with_two_candidates().with_reference_mirroring(ReferenceMirroring::AsIs),
            cast_with_two_candidates()
                .with_last_danced(Some(LastDanced::from_unix_secs(1).unwrap())),
        ] {
            assert!(SharedAnalysis::of_extraction(profile(), &source(), titled(cast)).is_err());
        }
    }

    #[test]
    fn refuses_a_key_that_does_not_match_the_profile_and_the_source() {
        let mut document = document();
        document["key"] = json!("0".repeat(64));
        assert_eq!(
            decode_value(&document),
            Err(AnalysisDocumentError::KeyMismatch)
        );
        let mut document = self::document();
        document["key"] = json!("not a key");
        assert_eq!(
            decode_value(&document),
            Err(AnalysisDocumentError::KeyMismatch)
        );
        let mut document = self::document();
        document["profile"]["revision"] = json!(2);
        assert_eq!(
            decode_value(&document),
            Err(AnalysisDocumentError::KeyMismatch),
            "another profile under this key"
        );
    }

    #[test]
    fn refuses_an_address_that_is_not_a_youtube_video() {
        let other = source_of("https://example.com/v.mp4");
        let mut document = document();
        document["video_source"] = json!(other.as_str());
        document["cast"]["video_source"] = json!(other.as_str());
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("notShareable")
        );
    }

    #[test]
    fn refuses_a_cast_of_another_video_than_the_envelope() {
        let mut document = document();
        document["cast"]["video_source"] = json!("youtube:aEOgKkd-4mM");
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("invalidCast")
        );
    }

    #[test]
    fn refuses_an_unknown_analysis_or_cast_format() {
        let mut document = document();
        document["analysis_format"] = json!(2);
        assert_eq!(
            decode_value(&document),
            Err(AnalysisDocumentError::UnsupportedFormat(2))
        );
        let mut document = self::document();
        document["cast"]["format_version"] = json!(3);
        assert_eq!(
            decode_value(&document),
            Err(AnalysisDocumentError::UnsupportedCastFormat(3))
        );
        let mut document = self::document();
        document["profile"]["cast_format"] = json!(3);
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("invalidCast"),
            "the profile and the cast disagree"
        );
    }

    #[test]
    fn refuses_a_title_that_is_empty_or_not_written_as_a_title() {
        for title in ["", "  ", "Kids\ngroup", " Kids", &"x".repeat(201)] {
            let mut document = document();
            document["video_title"] = json!(title);
            assert_eq!(
                decode_value(&document),
                Err(AnalysisDocumentError::InvalidTitle),
                "{title:?}"
            );
        }
        let mut document = document();
        document["video_title"] = json!("x".repeat(200));
        assert!(decode_value(&document).is_ok(), "200 characters are fine");
    }

    #[test]
    fn refuses_a_cast_that_breaks_its_invariants() {
        let mut document = document();
        document["cast"]["candidates"] = json!([]);
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("invalidCast")
        );
        let mut document = self::document();
        document["cast"]["timeline_ns"] = json!([300, 200]);
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("invalidCast")
        );
    }

    #[test]
    fn refuses_a_video_longer_than_two_hours() {
        let mut document = document();
        document["cast"]["video"]["duration_ns"] = json!(7_200_000_000_001_u64);
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("invalidCast")
        );
    }

    #[test]
    fn refuses_a_cast_sampled_at_another_rate_than_the_profile() {
        let mut document = document();
        document["profile"]["sampling_fps"] = json!(5.0);
        let profile = AnalysisProfile::new(
            FORMAT_VERSION,
            1,
            FrameRate::new(5.0).unwrap(),
            model("rtmpose-s"),
            model("yolox-tiny"),
        )
        .unwrap();
        document["key"] = json!(profile.key_of(&source()).unwrap().to_string());
        assert_eq!(
            decode_value(&document).map_err(|error| error.code()),
            Err("invalidCast")
        );
    }

    #[test]
    fn refuses_a_malformed_profile() {
        for (field, value) in [
            ("sampling_fps", json!(0.0)),
            ("revision", json!(0)),
            (
                "pose_model",
                json!({ "name": "RTMPose", "sha256": "0".repeat(64) }),
            ),
            (
                "person_detector",
                json!({ "name": "yolox-tiny", "sha256": "ABC" }),
            ),
        ] {
            let mut document = document();
            document["profile"][field] = value;
            assert_eq!(
                decode_value(&document).map_err(|error| error.code()),
                Err("malformed"),
                "{field}"
            );
        }
    }

    #[test]
    fn refuses_bytes_that_are_no_gzip_or_no_json() {
        assert_eq!(
            decode_analysis(b"{\"analysis_format\":1}").map_err(|error| error.code()),
            Err("malformed")
        );
        assert_eq!(
            decode_analysis(&[]).map_err(|error| error.code()),
            Err("malformed")
        );
        assert_eq!(
            decode_analysis(&gzip(b"not json")).map_err(|error| error.code()),
            Err("malformed")
        );
        assert_eq!(
            decode_analysis(&gzip(b"{\"analysis_format\":1}")).map_err(|error| error.code()),
            Err("malformed"),
            "the format alone is not a document"
        );
        let whole = encode_analysis(&analysis()).unwrap();
        assert_eq!(
            decode_analysis(&whole[..whole.len() / 2]).map_err(|error| error.code()),
            Err("malformed"),
            "a truncated download"
        );
    }

    #[test]
    fn refuses_more_than_16_mib_compressed_before_reading_it() {
        let oversized = vec![0; MAX_COMPRESSED_BYTES + 1];
        assert_eq!(
            decode_analysis(&oversized),
            Err(AnalysisDocumentError::CompressedTooLarge(
                MAX_COMPRESSED_BYTES + 1
            ))
        );
    }

    #[test]
    fn cuts_a_decompression_bomb_short() {
        // 64 MiB and one byte of spaces compress to about 64 KB.
        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        let chunk = vec![b' '; 1024 * 1024];
        for _ in 0..64 {
            encoder.write_all(&chunk).unwrap();
        }
        encoder.write_all(b" ").unwrap();
        let bomb = encoder.finish().unwrap();
        assert!(bomb.len() < MAX_COMPRESSED_BYTES);
        assert_eq!(
            decode_analysis(&bomb),
            Err(AnalysisDocumentError::DocumentTooLarge)
        );
    }

    #[test]
    fn reads_a_document_of_exactly_64_mib() {
        let json = serde_json::to_vec(&document()).unwrap();
        let mut padded = json.clone();
        padded.resize(MAX_DOCUMENT_BYTES, b' ');
        assert_eq!(
            gunzip_capped(&gzip(&padded)).unwrap().len(),
            MAX_DOCUMENT_BYTES
        );
        assert_eq!(decode_analysis(&gzip(&padded)), Ok(analysis()));
    }

    #[test]
    fn gives_each_failure_its_code_and_explanation() {
        let failures = [
            (AnalysisDocumentError::CompressedTooLarge(1), "tooLarge"),
            (AnalysisDocumentError::DocumentTooLarge, "tooLarge"),
            (AnalysisDocumentError::Malformed("x".into()), "malformed"),
            (
                AnalysisDocumentError::UnsupportedFormat(2),
                "unsupportedFormat",
            ),
            (
                AnalysisDocumentError::UnsupportedCastFormat(3),
                "unsupportedFormat",
            ),
            (AnalysisDocumentError::KeyMismatch, "keyMismatch"),
            (
                AnalysisDocumentError::NotShareable(
                    profile()
                        .key_of(&source_of("https://example.com/v.mp4"))
                        .unwrap_err(),
                ),
                "notShareable",
            ),
            (
                AnalysisDocumentError::TeacherChoices("x".into()),
                "teacherChoices",
            ),
            (AnalysisDocumentError::InvalidTitle, "invalidTitle"),
            (
                AnalysisDocumentError::InvalidCast("x".into()),
                "invalidCast",
            ),
        ];
        for (failure, code) in failures {
            assert_eq!(failure.code(), code);
            assert_ne!(failure.to_string(), "");
        }
        assert_eq!(
            AnalysisDocumentError::KeyMismatch.to_string(),
            "the key does not match the profile and the source"
        );
    }
}
