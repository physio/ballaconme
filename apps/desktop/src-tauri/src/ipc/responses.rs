//! What the engine answers to the UI's commands.

use std::path::Path;

use choreography::{DanceSegment, DanceSegments, Move, ObtainedChoreography, VideoSourceId};
use media::CaptureFormat;
use serde::{Deserialize, Serialize};

/// A dance segment, in seconds on the video timeline. It includes its start and excludes its
/// end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DanceSegmentDto {
    /// Where the segment begins.
    pub start_secs: f64,
    /// Where the segment ends.
    pub end_secs: f64,
}

impl From<DanceSegment> for DanceSegmentDto {
    fn from(segment: DanceSegment) -> Self {
        Self {
            start_secs: segment.start().as_secs_f64(),
            end_secs: segment.end().as_secs_f64(),
        }
    }
}

impl DanceSegmentDto {
    /// Every dance segment, in timeline order.
    #[must_use]
    pub fn all(segments: &DanceSegments) -> Vec<Self> {
        segments
            .as_slice()
            .iter()
            .copied()
            .map(Self::from)
            .collect()
    }
}

/// A move of the round, in seconds on the video timeline, with its place among the round's
/// moves. It includes its start and excludes its end.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MoveDto {
    /// The move's index among the round's moves, in timeline order, from 0.
    pub index: u32,
    /// Where the move begins.
    pub start_secs: f64,
    /// Where the move ends.
    pub end_secs: f64,
}

impl MoveDto {
    /// `dance_move`, placed among the round's `moves`, which are in timeline order.
    ///
    /// Its index is the number of moves that start before it, which is its position when it
    /// is one of `moves`.
    #[must_use]
    pub fn in_round(dance_move: Move, moves: &[Move]) -> Self {
        let index = moves.partition_point(|other| other.start() < dance_move.start());
        Self {
            index: u32::try_from(index).unwrap_or(u32::MAX),
            start_secs: dance_move.start().as_secs_f64(),
            end_secs: dance_move.end().as_secs_f64(),
        }
    }

    /// Every move of the round, in timeline order.
    #[must_use]
    pub fn all(moves: &[Move]) -> Vec<Self> {
        moves
            .iter()
            .map(|&dance_move| Self::in_round(dance_move, moves))
            .collect()
    }
}

/// `prepare_choreography`: the reference video is ready to be played and danced.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedChoreography {
    /// The video source id of the reference video.
    pub video_source_id: String,
    /// The absolute path of the local copy of the reference video, for the `<video>` element.
    /// The UI turns it into a URL with `convertFileSrc`. It stays valid until the choreography
    /// is discarded or another one is prepared.
    pub video_path: String,
    /// How long the video lasts, in seconds.
    pub duration_secs: f64,
    /// Whether the choreography came from the choreography store instead of being extracted.
    pub from_store: bool,
    /// The detected dance segments, in timeline order, before any dance trim. Empty when
    /// nothing was detected: the teacher must then set a dance trim to start a round.
    pub dance_segments: Vec<DanceSegmentDto>,
    /// The choreography store failures that were worked around, in English. Informational.
    pub store_problems: Vec<String>,
}

impl PreparedChoreography {
    /// The answer for the choreography `obtained` for `source`, whose local copy is at
    /// `video_path` and whose detected dance segments are `segments`.
    #[must_use]
    pub fn new(
        source: &VideoSourceId,
        video_path: &Path,
        obtained: &ObtainedChoreography,
        segments: &DanceSegments,
    ) -> Self {
        Self {
            video_source_id: source.as_str().to_owned(),
            video_path: video_path.to_string_lossy().into_owned(),
            duration_secs: obtained.choreography().video().duration().as_secs_f64(),
            from_store: obtained.from_store(),
            dance_segments: DanceSegmentDto::all(segments),
            store_problems: obtained
                .store_problems()
                .iter()
                .map(ToString::to_string)
                .collect(),
        }
    }
}

/// A camera the players can be filmed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CameraInfo {
    /// The index to pass to `start_round`, from 0.
    pub index: u32,
    /// The camera's name, as the operating system reports it.
    pub name: String,
}

/// The format the camera films at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CameraFormatDto {
    /// The frame width, in pixels.
    pub width: u32,
    /// The frame height, in pixels.
    pub height: u32,
    /// The frames per second the camera was asked for.
    pub frames_per_second: u32,
}

impl From<CaptureFormat> for CameraFormatDto {
    fn from(format: CaptureFormat) -> Self {
        Self {
            width: format.width(),
            height: format.height(),
            frames_per_second: format.frame_rate(),
        }
    }
}

impl CameraInfo {
    /// The cameras whose names are `names`, in index order.
    #[must_use]
    pub fn all(names: Vec<String>) -> Vec<Self> {
        (0..)
            .zip(names)
            .map(|(index, name)| Self { index, name })
            .collect()
    }
}

/// `start_round`: the round is set up and counting down.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoundStarted {
    /// The dance segments of the round, with the dance trim applied, in timeline order.
    /// Never empty.
    pub dance_segments: Vec<DanceSegmentDto>,
    /// The moves of the round, in timeline order. Never empty.
    pub moves: Vec<MoveDto>,
    /// How long the countdown lasts, in seconds.
    pub countdown_secs: f64,
    /// The format the camera films at. Keypoints are in normalized image coordinates: x runs
    /// from 0 to `width / height` and y from 0 to 1.
    pub camera: CameraFormatDto,
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use body::{Keypoint, Pose};
    use choreography::{
        Choreography, ChoreographyStore, ChoreographyStoreError, FrameRate, MoveLength, PoseSample,
        Timestamp, VideoInfo, VideoUrl, obtain_choreography,
    };
    use serde_json::json;

    use super::*;

    fn secs(seconds: f64) -> Timestamp {
        Timestamp::from_secs_f64(seconds).unwrap()
    }

    fn video() -> VideoInfo {
        VideoInfo::new(Duration::from_secs(30), FrameRate::new(30.0).unwrap())
    }

    fn segments(spans: &[(f64, f64)]) -> DanceSegments {
        let segments = spans
            .iter()
            .map(|&(start, end)| DanceSegment::new(secs(start), secs(end)).unwrap())
            .collect();
        DanceSegments::new(video(), segments).unwrap()
    }

    fn choreography() -> Choreography {
        let pose = Pose::from_fn(|_| Keypoint::from_raw(0.5, 0.5, 0.9).unwrap());
        let samples = vec![
            PoseSample::found(secs(1.0), pose),
            PoseSample::gap(secs(1.1)),
        ];
        Choreography::new(video(), FrameRate::new(10.0).unwrap(), samples).unwrap()
    }

    /// A store that cannot be written and holds nothing.
    struct BrokenStore;

    impl ChoreographyStore for BrokenStore {
        fn load(&self, _: &VideoSourceId) -> Result<Option<Choreography>, ChoreographyStoreError> {
            Ok(None)
        }

        fn save(&self, _: &VideoSourceId, _: &Choreography) -> Result<(), ChoreographyStoreError> {
            Err(ChoreographyStoreError::Unavailable("disk full".into()))
        }
    }

    #[test]
    fn maps_a_dance_segment_to_seconds() {
        let segment = DanceSegment::new(secs(2.5), secs(10.0)).unwrap();
        assert_eq!(
            serde_json::to_value(DanceSegmentDto::from(segment)).unwrap(),
            json!({ "startSecs": 2.5, "endSecs": 10.0 })
        );
    }

    #[test]
    fn maps_no_dance_segment_to_an_empty_list() {
        assert_eq!(DanceSegmentDto::all(&segments(&[])), []);
    }

    #[test]
    fn numbers_the_moves_in_timeline_order() {
        let moves = segments(&[(0.0, 2.0), (5.0, 6.0)]).moves(MoveLength::default());
        let dtos = MoveDto::all(&moves);
        let indices: Vec<_> = dtos.iter().map(|dto| dto.index).collect();
        assert_eq!(indices, [0, 1, 2]);
        assert_eq!(dtos[2].start_secs, 5.0);
        assert_eq!(dtos[2].end_secs, 6.0);
    }

    #[test]
    fn places_a_move_among_the_round_moves() {
        let moves = segments(&[(0.0, 3.0)]).moves(MoveLength::default());
        assert_eq!(MoveDto::in_round(moves[1], &moves).index, 1);
        assert_eq!(MoveDto::in_round(moves[0], &[]).index, 0);
    }

    #[test]
    fn describes_a_freshly_prepared_choreography() {
        let url = VideoUrl::parse("https://youtu.be/abc").unwrap();
        let source = VideoSourceId::from_url(&url);
        let obtained =
            obtain_choreography(&BrokenStore, &source, FrameRate::new(10.0).unwrap(), |_| {
                Ok::<_, ()>(choreography())
            })
            .unwrap();
        let prepared = PreparedChoreography::new(
            &source,
            Path::new("C:/cache/videos/download-1/video.mp4"),
            &obtained,
            &segments(&[(1.0, 20.0)]),
        );
        assert_eq!(prepared.video_source_id, source.as_str());
        assert_eq!(prepared.video_path, "C:/cache/videos/download-1/video.mp4");
        assert_eq!(prepared.duration_secs, 30.0);
        assert!(!prepared.from_store);
        assert_eq!(
            prepared.dance_segments,
            [DanceSegmentDto {
                start_secs: 1.0,
                end_secs: 20.0
            }]
        );
        assert_eq!(prepared.store_problems.len(), 1);
        assert!(prepared.store_problems[0].contains("disk full"));
    }

    #[test]
    fn serializes_every_field_in_camel_case() {
        let started = RoundStarted {
            dance_segments: vec![],
            moves: vec![],
            countdown_secs: 3.0,
            camera: CameraFormatDto {
                width: 1280,
                height: 720,
                frames_per_second: 30,
            },
        };
        assert_eq!(
            serde_json::to_value(started).unwrap(),
            json!({
                "danceSegments": [],
                "moves": [],
                "countdownSecs": 3.0,
                "camera": { "width": 1280, "height": 720, "framesPerSecond": 30 }
            })
        );
    }

    #[test]
    fn describes_the_capture_format_of_the_camera() {
        let format = CaptureFormat::new(640, 480, 15).unwrap();
        assert_eq!(
            CameraFormatDto::from(format),
            CameraFormatDto {
                width: 640,
                height: 480,
                frames_per_second: 15
            }
        );
    }

    #[test]
    fn numbers_the_cameras_in_order() {
        let cameras = CameraInfo::all(vec!["Front".into(), "USB".into()]);
        assert_eq!(
            cameras,
            [
                CameraInfo {
                    index: 0,
                    name: "Front".into()
                },
                CameraInfo {
                    index: 1,
                    name: "USB".into()
                }
            ]
        );
        assert_eq!(CameraInfo::all(Vec::new()), []);
    }
}
