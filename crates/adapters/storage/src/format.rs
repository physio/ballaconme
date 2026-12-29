//! The JSON format of a stored cast, and its conversion from and to the domain.
//!
//! Version 2:
//!
//! ```json
//! {
//!   "format_version": 2,
//!   "video_source": "youtube:cK-nxKOJUY8",
//!   "video": { "duration_ns": 180000000000, "native_frame_rate": 29.97002997002997 },
//!   "sampling_rate": 10.0,
//!   "timeline_ns": [0, 100000000, 200000000],
//!   "reference_dancer": 3,
//!   "reference_mirroring": "mirrored",
//!   "video_title": "Kids group dance",
//!   "extracted_at": 1798000000,
//!   "last_danced_at": 1798600000,
//!   "candidates": [
//!     {
//!       "track_id": 3,
//!       "poses": [
//!         { "sample": 0, "pose": [[0.51, 0.2, 0.93], "… 17 keypoints in COCO order"] },
//!         { "sample": 2, "pose": ["…"] }
//!       ]
//!     }
//!   ],
//!   "joins": [
//!     { "parts": [{ "track_id": 3, "poses": ["…"] }, { "track_id": 8, "poses": ["…"] }] },
//!     { "parts": ["…"], "automatic": true }
//!   ],
//!   "dancer_lineup": [3, 9],
//!   "camera_cuts": [120, 455],
//!   "clothing": [
//!     {
//!       "track_id": 3,
//!       "torso": { "colour": [0.89, -0.17, 0.06], "samples": 412 },
//!       "legs": { "colour": [0.45, -0.16, 0.21], "samples": 230 }
//!     }
//!   ],
//!   "kept_apart": [[8, 11]]
//! }
//! ```
//!
//! `timeline_ns` holds every sampled timestamp. Each candidate is a person track, in rank order,
//! best first; each of its poses names the index of its timestamp in `timeline_ns`, and a sampled
//! frame without a pose of the track is a gap. `reference_dancer` is the track id the teacher
//! chose. `reference_mirroring` is how the players copy them, `"mirrored"` or `"as_is"`, as the
//! teacher chose it; it came after the first files of version 2, so a file without it gets the
//! default reference mirroring instead of being extracted again. `video_title` (the title the
//! video source reported) and `extracted_at` (when the extraction finished, in whole seconds since
//! 1970-01-01 UTC) are what the choreography library shows; they came later too, so either may be
//! missing or `null`, and a title that is not a valid video title is read as none.
//! `last_danced_at` is when the last round of the video started, in whole seconds since
//! 1970-01-01 UTC, at most the end of the year 9999; it came later too, and is left out until the
//! video is danced, so a file without it (or with `null`) is a video never danced. It is a date
//! per video only: nothing about the players. Each keypoint
//! is `[x, y, confidence]` in normalized image coordinates, in COCO landmark order. Times are
//! whole nanoseconds, so they round-trip exactly. The file holds pose data only: never frames,
//! pictures or sound.
//!
//! `joins` are the candidate joins the teacher made: each holds its parts, the person tracks as
//! they were before joining, so that separating them gives them back exactly; the joined
//! candidate, their poses taken together, is among `candidates` under the smallest track id of
//! its parts. It came later too: a file without it (or with an empty list, which is left out
//! when writing) joins nothing.
//!
//! `dancer_lineup` is the teacher's dancer line-up: the track id of the candidate each player
//! follows, from player 1, one to four of them; one and the same for every player when the
//! teacher chose that everyone follows the same dancer. It came later too: a file without it (it
//! is left out when there is none) has no line-up: every player follows the reference dancer in
//! the engine, and the ready screen proposes one by default. A line-up that is empty,
//! too long or names no candidate breaks the cast's invariants, as a bad join does.
//!
//! `camera_cuts`, `clothing` and `kept_apart` came later too, with camera cuts (each left out when
//! empty, and a file without them read as having none): `camera_cuts` holds the index in
//! `timeline_ns` of the first sampled frame of each new shot, in increasing order; `clothing` the
//! clothing signature of each person track as it was before any join (a candidate that joins
//! nothing, or a part): for its torso and its legs, if seen, the clothing colour (luma, blue and
//! red differences) and how many samples it was taken from; `kept_apart` the pairs of track ids
//! the teacher said are different people, by separating an automatic join. A join made by
//! re-linking says `"automatic": true`; the teacher's joins leave it out. These are a few numbers
//! per person track: never a picture.
//!
//! Version 1 held a single choreography, picked before the teacher could choose. Files of an
//! older version are treated as missing, so that the video is processed again and the file
//! replaced.
//!
//! The [`analysis`] module holds the shared analysis document, which wraps a cast file without
//! the teacher's fields.

pub mod analysis;

use core::time::Duration;

use body::{Keypoint, Landmark, Pose};
use choreography::{
    CameraCuts, CandidateJoin, Cast, ChoreographyStoreError, ClothingColour, ClothingSignature,
    DancerLineup, ExtractionTime, FrameRate, LastDanced, PersonTrack, ReferenceMirroring,
    SignaturePart, Timestamp, TrackId, VideoInfo, VideoSourceId, VideoTitle,
};
use serde::{Deserialize, Serialize};

/// The format version this adapter writes, and the only one it reads.
pub const FORMAT_VERSION: u64 = 2;

const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// One keypoint: x, y and confidence.
type KeypointDto = [f32; 3];

/// The whole file.
#[derive(Debug, Serialize, Deserialize)]
struct CastFile {
    format_version: u64,
    video_source: String,
    video: VideoDto,
    sampling_rate: f64,
    timeline_ns: Vec<u128>,
    reference_dancer: u32,
    /// Left out by the files written before the teacher could choose it.
    #[serde(default)]
    reference_mirroring: Option<MirroringDto>,
    /// Left out by the files written before the choreography library.
    #[serde(default)]
    video_title: Option<String>,
    /// Left out by the files written before the choreography library.
    #[serde(default)]
    extracted_at: Option<u64>,
    /// Left out by the files written before the library order, and until the video is danced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_danced_at: Option<u64>,
    candidates: Vec<TrackDto>,
    /// Left out by the files written before the teacher could join candidates, and when there
    /// is no join.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    joins: Vec<JoinDto>,
    /// Left out by the files written before each player could follow their own dancer, and
    /// when every player follows the reference dancer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dancer_lineup: Option<Vec<u32>>,
    /// Left out by the files written before camera cuts were detected, and when there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    camera_cuts: Vec<usize>,
    /// Left out by the files written before clothing signatures were recorded, and when there
    /// is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    clothing: Vec<ClothingDto>,
    /// Left out by the files written before the teacher could keep tracks apart, and when none
    /// is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kept_apart: Vec<[u32; 2]>,
}

/// A candidate join: the person tracks it takes together, as they were, and whether
/// re-linking made it rather than the teacher.
#[derive(Debug, Serialize, Deserialize)]
struct JoinDto {
    parts: Vec<TrackDto>,
    /// Left out for the teacher's joins.
    #[serde(default, skip_serializing_if = "is_false")]
    automatic: bool,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
const fn is_false(value: &bool) -> bool {
    !*value
}

/// The clothing signature of a person track.
#[derive(Debug, Serialize, Deserialize)]
struct ClothingDto {
    track_id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    torso: Option<SignaturePartDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    legs: Option<SignaturePartDto>,
}

/// One part of a clothing signature: luma, blue and red differences, and how many samples.
#[derive(Debug, Serialize, Deserialize)]
struct SignaturePartDto {
    colour: [f32; 3],
    samples: u32,
}

/// How the players copy the reference dancer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MirroringDto {
    AsIs,
    Mirrored,
}

impl From<ReferenceMirroring> for MirroringDto {
    fn from(mirroring: ReferenceMirroring) -> Self {
        match mirroring {
            ReferenceMirroring::AsIs => Self::AsIs,
            ReferenceMirroring::Mirrored => Self::Mirrored,
        }
    }
}

impl From<MirroringDto> for ReferenceMirroring {
    fn from(mirroring: MirroringDto) -> Self {
        match mirroring {
            MirroringDto::AsIs => Self::AsIs,
            MirroringDto::Mirrored => Self::Mirrored,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct VideoDto {
    duration_ns: u128,
    native_frame_rate: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct TrackDto {
    track_id: u32,
    poses: Vec<TrackedPoseDto>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TrackedPoseDto {
    sample: usize,
    pose: [KeypointDto; Landmark::COUNT],
}

/// Only the version, read first so that a file in another format gets a clear error.
#[derive(Debug, Deserialize)]
struct VersionOnly {
    format_version: u64,
}

/// The JSON text of `cast`, stored for `source`.
///
/// # Errors
///
/// Returns [`ChoreographyStoreError::Unavailable`] if the JSON cannot be produced, which
/// does not happen for valid casts.
pub fn encode(source: &VideoSourceId, cast: &Cast) -> Result<Vec<u8>, ChoreographyStoreError> {
    serde_json::to_vec(&cast_file(source, cast)).map_err(|error| {
        ChoreographyStoreError::Unavailable(format!("cannot write the choreography: {error}"))
    })
}

/// The file of `cast`, stored for `source`.
fn cast_file(source: &VideoSourceId, cast: &Cast) -> CastFile {
    let video = cast.video();
    let timeline = cast.timeline();
    let candidates = cast
        .candidates()
        .iter()
        .map(|track| encode_track(track, timeline))
        .collect();
    let joins = cast
        .joins()
        .iter()
        .map(|join| JoinDto {
            parts: join
                .parts()
                .iter()
                .map(|part| encode_track(part, timeline))
                .collect(),
            automatic: join.is_automatic(),
        })
        .collect();
    let part = |part: Option<SignaturePart>| {
        part.map(|part| SignaturePartDto {
            colour: [
                part.colour().luma(),
                part.colour().blue(),
                part.colour().red(),
            ],
            samples: part.samples(),
        })
    };
    let clothing = cast
        .clothing_signatures()
        .iter()
        .map(|(id, signature)| ClothingDto {
            track_id: id.value(),
            torso: part(signature.torso()),
            legs: part(signature.legs()),
        })
        .collect();
    CastFile {
        format_version: FORMAT_VERSION,
        video_source: source.as_str().to_owned(),
        video: VideoDto {
            duration_ns: video.duration().as_nanos(),
            native_frame_rate: video.native_frame_rate().frames_per_second(),
        },
        sampling_rate: cast.sampling_rate().frames_per_second(),
        timeline_ns: timeline
            .iter()
            .map(|timestamp| timestamp.offset().as_nanos())
            .collect(),
        reference_dancer: cast.reference_dancer().value(),
        reference_mirroring: Some(cast.reference_mirroring().into()),
        video_title: cast.video_title().map(|title| title.as_str().to_owned()),
        extracted_at: cast.extraction_time().map(ExtractionTime::unix_secs),
        last_danced_at: cast.last_danced().map(LastDanced::unix_secs),
        candidates,
        joins,
        dancer_lineup: cast
            .dancer_lineup()
            .map(|lineup| lineup.dancers().iter().map(|id| id.value()).collect()),
        camera_cuts: cast
            .camera_cuts()
            .timestamps()
            .iter()
            // A camera cut is detected at a sampled frame; one between two of them would go to
            // the next, and one after the last is no new shot.
            .map(|cut| timeline.binary_search(cut).unwrap_or_else(|next| next))
            .filter(|&sample| sample < timeline.len())
            .fold(Vec::new(), |mut samples, sample| {
                if samples.last() != Some(&sample) {
                    samples.push(sample);
                }
                samples
            }),
        clothing,
        kept_apart: cast
            .kept_apart()
            .iter()
            .map(|(a, b)| [a.value(), b.value()])
            .collect(),
    }
}

fn encode_track(track: &PersonTrack, timeline: &[Timestamp]) -> TrackDto {
    TrackDto {
        track_id: track.id().value(),
        poses: track
            .poses()
            .iter()
            .map(|(timestamp, pose)| TrackedPoseDto {
                // A cast's poses, and its parts', lie on its timeline.
                sample: timeline.binary_search(timestamp).unwrap_or_default(),
                pose: encode_pose(pose),
            })
            .collect(),
    }
}

fn encode_pose(pose: &Pose) -> [KeypointDto; Landmark::COUNT] {
    Landmark::ALL.map(|landmark| {
        let keypoint = pose.keypoint(landmark);
        [
            keypoint.position().x(),
            keypoint.position().y(),
            keypoint.confidence().value(),
        ]
    })
}

/// The cast stored in `json` for `source`, or `None` when the file belongs to another video
/// source or was written in an older format. A file without a reference mirroring gets the
/// default one.
///
/// # Errors
///
/// - [`ChoreographyStoreError::UnsupportedVersion`] when the format version is newer than
///   [`FORMAT_VERSION`];
/// - [`ChoreographyStoreError::Corrupted`] when the text is not a valid file of this version,
///   or its content breaks the cast's invariants.
pub fn decode(source: &VideoSourceId, json: &[u8]) -> Result<Option<Cast>, ChoreographyStoreError> {
    let Some(file) = read_file(json)? else {
        return Ok(None);
    };
    if file.video_source != source.as_str() {
        return Ok(None);
    }
    cast_of(&file).map(Some)
}

/// The video source id and the cast stored in `json`, whichever source it belongs to, or `None`
/// when the file was written in an older format.
///
/// # Errors
///
/// As [`decode`], and [`ChoreographyStoreError::Corrupted`] when the stored video source id is
/// not one.
pub fn decode_entry(json: &[u8]) -> Result<Option<(VideoSourceId, Cast)>, ChoreographyStoreError> {
    let Some(file) = read_file(json)? else {
        return Ok(None);
    };
    let source = VideoSourceId::parse(&file.video_source).map_err(corrupted)?;
    Ok(Some((source, cast_of(&file)?)))
}

/// The file in `json`, or `None` when it was written in an older format.
fn read_file(json: &[u8]) -> Result<Option<CastFile>, ChoreographyStoreError> {
    let version: VersionOnly = serde_json::from_slice(json).map_err(corrupted)?;
    if version.format_version < FORMAT_VERSION {
        return Ok(None);
    }
    if version.format_version > FORMAT_VERSION {
        return Err(ChoreographyStoreError::UnsupportedVersion(
            version.format_version,
        ));
    }
    serde_json::from_slice(json).map(Some).map_err(corrupted)
}

/// The cast `file` holds.
fn cast_of(file: &CastFile) -> Result<Cast, ChoreographyStoreError> {
    let video = VideoInfo::new(
        duration_from_nanos(file.video.duration_ns)?,
        frame_rate(file.video.native_frame_rate)?,
    );
    let timeline = file
        .timeline_ns
        .iter()
        .map(|&nanos| duration_from_nanos(nanos).map(Timestamp::from_offset))
        .collect::<Result<Vec<_>, _>>()?;
    let candidates = file
        .candidates
        .iter()
        .map(|track| decode_track(track, &timeline))
        .collect::<Result<Vec<_>, _>>()?;
    let joins = file
        .joins
        .iter()
        .map(|join| {
            let parts = join
                .parts
                .iter()
                .map(|part| decode_track(part, &timeline))
                .collect::<Result<Vec<_>, _>>()?;
            if join.automatic {
                CandidateJoin::automatic(parts)
            } else {
                CandidateJoin::new(parts)
            }
            .map_err(corrupted)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let lineup = file
        .dancer_lineup
        .as_ref()
        .map(|ids| DancerLineup::new(ids.iter().copied().map(TrackId::new).collect()))
        .transpose()
        .map_err(corrupted)?;
    let camera_cuts = file
        .camera_cuts
        .iter()
        .map(|&sample| {
            timeline.get(sample).copied().ok_or_else(|| {
                ChoreographyStoreError::Corrupted(format!(
                    "camera cut {sample} lies beyond the timeline"
                ))
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .and_then(|cuts| CameraCuts::new(cuts).map_err(corrupted))?;
    let clothing = file
        .clothing
        .iter()
        .map(decode_signature)
        .collect::<Result<Vec<_>, _>>()?;
    let last_danced = file
        .last_danced_at
        .map(LastDanced::from_unix_secs)
        .transpose()
        .map_err(corrupted)?;
    let kept_apart = file
        .kept_apart
        .iter()
        .map(|&[a, b]| (TrackId::new(a), TrackId::new(b)))
        .collect();
    let cast = Cast::with_reference_dancer(
        video,
        frame_rate(file.sampling_rate)?,
        timeline,
        candidates,
        TrackId::new(file.reference_dancer),
    )
    .and_then(|cast| cast.with_joins(joins))
    .and_then(|cast| cast.with_dancer_lineup(lineup))
    .map_err(corrupted)?;
    let mirroring = file
        .reference_mirroring
        .map_or_else(ReferenceMirroring::default, ReferenceMirroring::from);
    let title = file
        .video_title
        .as_deref()
        .and_then(|text| VideoTitle::new(text).ok());
    Ok(cast
        .with_reference_mirroring(mirroring)
        .with_video_title(title)
        .with_extraction_time(file.extracted_at.map(ExtractionTime::from_unix_secs))
        .with_last_danced(last_danced)
        .with_camera_cuts(camera_cuts)
        .with_clothing_signatures(clothing)
        .with_kept_apart(kept_apart))
}

fn decode_signature(
    dto: &ClothingDto,
) -> Result<(TrackId, ClothingSignature), ChoreographyStoreError> {
    let part = |part: &Option<SignaturePartDto>| {
        part.as_ref()
            .map(|part| {
                let [luma, blue, red] = part.colour;
                let colour = ClothingColour::new(luma, blue, red).map_err(corrupted)?;
                SignaturePart::new(colour, part.samples).ok_or_else(|| {
                    ChoreographyStoreError::Corrupted("a clothing colour of no sample".into())
                })
            })
            .transpose()
    };
    let signature =
        ClothingSignature::new(part(&dto.torso)?, part(&dto.legs)?).ok_or_else(|| {
            ChoreographyStoreError::Corrupted(format!(
                "the clothing signature of track {} has no part",
                dto.track_id
            ))
        })?;
    Ok((TrackId::new(dto.track_id), signature))
}

fn decode_track(
    track: &TrackDto,
    timeline: &[Timestamp],
) -> Result<PersonTrack, ChoreographyStoreError> {
    let poses = track
        .poses
        .iter()
        .map(|tracked| {
            let timestamp = timeline.get(tracked.sample).copied().ok_or_else(|| {
                ChoreographyStoreError::Corrupted(format!(
                    "sample {} lies beyond the timeline",
                    tracked.sample
                ))
            })?;
            Ok((timestamp, decode_pose(tracked.pose)?))
        })
        .collect::<Result<Vec<_>, ChoreographyStoreError>>()?;
    PersonTrack::new(TrackId::new(track.track_id), poses).map_err(corrupted)
}

fn decode_pose(keypoints: [KeypointDto; Landmark::COUNT]) -> Result<Pose, ChoreographyStoreError> {
    let mut decoded = Vec::with_capacity(Landmark::COUNT);
    for [x, y, confidence] in keypoints {
        decoded.push(Keypoint::from_raw(x, y, confidence).map_err(corrupted)?);
    }
    let keypoints: [Keypoint; Landmark::COUNT] = decoded
        .try_into()
        .map_err(|_| ChoreographyStoreError::Corrupted("a pose needs 17 keypoints".into()))?;
    Ok(Pose::new(keypoints))
}

fn frame_rate(frames_per_second: f64) -> Result<FrameRate, ChoreographyStoreError> {
    FrameRate::new(frames_per_second).map_err(corrupted)
}

fn duration_from_nanos(nanos: u128) -> Result<Duration, ChoreographyStoreError> {
    let seconds = u64::try_from(nanos / NANOS_PER_SECOND)
        .map_err(|_| ChoreographyStoreError::Corrupted(format!("{nanos} ns is too long")))?;
    let subsecond = u32::try_from(nanos % NANOS_PER_SECOND)
        .map_err(|_| ChoreographyStoreError::Corrupted(format!("{nanos} ns is invalid")))?;
    Ok(Duration::new(seconds, subsecond))
}

fn corrupted(error: impl std::fmt::Display) -> ChoreographyStoreError {
    ChoreographyStoreError::Corrupted(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        cast_with_cuts, cast_with_two_candidates, described_cast, joined_cast, relinked_cast,
        source,
    };
    use serde_json::{Value, json};

    fn decode_value(value: &Value) -> Result<Option<Cast>, ChoreographyStoreError> {
        decode(&source(), &serde_json::to_vec(value).unwrap())
    }

    fn encoded_value(cast: &Cast) -> Value {
        serde_json::from_slice(&encode(&source(), cast).unwrap()).unwrap()
    }

    fn sample() -> Value {
        encoded_value(&cast_with_two_candidates())
    }

    fn assert_corrupted(value: &Value, case: &str) {
        assert!(
            matches!(
                decode_value(value),
                Err(ChoreographyStoreError::Corrupted(_))
            ),
            "{case}: {:?}",
            decode_value(value)
        );
    }

    #[test]
    fn round_trips_a_cast_exactly() {
        let original = cast_with_two_candidates();
        let json = encode(&source(), &original).unwrap();
        assert_eq!(decode(&source(), &json), Ok(Some(original)));
    }

    #[test]
    fn round_trips_the_teachers_choice_of_reference_dancer() {
        let mut chosen = cast_with_two_candidates();
        let other = chosen.candidates()[1].id();
        chosen.choose_reference_dancer(other).unwrap();
        let json = encode(&source(), &chosen).unwrap();
        let decoded = decode(&source(), &json).unwrap().unwrap();
        assert_eq!(decoded.reference_dancer(), other);
        assert_eq!(decoded.proposed().id(), chosen.proposed().id());
        assert_eq!(decoded, chosen);
    }

    #[test]
    fn round_trips_the_teachers_choice_of_reference_mirroring() {
        for mirroring in ReferenceMirroring::ALL {
            let chosen = cast_with_two_candidates().with_reference_mirroring(mirroring);
            let json = encode(&source(), &chosen).unwrap();
            let decoded = decode(&source(), &json).unwrap().unwrap();
            assert_eq!(decoded.reference_mirroring(), mirroring);
            assert_eq!(decoded, chosen);
        }
    }

    #[test]
    fn writes_each_reference_mirroring_by_name() {
        let as_is = cast_with_two_candidates().with_reference_mirroring(ReferenceMirroring::AsIs);
        assert_eq!(encoded_value(&as_is)["reference_mirroring"], json!("as_is"));
        let mirrored =
            cast_with_two_candidates().with_reference_mirroring(ReferenceMirroring::Mirrored);
        assert_eq!(
            encoded_value(&mirrored)["reference_mirroring"],
            json!("mirrored")
        );
    }

    #[test]
    fn gives_a_file_written_before_the_reference_mirroring_the_default_one() {
        let mut value = encoded_value(
            &cast_with_two_candidates().with_reference_mirroring(ReferenceMirroring::AsIs),
        );
        value.as_object_mut().unwrap().remove("reference_mirroring");
        let decoded = decode_value(&value).unwrap().unwrap();
        assert_eq!(decoded.reference_mirroring(), ReferenceMirroring::default());
        assert_eq!(decoded, cast_with_two_candidates());

        let mut value = sample();
        value["reference_mirroring"] = Value::Null;
        assert_eq!(
            decode_value(&value).unwrap().unwrap().reference_mirroring(),
            ReferenceMirroring::default()
        );
    }

    #[test]
    fn round_trips_the_video_title_and_extraction_time() {
        let described = described_cast();
        let value = encoded_value(&described);
        assert_eq!(value["video_title"], json!("Kids group dance"));
        assert_eq!(value["extracted_at"], json!(1_798_000_000_u64));
        let json = encode(&source(), &described).unwrap();
        assert_eq!(decode(&source(), &json), Ok(Some(described)));
    }

    #[test]
    fn reads_a_file_written_before_the_library_without_a_title_or_time() {
        let mut value = encoded_value(&described_cast());
        let object = value.as_object_mut().unwrap();
        object.remove("video_title");
        object.remove("extracted_at");
        let decoded = decode_value(&value).unwrap().unwrap();
        assert_eq!(decoded.video_title(), None);
        assert_eq!(decoded.extraction_time(), None);
        assert_eq!(decoded, cast_with_two_candidates());
    }

    #[test]
    fn reads_an_invalid_title_as_none_and_keeps_the_poses() {
        for title in [json!(""), json!("  \n "), json!(null)] {
            let mut value = encoded_value(&described_cast());
            value["video_title"] = title.clone();
            let decoded = decode_value(&value).unwrap().unwrap();
            assert_eq!(decoded.video_title(), None, "{title}");
            assert_eq!(decoded.choreography(), described_cast().choreography());
        }
    }

    #[test]
    fn rejects_a_title_or_time_of_the_wrong_type() {
        for (field, wrong) in [
            ("video_title", json!(42)),
            ("extracted_at", json!(-1)),
            ("extracted_at", json!("yesterday")),
        ] {
            let mut value = sample();
            value[field] = wrong.clone();
            assert_corrupted(&value, &format!("{field}: {wrong}"));
        }
    }

    fn danced_cast(secs: u64) -> Cast {
        described_cast().with_last_danced(Some(LastDanced::from_unix_secs(secs).unwrap()))
    }

    #[test]
    fn round_trips_when_the_video_was_last_danced() {
        for secs in [1_798_600_000, 0, LastDanced::LATEST.unix_secs()] {
            let danced = danced_cast(secs);
            assert_eq!(encoded_value(&danced)["last_danced_at"], json!(secs));
            let json = encode(&source(), &danced).unwrap();
            assert_eq!(decode(&source(), &json), Ok(Some(danced)), "{secs}");
        }
    }

    #[test]
    fn adds_only_a_date_when_a_video_is_danced_and_nothing_about_the_players() {
        let never = encoded_value(&described_cast());
        let danced = encoded_value(&danced_cast(1_798_600_000));
        let added: Vec<_> = danced
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, _)| never.get(key.as_str()).is_none())
            .collect();
        assert_eq!(
            added,
            [(&"last_danced_at".to_owned(), &json!(1_798_600_000))]
        );
    }

    #[test]
    fn writes_no_last_danced_date_for_a_video_never_danced() {
        assert_eq!(encoded_value(&described_cast()).get("last_danced_at"), None);
    }

    #[test]
    fn reads_a_file_without_a_last_danced_date_or_with_none_as_never_danced() {
        let mut value = encoded_value(&danced_cast(1_798_600_000));
        value.as_object_mut().unwrap().remove("last_danced_at");
        assert_eq!(decode_value(&value), Ok(Some(described_cast())));
        value["last_danced_at"] = Value::Null;
        assert_eq!(decode_value(&value), Ok(Some(described_cast())));
    }

    #[test]
    fn rejects_a_last_danced_date_out_of_range_or_of_the_wrong_type() {
        for wrong in [
            json!(LastDanced::LATEST.unix_secs() + 1),
            json!(u64::MAX),
            json!(-1),
            json!(1.5),
            json!("yesterday"),
        ] {
            let mut value = sample();
            value["last_danced_at"] = wrong.clone();
            assert_corrupted(&value, &format!("last_danced_at: {wrong}"));
        }
    }

    #[test]
    fn round_trips_camera_cuts_clothing_signatures_and_tracks_kept_apart_exactly() {
        let cast = cast_with_cuts();
        assert_eq!(cast.camera_cuts().len(), 2);
        assert_eq!(cast.clothing_signatures().len(), 2);
        assert_eq!(cast.kept_apart().len(), 1);
        let value = encoded_value(&cast);
        assert_eq!(value["camera_cuts"], json!([1, 3]));
        assert_eq!(value["kept_apart"], json!([[2, 5]]));
        assert_eq!(value["clothing"][0]["track_id"], json!(2));
        assert_eq!(value["clothing"][0]["torso"]["samples"], json!(12));
        assert_eq!(value["clothing"][0].get("legs"), None);
        assert_eq!(value["clothing"][1]["legs"]["samples"], json!(3));
        let json = encode(&source(), &cast).unwrap();
        assert_eq!(decode(&source(), &json), Ok(Some(cast)));
    }

    #[test]
    fn round_trips_an_automatic_join_and_marks_only_it() {
        let relinked = relinked_cast();
        let value = encoded_value(&relinked);
        assert_eq!(value["joins"][0]["automatic"], json!(true));
        assert_eq!(
            encoded_value(&joined_cast())["joins"][0].get("automatic"),
            None
        );
        let json = encode(&source(), &relinked).unwrap();
        let decoded = decode(&source(), &json).unwrap().unwrap();
        assert!(decoded.joins()[0].is_automatic());
        assert_eq!(decoded, relinked);
    }

    #[test]
    fn reads_a_file_written_before_camera_cuts_as_having_none() {
        let mut value = encoded_value(&cast_with_cuts());
        let object = value.as_object_mut().unwrap();
        object.remove("camera_cuts");
        object.remove("clothing");
        object.remove("kept_apart");
        let decoded = decode_value(&value).unwrap().unwrap();
        assert!(decoded.camera_cuts().is_empty());
        assert_eq!(decoded.clothing_signatures(), &[]);
        assert_eq!(decoded.kept_apart(), &[]);
        assert_eq!(decoded, cast_with_two_candidates());
        for field in ["camera_cuts", "clothing", "kept_apart"] {
            assert_eq!(sample().get(field), None, "{field} is left out when empty");
        }
    }

    #[test]
    fn rejects_camera_cuts_off_the_timeline_or_out_of_order() {
        for cuts in [
            json!([4]),
            json!([3, 1]),
            json!([1, 1]),
            json!([-1]),
            json!("1"),
        ] {
            let mut value = encoded_value(&cast_with_cuts());
            value["camera_cuts"] = cuts.clone();
            assert_corrupted(&value, &format!("camera cuts {cuts}"));
        }
    }

    #[test]
    fn rejects_a_clothing_signature_out_of_range_of_no_sample_or_without_parts() {
        for (path, wrong) in [
            ("colour", json!([1.5, 0.0, 0.0])),
            ("colour", json!([0.5, 0.0])),
            ("samples", json!(0)),
            ("samples", json!(-3)),
        ] {
            let mut value = encoded_value(&cast_with_cuts());
            value["clothing"][0]["torso"][path] = wrong.clone();
            assert_corrupted(&value, &format!("{path}: {wrong}"));
        }
        let mut value = encoded_value(&cast_with_cuts());
        value["clothing"][0] = json!({ "track_id": 2 });
        assert_corrupted(&value, "a signature without parts");
    }

    #[test]
    fn drops_what_names_no_track_of_the_cast() {
        let mut value = encoded_value(&cast_with_cuts());
        value["kept_apart"] = json!([[2, 99], [5, 5]]);
        value["clothing"][0]["track_id"] = json!(99);
        let decoded = decode_value(&value).unwrap().unwrap();
        assert_eq!(decoded.kept_apart(), &[]);
        assert_eq!(decoded.clothing_signatures().len(), 1);
    }

    #[test]
    fn round_trips_the_teachers_joins_with_their_parts_exactly() {
        let joined = joined_cast();
        let json = encode(&source(), &joined).unwrap();
        let decoded = decode(&source(), &json).unwrap().unwrap();
        assert_eq!(decoded, joined);
        assert_eq!(decoded.joins().len(), 1);
        let separated = choreography::CandidateJoining::new(body::Confidence::new(0.3).unwrap())
            .separate(&decoded, TrackId::new(2))
            .unwrap();
        for part in cast_with_two_candidates().candidates() {
            assert_eq!(
                separated.candidate(part.id()),
                Some(part),
                "exactly as it was"
            );
        }
        assert_eq!(separated.candidates().len(), 2);
    }

    #[test]
    fn writes_each_join_with_its_parts_and_no_joins_when_there_are_none() {
        let value = encoded_value(&joined_cast());
        assert_eq!(value["candidates"].as_array().unwrap().len(), 1);
        assert_eq!(value["candidates"][0]["track_id"], json!(2));
        assert_eq!(value["joins"][0]["parts"][0]["track_id"], json!(2));
        assert_eq!(value["joins"][0]["parts"][1]["track_id"], json!(5));
        assert_eq!(
            value["joins"][0]["parts"][1]["poses"][1]["sample"],
            json!(2)
        );
        assert_eq!(sample().get("joins"), None);
    }

    #[test]
    fn reads_a_file_without_joins_or_with_none_as_joining_nothing() {
        let mut value = sample();
        value["joins"] = json!([]);
        assert_eq!(decode_value(&value), Ok(Some(cast_with_two_candidates())));
        assert_eq!(decode_value(&sample()).unwrap().unwrap().joins(), &[]);
    }

    #[test]
    fn rejects_a_join_that_does_not_fit_its_cast() {
        let joined = encoded_value(&joined_cast());

        let mut value = joined.clone();
        value["joins"][0]["parts"].as_array_mut().unwrap().pop();
        assert_corrupted(&value, "a single part");

        let mut value = joined.clone();
        value["joins"][0]["parts"][1]["track_id"] = json!(2);
        assert_corrupted(&value, "two parts with one track id");

        let mut value = joined.clone();
        value["candidates"][0]["poses"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert_corrupted(&value, "a joined candidate without a part's pose");

        let mut value = joined.clone();
        value["joins"][0]["parts"][0]["track_id"] = json!(7);
        assert_corrupted(&value, "a join of no candidate");

        let mut value = joined;
        value["joins"][0]["parts"][1]["poses"][0]["sample"] = json!(99);
        assert_corrupted(&value, "a part beyond the timeline");

        let mut value = sample();
        value["joins"] = json!({ "parts": [] });
        assert_corrupted(&value, "joins that are no list");
    }

    fn with_lineup(ids: &[u32]) -> Cast {
        cast_with_two_candidates()
            .with_dancer_lineup(Some(
                DancerLineup::new(ids.iter().copied().map(TrackId::new).collect()).unwrap(),
            ))
            .unwrap()
    }

    #[test]
    fn round_trips_the_teachers_dancer_line_up() {
        let chosen = with_lineup(&[2, 5, 5]);
        let value = encoded_value(&chosen);
        assert_eq!(value["dancer_lineup"], json!([2, 5, 5]));
        let json = encode(&source(), &chosen).unwrap();
        assert_eq!(decode(&source(), &json), Ok(Some(chosen)));
    }

    #[test]
    fn writes_no_line_up_when_everyone_follows_the_reference_dancer() {
        assert_eq!(sample().get("dancer_lineup"), None);
    }

    #[test]
    fn reads_a_file_without_a_line_up_or_with_none_as_everyone_following_the_reference_dancer() {
        let mut value = encoded_value(&with_lineup(&[2, 5]));
        value.as_object_mut().unwrap().remove("dancer_lineup");
        assert_eq!(decode_value(&value), Ok(Some(cast_with_two_candidates())));
        let mut value = sample();
        value["dancer_lineup"] = Value::Null;
        assert_eq!(decode_value(&value).unwrap().unwrap().dancer_lineup(), None);
    }

    #[test]
    fn rejects_a_line_up_that_does_not_fit_its_cast() {
        for (wrong, case) in [
            (json!([]), "no player"),
            (json!([5, 5, 5, 5, 5]), "five players"),
            (json!([5, 7]), "a dancer who is no candidate"),
            (json!([5, -1]), "no track id"),
            (json!(5), "no list"),
        ] {
            let mut value = sample();
            value["dancer_lineup"] = wrong;
            assert_corrupted(&value, case);
        }
    }

    #[test]
    fn decodes_an_entry_with_the_source_it_belongs_to() {
        let json = encode(&source(), &described_cast()).unwrap();
        assert_eq!(decode_entry(&json), Ok(Some((source(), described_cast()))));
    }

    #[test]
    fn decodes_no_entry_from_a_file_of_an_older_version() {
        assert_eq!(
            decode_entry(br#"{"format_version": 1, "video_source": "youtube:cK-nxKOJUY8"}"#),
            Ok(None)
        );
    }

    #[test]
    fn rejects_an_entry_whose_source_is_not_a_video_source_id() {
        for wrong in ["", "youtube:short", "vimeo:1", "url:https://Example.com/v"] {
            let mut value = sample();
            value["video_source"] = json!(wrong);
            let json = serde_json::to_vec(&value).unwrap();
            assert!(
                matches!(
                    decode_entry(&json),
                    Err(ChoreographyStoreError::Corrupted(_))
                ),
                "{wrong}"
            );
        }
        assert_eq!(
            decode_entry(br#"{"format_version": 3}"#),
            Err(ChoreographyStoreError::UnsupportedVersion(3))
        );
        assert!(matches!(
            decode_entry(b"not json"),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn rejects_an_unknown_reference_mirroring() {
        for mirroring in [json!("sideways"), json!(true), json!("asIs"), json!(1)] {
            let mut value = sample();
            value["reference_mirroring"] = mirroring.clone();
            assert_corrupted(&value, &mirroring.to_string());
        }
    }

    #[test]
    fn writes_the_documented_shape() {
        let value = sample();
        assert_eq!(value["format_version"], json!(2));
        assert_eq!(value["video_source"], json!("youtube:cK-nxKOJUY8"));
        assert_eq!(value["video"]["duration_ns"], json!(2_000_000_000_u64));
        assert_eq!(value["sampling_rate"], json!(10.0));
        assert_eq!(value["timeline_ns"][1], json!(100_000_000));
        assert_eq!(value["reference_dancer"], json!(5));
        assert_eq!(value["reference_mirroring"], json!("mirrored"));
        assert_eq!(value["video_title"], json!(null));
        assert_eq!(value["extracted_at"], json!(null));
        assert_eq!(value["candidates"][0]["track_id"], json!(5));
        assert_eq!(value["candidates"][1]["track_id"], json!(2));
        let first = &value["candidates"][0]["poses"][0];
        assert_eq!(first["sample"], json!(0));
        assert_eq!(first["pose"].as_array().unwrap().len(), 17);
        assert_eq!(first["pose"][0].as_array().unwrap().len(), 3);
        assert_eq!(value["candidates"][0]["poses"][1]["sample"], json!(2));
    }

    #[test]
    fn holds_pose_data_only() {
        let value = sample();
        let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "candidates",
                "extracted_at",
                "format_version",
                "reference_dancer",
                "reference_mirroring",
                "sampling_rate",
                "timeline_ns",
                "video",
                "video_source",
                "video_title"
            ]
        );
        let track_keys: Vec<_> = value["candidates"][0]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(track_keys, ["poses", "track_id"]);
        let pose_keys: Vec<_> = value["candidates"][0]["poses"][0]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(pose_keys, ["pose", "sample"]);
    }

    #[test]
    fn treats_a_file_of_an_older_version_as_missing() {
        let version_1 = json!({
            "format_version": 1,
            "video_source": "youtube:cK-nxKOJUY8",
            "video": { "duration_ns": 1_000_000_000_u64, "native_frame_rate": 25.0 },
            "sampling_rate": 10.0,
            "samples": [{ "timestamp_ns": 0, "pose": null }]
        });
        assert_eq!(decode_value(&version_1), Ok(None));
        assert_eq!(decode_value(&json!({ "format_version": 0 })), Ok(None));
    }

    #[test]
    fn rejects_a_newer_format_version() {
        let mut value = sample();
        value["format_version"] = json!(3);
        assert_eq!(
            decode_value(&value),
            Err(ChoreographyStoreError::UnsupportedVersion(3))
        );
    }

    #[test]
    fn reports_a_newer_version_even_when_the_rest_is_unreadable() {
        assert_eq!(
            decode_value(&json!({ "format_version": 9, "something": "else" })),
            Err(ChoreographyStoreError::UnsupportedVersion(9))
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_cast_file() {
        for text in [
            &b""[..],
            b"not json",
            b"{",
            b"[]",
            b"{}",
            br#"{"format_version": "2"}"#,
            br#"{"format_version": -1}"#,
            br#"{"format_version": 2}"#,
        ] {
            assert!(
                matches!(
                    decode(&source(), text),
                    Err(ChoreographyStoreError::Corrupted(_))
                ),
                "{}",
                String::from_utf8_lossy(text)
            );
        }
    }

    #[test]
    fn rejects_a_truncated_file() {
        let json = encode(&source(), &cast_with_two_candidates()).unwrap();
        let truncated = &json[..json.len() / 2];
        assert!(matches!(
            decode(&source(), truncated),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn rejects_a_timeline_out_of_order_or_beyond_the_video() {
        let mut value = sample();
        value["timeline_ns"][1] = json!(0);
        let Err(ChoreographyStoreError::Corrupted(detail)) = decode_value(&value) else {
            panic!("a non-increasing timestamp should be rejected");
        };
        assert!(detail.contains("strictly increase"), "{detail}");

        let mut value = sample();
        value["video"]["duration_ns"] = json!(1);
        assert_corrupted(&value, "beyond the video");
    }

    #[test]
    fn rejects_a_pose_beyond_the_timeline_or_out_of_order() {
        let mut value = sample();
        value["candidates"][0]["poses"][0]["sample"] = json!(99);
        assert_corrupted(&value, "beyond the timeline");

        let mut value = sample();
        value["candidates"][0]["poses"][1]["sample"] = json!(0);
        assert_corrupted(&value, "out of order");
    }

    #[test]
    fn rejects_a_file_without_candidates_or_with_an_empty_track() {
        let mut value = sample();
        value["candidates"] = json!([]);
        assert_corrupted(&value, "no candidate");

        let mut value = sample();
        value["candidates"][1]["poses"] = json!([]);
        assert_corrupted(&value, "empty track");
    }

    #[test]
    fn rejects_duplicate_tracks_or_an_unknown_reference_dancer() {
        let mut value = sample();
        value["candidates"][1]["track_id"] = json!(5);
        assert_corrupted(&value, "duplicate");

        let mut value = sample();
        value["reference_dancer"] = json!(42);
        assert_corrupted(&value, "unknown reference dancer");
    }

    #[test]
    fn rejects_invalid_keypoints() {
        for keypoint in [
            json!([0.5, 0.5, 1.5]),
            json!([0.5, 0.5, -0.1]),
            json!([null, 0.5, 0.9]),
        ] {
            let mut value = sample();
            value["candidates"][0]["poses"][0]["pose"][3] = keypoint.clone();
            assert_corrupted(&value, &keypoint.to_string());
        }
    }

    #[test]
    fn rejects_a_pose_with_the_wrong_number_of_keypoints() {
        let mut value = sample();
        value["candidates"][0]["poses"][0]["pose"]
            .as_array_mut()
            .unwrap()
            .pop();
        assert_corrupted(&value, "16 keypoints");
    }

    #[test]
    fn rejects_invalid_frame_rates() {
        let mut value = sample();
        value["sampling_rate"] = json!(0.0);
        assert_corrupted(&value, "sampling rate");
        let mut value = sample();
        value["video"]["native_frame_rate"] = json!(-25.0);
        assert_corrupted(&value, "native frame rate");
    }

    #[test]
    fn rejects_durations_too_long_for_the_timeline() {
        let json =
            String::from_utf8(encode(&source(), &cast_with_two_candidates()).unwrap()).unwrap();
        let too_long = json.replace(
            r#""duration_ns":2000000000"#,
            &format!(r#""duration_ns":{}"#, u128::MAX),
        );
        assert_ne!(json, too_long);
        assert!(matches!(
            decode(&source(), too_long.as_bytes()),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn converts_nanoseconds_at_the_boundaries() {
        assert_eq!(duration_from_nanos(0), Ok(Duration::ZERO));
        assert_eq!(
            duration_from_nanos(1_999_999_999),
            Ok(Duration::new(1, 999_999_999))
        );
        let largest = Duration::MAX.as_nanos();
        assert_eq!(duration_from_nanos(largest), Ok(Duration::MAX));
        assert!(duration_from_nanos(largest + 1).is_err());
    }

    #[test]
    fn treats_a_file_of_another_source_as_missing() {
        let other = VideoSourceId::from_url(
            &choreography::VideoUrl::parse("https://youtu.be/aEOgKkd-4mM").unwrap(),
        );
        let json = encode(&other, &cast_with_two_candidates()).unwrap();
        assert_eq!(decode(&source(), &json), Ok(None));
    }

    #[test]
    fn ignores_unknown_fields_of_a_version_2_file() {
        let mut value = sample();
        value["comment"] = json!("added by hand");
        assert_eq!(decode_value(&value), Ok(Some(cast_with_two_candidates())));
    }
}
