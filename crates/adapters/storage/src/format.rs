//! The JSON format of a stored choreography, and its conversion from and to the domain.
//!
//! Version 1:
//!
//! ```json
//! {
//!   "format_version": 1,
//!   "video_source": "youtube:cK-nxKOJUY8",
//!   "video": { "duration_ns": 180000000000, "native_frame_rate": 29.97002997002997 },
//!   "sampling_rate": 10.0,
//!   "samples": [
//!     { "timestamp_ns": 0, "pose": [[0.51, 0.2, 0.93], "… 17 keypoints in COCO order"] },
//!     { "timestamp_ns": 100000000, "pose": null }
//!   ]
//! }
//! ```
//!
//! Each keypoint is `[x, y, confidence]` in normalized image coordinates, in COCO landmark
//! order. A `null` pose is a gap. Times are whole nanoseconds, so they round-trip exactly. The
//! file holds pose data only: never frames, pictures or sound.

use core::time::Duration;

use body::{Keypoint, Landmark, Pose};
use choreography::{
    Choreography, ChoreographyStoreError, FrameRate, PoseSample, Timestamp, VideoInfo,
    VideoSourceId,
};
use serde::{Deserialize, Serialize};

/// The format version this adapter writes, and the only one it reads.
pub const FORMAT_VERSION: u64 = 1;

const NANOS_PER_SECOND: u128 = 1_000_000_000;

/// One keypoint: x, y and confidence.
type KeypointDto = [f32; 3];

/// The whole file.
#[derive(Debug, Serialize, Deserialize)]
struct ChoreographyFile {
    format_version: u64,
    video_source: String,
    video: VideoDto,
    sampling_rate: f64,
    samples: Vec<SampleDto>,
}

#[derive(Debug, Serialize, Deserialize)]
struct VideoDto {
    duration_ns: u128,
    native_frame_rate: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct SampleDto {
    timestamp_ns: u128,
    pose: Option<[KeypointDto; Landmark::COUNT]>,
}

/// Only the version, read first so that a file in another format gets a clear error.
#[derive(Debug, Deserialize)]
struct VersionOnly {
    format_version: u64,
}

/// The JSON text of `choreography`, stored for `source`.
///
/// # Errors
///
/// Returns [`ChoreographyStoreError::Unavailable`] if the JSON cannot be produced, which
/// does not happen for valid choreographies.
pub fn encode(
    source: &VideoSourceId,
    choreography: &Choreography,
) -> Result<Vec<u8>, ChoreographyStoreError> {
    let video = choreography.video();
    let file = ChoreographyFile {
        format_version: FORMAT_VERSION,
        video_source: source.as_str().to_owned(),
        video: VideoDto {
            duration_ns: video.duration().as_nanos(),
            native_frame_rate: video.native_frame_rate().frames_per_second(),
        },
        sampling_rate: choreography.sampling_rate().frames_per_second(),
        samples: choreography
            .samples()
            .iter()
            .map(|sample| SampleDto {
                timestamp_ns: sample.timestamp().offset().as_nanos(),
                pose: sample.pose().map(encode_pose),
            })
            .collect(),
    };
    serde_json::to_vec(&file).map_err(|error| {
        ChoreographyStoreError::Unavailable(format!("cannot write the choreography: {error}"))
    })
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

/// The choreography stored in `json` for `source`, or `None` when the file belongs to another
/// video source.
///
/// # Errors
///
/// - [`ChoreographyStoreError::UnsupportedVersion`] when the format version is not
///   [`FORMAT_VERSION`];
/// - [`ChoreographyStoreError::Corrupted`] when the text is not a valid version-1 file, or
///   its content breaks the choreography's invariants.
pub fn decode(
    source: &VideoSourceId,
    json: &[u8],
) -> Result<Option<Choreography>, ChoreographyStoreError> {
    let version: VersionOnly = serde_json::from_slice(json).map_err(corrupted)?;
    if version.format_version != FORMAT_VERSION {
        return Err(ChoreographyStoreError::UnsupportedVersion(
            version.format_version,
        ));
    }
    let file: ChoreographyFile = serde_json::from_slice(json).map_err(corrupted)?;
    if file.video_source != source.as_str() {
        return Ok(None);
    }
    let video = VideoInfo::new(
        duration_from_nanos(file.video.duration_ns)?,
        frame_rate(file.video.native_frame_rate)?,
    );
    let samples = file
        .samples
        .iter()
        .map(decode_sample)
        .collect::<Result<Vec<_>, _>>()?;
    Choreography::new(video, frame_rate(file.sampling_rate)?, samples)
        .map(Some)
        .map_err(corrupted)
}

fn decode_sample(sample: &SampleDto) -> Result<PoseSample, ChoreographyStoreError> {
    let timestamp = Timestamp::from_offset(duration_from_nanos(sample.timestamp_ns)?);
    let pose = sample.pose.map(decode_pose).transpose()?;
    Ok(PoseSample::new(timestamp, pose))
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
    use crate::test_support::{choreography_with_gaps, source};
    use serde_json::{Value, json};

    fn decode_value(value: &Value) -> Result<Option<Choreography>, ChoreographyStoreError> {
        decode(&source(), &serde_json::to_vec(value).unwrap())
    }

    fn encoded_value(choreography: &Choreography) -> Value {
        serde_json::from_slice(&encode(&source(), choreography).unwrap()).unwrap()
    }

    #[test]
    fn round_trips_a_choreography_exactly() {
        let original = choreography_with_gaps();
        let json = encode(&source(), &original).unwrap();
        assert_eq!(decode(&source(), &json), Ok(Some(original)));
    }

    #[test]
    fn writes_the_documented_shape() {
        let value = encoded_value(&choreography_with_gaps());
        assert_eq!(value["format_version"], json!(1));
        assert_eq!(value["video_source"], json!("youtube:cK-nxKOJUY8"));
        assert_eq!(value["video"]["duration_ns"], json!(2_000_000_000_u64));
        assert_eq!(value["sampling_rate"], json!(10.0));
        assert_eq!(value["samples"][0]["timestamp_ns"], json!(0));
        assert_eq!(value["samples"][0]["pose"].as_array().unwrap().len(), 17);
        assert_eq!(value["samples"][0]["pose"][0].as_array().unwrap().len(), 3);
        assert_eq!(value["samples"][1]["pose"], Value::Null);
    }

    #[test]
    fn holds_pose_data_only() {
        let value = encoded_value(&choreography_with_gaps());
        let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "format_version",
                "samples",
                "sampling_rate",
                "video",
                "video_source"
            ]
        );
        let sample_keys: Vec<_> = value["samples"][0]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(sample_keys, ["pose", "timestamp_ns"]);
    }

    #[test]
    fn rejects_an_unknown_format_version() {
        let mut value = encoded_value(&choreography_with_gaps());
        value["format_version"] = json!(2);
        assert_eq!(
            decode_value(&value),
            Err(ChoreographyStoreError::UnsupportedVersion(2))
        );
        value["format_version"] = json!(0);
        assert_eq!(
            decode_value(&value),
            Err(ChoreographyStoreError::UnsupportedVersion(0))
        );
    }

    #[test]
    fn reports_an_unknown_version_even_when_the_rest_is_unreadable() {
        assert_eq!(
            decode_value(&json!({ "format_version": 9, "something": "else" })),
            Err(ChoreographyStoreError::UnsupportedVersion(9))
        );
    }

    #[test]
    fn rejects_text_that_is_not_a_choreography_file() {
        for text in [
            &b""[..],
            b"not json",
            b"{",
            b"[]",
            b"{}",
            br#"{"format_version": "1"}"#,
            br#"{"format_version": -1}"#,
            br#"{"format_version": 1}"#,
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
        let json = encode(&source(), &choreography_with_gaps()).unwrap();
        let truncated = &json[..json.len() / 2];
        assert!(matches!(
            decode(&source(), truncated),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn rejects_a_file_that_breaks_the_choreography_invariants() {
        let mut value = encoded_value(&choreography_with_gaps());
        value["samples"][1]["timestamp_ns"] = json!(0);
        let Err(ChoreographyStoreError::Corrupted(detail)) = decode_value(&value) else {
            panic!("a non-increasing timestamp should be rejected");
        };
        assert!(detail.contains("strictly increase"), "{detail}");
    }

    #[test]
    fn rejects_a_sample_beyond_the_video() {
        let mut value = encoded_value(&choreography_with_gaps());
        value["video"]["duration_ns"] = json!(1);
        assert!(matches!(
            decode_value(&value),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn rejects_a_file_with_only_gaps_or_no_samples() {
        let mut value = encoded_value(&choreography_with_gaps());
        value["samples"] = json!([]);
        assert!(matches!(
            decode_value(&value),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
        value["samples"] = json!([{ "timestamp_ns": 0, "pose": null }]);
        assert!(matches!(
            decode_value(&value),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn rejects_invalid_keypoints() {
        for keypoint in [
            json!([0.5, 0.5, 1.5]),
            json!([0.5, 0.5, -0.1]),
            json!([null, 0.5, 0.9]),
        ] {
            let mut value = encoded_value(&choreography_with_gaps());
            value["samples"][0]["pose"][3] = keypoint.clone();
            assert!(
                matches!(
                    decode_value(&value),
                    Err(ChoreographyStoreError::Corrupted(_))
                ),
                "{keypoint}"
            );
        }
    }

    #[test]
    fn rejects_a_pose_with_the_wrong_number_of_keypoints() {
        let mut value = encoded_value(&choreography_with_gaps());
        value["samples"][0]["pose"].as_array_mut().unwrap().pop();
        assert!(matches!(
            decode_value(&value),
            Err(ChoreographyStoreError::Corrupted(_))
        ));
    }

    #[test]
    fn rejects_invalid_frame_rates() {
        for field in ["sampling_rate", "native_frame_rate"] {
            let mut value = encoded_value(&choreography_with_gaps());
            if field == "sampling_rate" {
                value[field] = json!(0.0);
            } else {
                value["video"][field] = json!(-25.0);
            }
            assert!(
                matches!(
                    decode_value(&value),
                    Err(ChoreographyStoreError::Corrupted(_))
                ),
                "{field}"
            );
        }
    }

    #[test]
    fn rejects_durations_too_long_for_the_timeline() {
        let json =
            String::from_utf8(encode(&source(), &choreography_with_gaps()).unwrap()).unwrap();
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
        let json = encode(&other, &choreography_with_gaps()).unwrap();
        assert_eq!(decode(&source(), &json), Ok(None));
    }

    #[test]
    fn ignores_unknown_fields_of_a_version_1_file() {
        let mut value = encoded_value(&choreography_with_gaps());
        value["comment"] = json!("added by hand");
        assert_eq!(decode_value(&value), Ok(Some(choreography_with_gaps())));
    }
}
