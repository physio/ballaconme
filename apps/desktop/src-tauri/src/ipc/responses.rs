//! What the engine answers to the UI's commands.

use std::path::Path;

use body::{Confidence, Pose};
use choreography::{
    AnalysisOrigin, BriefCandidates, CacheEntry, CandidateSnapshot, CarriedOver, Cast,
    ChoreographyLibrary, ChoreographyStoreError, DanceSegment, DanceSegmentDetector, DanceSegments,
    LibraryEntry, Move, ObtainedCast, SnapshotHighlight, StagePosition, TrackId, VideoSourceId,
    VideoThumbnail, total_bytes,
};
use media::CaptureFormat;
use serde::{Deserialize, Serialize};

use super::{BibColourDto, KeypointDto, MirroringDto};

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

/// A pose of a candidate, for a skeleton thumbnail: keypoints only, never a video frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CandidatePoseDto {
    /// The 17 keypoints, in COCO landmark order, in normalized image coordinates of the
    /// reference video's frames.
    pub keypoints: Vec<KeypointDto>,
}

impl From<&Pose> for CandidatePoseDto {
    fn from(pose: &Pose) -> Self {
        Self {
            keypoints: pose
                .keypoints()
                .map(|(_, keypoint)| keypoint.into())
                .collect(),
        }
    }
}

/// A candidate for the reference dancer: a person tracked in the reference video.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CandidateDto {
    /// The track id, to pass to `select_reference_dancer`.
    pub track_id: u32,
    /// How long the person is on screen, in seconds.
    pub screen_time_secs: f64,
    /// Whether this is the candidate proposed as the reference dancer: the best ranked.
    pub proposed: bool,
    /// Whether this is a brief candidate, on screen too little for the video: the picker hides
    /// it until the teacher asks to show everyone. Never the proposed candidate nor the
    /// reference dancer.
    pub hidden: bool,
    /// A few poses spread over the track, in timestamp order, for an animated thumbnail.
    pub poses: Vec<CandidatePoseDto>,
    /// The track ids of the parts joined into this candidate, by the teacher or by re-linking,
    /// in increasing order, its own among them: what `separate_candidate` gives back. Empty for
    /// a candidate that joins nothing.
    pub parts: Vec<u32>,
    /// Whether re-linking joined the parts, across camera cuts, rather than the teacher. False
    /// for a candidate that joins nothing.
    pub automatic_join: bool,
    /// Where the candidate stands across the video, from left to right as the video shows it:
    /// the median x of the centre of their body box, in normalized image coordinates of the
    /// video (from 0 to its width over its height), to propose a dancer line-up. `None` when
    /// their body boxes never have an area.
    pub stage_position: Option<f32>,
    /// The detected dance segments of the candidate's choreography, before any dance trim, as
    /// they would be if the candidate were the reference dancer or a player's dancer. Empty when
    /// nothing was detected. The ready screen tells from them which players would rest for the
    /// whole round with the dance trim and dancer line-up chosen.
    pub dance_segments: Vec<DanceSegmentDto>,
}

impl CandidateDto {
    /// How many poses each candidate brings for its thumbnail, at most.
    pub const THUMBNAIL_POSES: usize = 8;

    /// Every candidate of `cast`, best first, those among `brief` hidden, placed on the stage and
    /// their dance segments detected by their keypoints reliable from `threshold` up.
    #[must_use]
    pub fn all(cast: &Cast, brief: &BriefCandidates, threshold: Confidence) -> Vec<Self> {
        let proposed = cast.proposed().id();
        let detector = DanceSegmentDetector::new(threshold);
        cast.candidates()
            .iter()
            .map(|track| Self {
                track_id: track.id().value(),
                screen_time_secs: track.screen_time(cast.sampling_rate()).as_secs_f64(),
                proposed: track.id() == proposed,
                hidden: brief.contains(track.id()),
                poses: track
                    .representative_poses(Self::THUMBNAIL_POSES)
                    .into_iter()
                    .map(CandidatePoseDto::from)
                    .collect(),
                parts: cast.join_of(track.id()).map_or_else(Vec::new, |join| {
                    join.part_ids().map(TrackId::value).collect()
                }),
                automatic_join: cast
                    .join_of(track.id())
                    .is_some_and(choreography::CandidateJoin::is_automatic),
                stage_position: StagePosition::of(track, threshold).map(StagePosition::x),
                dance_segments: cast
                    .choreography_of(track.id())
                    .map_or_else(Vec::new, |choreography| {
                        DanceSegmentDto::all(&detector.detect(&choreography))
                    }),
            })
            .collect()
    }
}

/// The store failures, in English.
fn problems(store_problems: &[ChoreographyStoreError]) -> Vec<String> {
    store_problems.iter().map(ToString::to_string).collect()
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
    /// Where the choreography came from: the choreography store, the colleagues' server, or an
    /// extraction on this computer.
    pub analysis_origin: AnalysisOriginDto,
    /// The detected dance segments of the reference dancer, in timeline order, before any
    /// dance trim. Empty when nothing was detected: the teacher must then set a dance trim to
    /// start a round.
    pub dance_segments: Vec<DanceSegmentDto>,
    /// The candidates for the reference dancer, best first. Never empty.
    pub candidates: Vec<CandidateDto>,
    /// The track id of the reference dancer: the proposed candidate, or the one the teacher
    /// chose last time for this video.
    pub reference_dancer: u32,
    /// Whether the players copy the reference dancer as they are or like a mirror: like a
    /// mirror, unless the teacher chose otherwise last time for this video.
    pub mirroring: MirroringDto,
    /// The dancer line-up of the last round of two players or more started of this video: the
    /// track id of the candidate each player followed, from player 1, possibly one and the same
    /// for everyone (the teacher chose that everyone follows the same dancer); `None` when there
    /// is none (never chosen).
    pub dancer_lineup: Option<Vec<u32>>,
    /// The choreography store failures that were worked around, in English. Informational.
    pub store_problems: Vec<String>,
    /// After `reanalyse_choreography`, which of the teacher's choices were carried over to the
    /// fresh choreography; `null` after `prepare_choreography`.
    pub carried_over: Option<CarriedOverDto>,
}

/// `reanalyse_choreography`: which of the teacher's choices were carried over to the fresh
/// choreography. The reference mirroring always is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CarriedOverDto {
    /// Whether the reference dancer was found again; if not, the proposed candidate is the
    /// reference dancer.
    pub reference_dancer: bool,
    /// How many of the teacher's candidate joins hold for the fresh candidates.
    pub joins_kept: u32,
    /// How many of the teacher's candidate joins were dropped, their parts not found again.
    pub joins_dropped: u32,
    /// How many players of the dancer line-up had their dancer dropped, not found again: they
    /// follow the reference dancer instead.
    pub player_dancers_dropped: u32,
}

impl From<CarriedOver> for CarriedOverDto {
    fn from(carried: CarriedOver) -> Self {
        let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
        Self {
            reference_dancer: carried.reference_dancer(),
            joins_kept: count(carried.joins_kept()),
            joins_dropped: count(carried.joins_dropped()),
            player_dancers_dropped: count(carried.player_dancers_dropped()),
        }
    }
}

impl PreparedChoreography {
    /// The answer for the cast `obtained` for `source`, whose local copy is at `video_path`,
    /// whose reference dancer's detected dance segments are `segments` and whose brief
    /// candidates are `brief`, keypoints being reliable from `threshold` up.
    #[must_use]
    pub fn new(
        source: &VideoSourceId,
        video_path: &Path,
        obtained: &ObtainedCast,
        segments: &DanceSegments,
        brief: &BriefCandidates,
        threshold: Confidence,
    ) -> Self {
        let cast = obtained.cast();
        Self {
            video_source_id: source.as_str().to_owned(),
            video_path: video_path.to_string_lossy().into_owned(),
            duration_secs: cast.video().duration().as_secs_f64(),
            from_store: obtained.from_store(),
            analysis_origin: obtained.origin().into(),
            dance_segments: DanceSegmentDto::all(segments),
            candidates: CandidateDto::all(cast, brief, threshold),
            reference_dancer: cast.reference_dancer().value(),
            mirroring: cast.reference_mirroring().into(),
            dancer_lineup: cast
                .dancer_lineup()
                .map(|lineup| lineup.dancers().iter().map(|id| id.value()).collect()),
            store_problems: problems(obtained.store_problems()),
            carried_over: None,
        }
    }

    /// The same answer, for a re-analysis that carried over `carried`.
    #[must_use]
    pub fn with_carried_over(mut self, carried: CarriedOver) -> Self {
        self.carried_over = Some(carried.into());
        self
    }
}

/// Where the choreography of a prepared video came from: the **analysis origin**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AnalysisOriginDto {
    /// The choreography store of this computer, with the teacher's choices.
    Store,
    /// A shared analysis downloaded from the colleagues' server: the teacher should check the
    /// reference dancer.
    Colleagues,
    /// Choreography extraction on this computer.
    Extracted,
}

impl From<AnalysisOrigin> for AnalysisOriginDto {
    fn from(origin: AnalysisOrigin) -> Self {
        match origin {
            AnalysisOrigin::Store => Self::Store,
            AnalysisOrigin::Colleagues => Self::Colleagues,
            AnalysisOrigin::Extracted => Self::Extracted,
        }
    }
}

/// `select_reference_dancer`: the reference dancer is the chosen candidate.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferenceDancerSelected {
    /// The track id of the reference dancer.
    pub reference_dancer: u32,
    /// The detected dance segments of the new reference dancer, before any dance trim. Empty
    /// when nothing was detected.
    pub dance_segments: Vec<DanceSegmentDto>,
    /// The choreography store failures met while remembering the choice, in English.
    /// Informational: the choice holds until the app closes anyway.
    pub store_problems: Vec<String>,
}

impl ReferenceDancerSelected {
    /// The answer once `cast` has its reference dancer, whose detected dance segments are
    /// `segments`, and saving it met `store_problems`.
    #[must_use]
    pub fn new(
        cast: &Cast,
        segments: &DanceSegments,
        store_problems: &[ChoreographyStoreError],
    ) -> Self {
        Self {
            reference_dancer: cast.reference_dancer().value(),
            dance_segments: DanceSegmentDto::all(segments),
            store_problems: problems(store_problems),
        }
    }
}

/// `join_candidates` and `separate_candidate`: the candidates of the prepared choreography,
/// after the teacher joined some of them or separated a joined one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CandidatesChanged {
    /// Every candidate, ranked again, best first, as `PreparedChoreography.candidates`.
    pub candidates: Vec<CandidateDto>,
    /// The track id of the reference dancer: the joined candidate when it was one of the
    /// candidates joined.
    pub reference_dancer: u32,
    /// The detected dance segments of the reference dancer, before any dance trim. Empty when
    /// nothing was detected.
    pub dance_segments: Vec<DanceSegmentDto>,
    /// The choreography store failures met while remembering the change, in English.
    /// Informational: the change holds until the video is discarded anyway.
    pub store_problems: Vec<String>,
}

impl CandidatesChanged {
    /// The answer once `cast` has its candidates changed, its reference dancer's detected dance
    /// segments being `segments`, its brief candidates `brief`, keypoints being reliable from
    /// `threshold` up, and saving it met `store_problems`.
    #[must_use]
    pub fn new(
        cast: &Cast,
        segments: &DanceSegments,
        brief: &BriefCandidates,
        threshold: Confidence,
        store_problems: &[ChoreographyStoreError],
    ) -> Self {
        Self {
            candidates: CandidateDto::all(cast, brief, threshold),
            reference_dancer: cast.reference_dancer().value(),
            dance_segments: DanceSegmentDto::all(segments),
            store_problems: problems(store_problems),
        }
    }
}

/// `select_reference_mirroring`: the players copy the reference dancer as chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReferenceMirroringSelected {
    /// The reference mirroring of the prepared choreography.
    pub mirroring: MirroringDto,
    /// The choreography store failures met while remembering the choice, in English.
    /// Informational: the choice holds until the video is discarded anyway.
    pub store_problems: Vec<String>,
}

impl ReferenceMirroringSelected {
    /// The answer once `cast` has its reference mirroring, and saving it met `store_problems`.
    #[must_use]
    pub fn new(cast: &Cast, store_problems: &[ChoreographyStoreError]) -> Self {
        Self {
            mirroring: cast.reference_mirroring().into(),
            store_problems: problems(store_problems),
        }
    }
}

/// An entry of the choreography library: what the teacher needs to recognise a stored
/// choreography and pick it again. Pose data stays in the engine, but for the signature pose;
/// the video thumbnail comes on its own, from `load_video_thumbnail`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LibraryEntryDto {
    /// The video source id, to pass to `delete_choreography`.
    pub video_source_id: String,
    /// An address the video can be downloaded from again, to pass to `prepare_choreography`.
    pub video_url: String,
    /// The title of the video, or `None` for choreographies stored before titles were kept.
    pub title: Option<String>,
    /// The signature pose of the reference dancer, to draw as a skeleton when the video has
    /// no video thumbnail, or `None` when no pose is eligible.
    pub signature_pose: Option<CandidatePoseDto>,
    /// How long the video lasts, in seconds.
    pub duration_secs: f64,
    /// How many people could be the reference dancer. At least one.
    pub candidate_count: u32,
    /// The track id of the reference dancer.
    pub reference_dancer: u32,
    /// The place of the reference dancer among the candidates, best first, from 1: the number
    /// the ready screen gives them.
    pub reference_dancer_rank: u32,
    /// How the players copy the reference dancer.
    pub mirroring: MirroringDto,
    /// How many dance segments were detected for the reference dancer.
    pub dance_segment_count: u32,
    /// When the choreography was extracted, in milliseconds since 1970-01-01 UTC (as
    /// `Date.now()`), or `None` for choreographies stored before it was kept.
    pub extracted_at: Option<u64>,
    /// When the last round of the video started, in milliseconds since 1970-01-01 UTC, or
    /// `None` when the video was never danced (or not since this date was kept).
    pub last_danced_at: Option<u64>,
    /// How many bytes the video takes in the playback cache, or `None` when it is not there:
    /// dancing a cached video needs no download.
    pub cached_bytes: Option<u64>,
}

impl LibraryEntryDto {
    /// The same entry, whose video takes `cached_bytes` in the playback cache, or is not there.
    #[must_use]
    pub fn with_cached_bytes(self, cached_bytes: Option<u64>) -> Self {
        Self {
            cached_bytes,
            ..self
        }
    }
}

impl From<&LibraryEntry> for LibraryEntryDto {
    /// The entry, its video not in the playback cache.
    fn from(entry: &LibraryEntry) -> Self {
        let count = |value: usize| u32::try_from(value).unwrap_or(u32::MAX);
        Self {
            video_source_id: entry.source().as_str().to_owned(),
            video_url: entry.video_url().as_str().to_owned(),
            title: entry.video_title().map(|title| title.as_str().to_owned()),
            signature_pose: entry.signature_pose().map(CandidatePoseDto::from),
            duration_secs: entry.duration().as_secs_f64(),
            candidate_count: count(entry.candidate_count()),
            reference_dancer: entry.reference_dancer().value(),
            reference_dancer_rank: count(entry.reference_dancer_rank()),
            mirroring: entry.reference_mirroring().into(),
            dance_segment_count: count(entry.dance_segment_count()),
            extracted_at: entry
                .extraction_time()
                .map(|time| time.unix_secs().saturating_mul(1000)),
            // At most the end of the year 9999: it never overflows.
            last_danced_at: entry
                .last_danced()
                .map(|time| time.unix_secs().saturating_mul(1000)),
            cached_bytes: None,
        }
    }
}

/// `list_choreographies`: the choreography library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ChoreographyLibraryDto {
    /// The entries in the library order: the most recently danced first, then those never
    /// danced, the most recently extracted first, and those without a date last.
    pub entries: Vec<LibraryEntryDto>,
    /// The choreography store failures met while listing, in English: entries that could not
    /// be read and are left out. Informational.
    pub store_problems: Vec<String>,
    /// How many bytes the playback cache takes, every cached video counted: what emptying it
    /// would free.
    pub playback_cache_bytes: u64,
}

impl ChoreographyLibraryDto {
    /// The `library`, with the playback cache holding `cached`.
    #[must_use]
    pub fn new(library: &ChoreographyLibrary, cached: &[CacheEntry]) -> Self {
        Self {
            entries: library
                .entries()
                .iter()
                .map(|entry| {
                    let bytes = cached
                        .iter()
                        .find(|video| video.source() == entry.source())
                        .map(CacheEntry::bytes);
                    LibraryEntryDto::from(entry).with_cached_bytes(bytes)
                })
                .collect(),
            store_problems: problems(library.problems()),
            playback_cache_bytes: total_bytes(cached),
        }
    }
}

/// `empty_playback_cache`: what emptying the playback cache freed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlaybackCacheEmptied {
    /// The bytes the deleted videos took.
    pub freed_bytes: u64,
}

impl PlaybackCacheEmptied {
    /// Emptying freed `freed_bytes`.
    #[must_use]
    pub const fn new(freed_bytes: u64) -> Self {
        Self { freed_bytes }
    }
}

/// `load_video_thumbnail`: the video thumbnail of a library entry, as the `<img>` element shows
/// it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct VideoThumbnailDto {
    /// The JPEG picture as a `data:image/jpeg;base64,…` URL, or `None` when the entry has no
    /// video thumbnail (or it cannot be read): the UI then draws the signature pose.
    pub data_url: Option<String>,
}

impl From<Option<&VideoThumbnail>> for VideoThumbnailDto {
    fn from(thumbnail: Option<&VideoThumbnail>) -> Self {
        Self {
            data_url: thumbnail.map(|thumbnail| jpeg_data_url(thumbnail.as_jpeg())),
        }
    }
}

/// Where the candidate is in their candidate snapshot, as shares of the picture's width and
/// height from its top-left corner, each in [0, 1].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SnapshotHighlightDto {
    /// The left edge.
    pub left: f32,
    /// The top edge.
    pub top: f32,
    /// The width.
    pub width: f32,
    /// The height.
    pub height: f32,
}

impl From<SnapshotHighlight> for SnapshotHighlightDto {
    fn from(highlight: SnapshotHighlight) -> Self {
        Self {
            left: highlight.left(),
            top: highlight.top(),
            width: highlight.width(),
            height: highlight.height(),
        }
    }
}

/// `load_candidate_snapshot`: the candidate snapshot of a candidate, as the `<img>` element
/// shows it. It is made from the prepared video for this answer and kept by the engine no
/// longer: the UI holds it in memory while it shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CandidateSnapshotDto {
    /// The JPEG picture as a `data:image/jpeg;base64,…` URL, or `None` when there is none (the
    /// video is no longer there, the candidate is never seen clearly, or taking it failed):
    /// the UI then draws the candidate's skeleton.
    pub data_url: Option<String>,
    /// Where the candidate is in the picture, when another candidate is close by, or `None`.
    pub highlight: Option<SnapshotHighlightDto>,
}

impl CandidateSnapshotDto {
    /// No candidate snapshot: the UI draws the skeleton.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            data_url: None,
            highlight: None,
        }
    }
}

impl From<Option<&CandidateSnapshot>> for CandidateSnapshotDto {
    fn from(snapshot: Option<&CandidateSnapshot>) -> Self {
        snapshot.map_or_else(Self::none, |snapshot| Self {
            data_url: Some(jpeg_data_url(snapshot.picture().as_jpeg())),
            highlight: snapshot.highlight().map(SnapshotHighlightDto::from),
        })
    }
}

/// `jpeg` as a `data:image/jpeg;base64,…` URL.
pub(crate) fn jpeg_data_url(jpeg: &[u8]) -> String {
    format!("data:image/jpeg;base64,{}", base64(jpeg))
}

/// `bytes` in standard Base64 (RFC 4648, section 4), with padding.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let at = |index: usize| u32::from(group.get(index).copied().unwrap_or(0));
        let bits = (at(0) << 16) | (at(1) << 8) | at(2);
        let symbols = group.len() + 1;
        for position in 0..4 {
            if position < symbols {
                let index = usize::try_from((bits >> (18 - 6 * position)) & 0x3F).unwrap_or(0);
                text.push(char::from(ALPHABET[index]));
            } else {
                text.push('=');
            }
        }
    }
    text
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
    /// How many players dance, from 1 to 4. Player `n` dances in the `n`-th zone from the
    /// left of the players' view, the camera image mirrored.
    pub players: u8,
    /// The bib colour of each player, from player 1, when they are identified by bib colour,
    /// or `None` when they are identified by zone.
    pub bibs: Option<Vec<BibColourDto>>,
    /// The format the camera films at. Keypoints are in normalized image coordinates: x runs
    /// from 0 to `width / height` and y from 0 to 1.
    pub camera: CameraFormatDto,
    /// The choreography store failures met while remembering the round's dancer line-up, in
    /// English. Informational: the line-up holds until the video is discarded anyway.
    pub store_problems: Vec<String>,
    /// The resting players, by player index from 0, in increasing order: those whose dancer
    /// does not dance in the round (not inside the dance trim, or never), who rest for the
    /// whole round, with no move outcome. Empty when every player dances.
    pub resting_players: Vec<u8>,
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use body::{Keypoint, Pose};
    use choreography::{
        CacheTime, ChoreographyStore, DanceSegmentDetector, ExtractionTime, FrameRate, LastDanced,
        MoveLength, PersonTrack, ReferenceMirroring, ScreenTimeThreshold, StoredCasts, Timestamp,
        TrackId, TrackStitching, VideoInfo, VideoTitle, VideoUrl, choreography_library,
        obtain_cast,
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

    fn pose(x: f32) -> Pose {
        Pose::from_fn(|_| Keypoint::from_raw(x, 0.5, 0.9).unwrap())
    }

    /// A cast of two candidates: track 4, seen in 12 frames, then track 1, seen once.
    fn cast() -> Cast {
        let timeline: Vec<Timestamp> = (0..20_u32)
            .map(|index| secs(1.0 + f64::from(index) / 10.0))
            .collect();
        let dancer = PersonTrack::new(
            TrackId::new(4),
            (0..12_u8)
                .map(|index| (timeline[usize::from(index)], pose(f32::from(index) / 100.0)))
                .collect(),
        )
        .unwrap();
        let other = PersonTrack::new(TrackId::new(1), vec![(timeline[15], pose(1.5))]).unwrap();
        Cast::new(
            video(),
            FrameRate::new(10.0).unwrap(),
            timeline,
            vec![dancer, other],
        )
        .unwrap()
    }

    /// A store that cannot be written and holds nothing.
    struct BrokenStore;

    impl ChoreographyStore for BrokenStore {
        fn load(&self, _: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError> {
            Ok(None)
        }

        fn save(&self, _: &VideoSourceId, _: &Cast) -> Result<(), ChoreographyStoreError> {
            Err(ChoreographyStoreError::Unavailable("disk full".into()))
        }

        fn list(&self) -> Result<StoredCasts, ChoreographyStoreError> {
            Err(ChoreographyStoreError::Unavailable("disk unplugged".into()))
        }

        fn delete(&self, _: &VideoSourceId) -> Result<(), ChoreographyStoreError> {
            Err(ChoreographyStoreError::Unavailable("read-only".into()))
        }

        fn save_thumbnail(
            &self,
            _: &VideoSourceId,
            _: &VideoThumbnail,
        ) -> Result<(), ChoreographyStoreError> {
            Err(ChoreographyStoreError::Unavailable("disk full".into()))
        }

        fn load_thumbnail(
            &self,
            _: &VideoSourceId,
        ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError> {
            Err(ChoreographyStoreError::Unavailable("disk unplugged".into()))
        }
    }

    /// A store listing `casts`.
    struct ListedStore(Vec<(VideoSourceId, Cast)>);

    impl ChoreographyStore for ListedStore {
        fn load(&self, _: &VideoSourceId) -> Result<Option<Cast>, ChoreographyStoreError> {
            Ok(None)
        }

        fn save(&self, _: &VideoSourceId, _: &Cast) -> Result<(), ChoreographyStoreError> {
            Ok(())
        }

        fn list(&self) -> Result<StoredCasts, ChoreographyStoreError> {
            Ok(StoredCasts::new(self.0.clone(), Vec::new()))
        }

        fn delete(&self, _: &VideoSourceId) -> Result<(), ChoreographyStoreError> {
            Ok(())
        }

        fn save_thumbnail(
            &self,
            _: &VideoSourceId,
            _: &VideoThumbnail,
        ) -> Result<(), ChoreographyStoreError> {
            Ok(())
        }

        fn load_thumbnail(
            &self,
            _: &VideoSourceId,
        ) -> Result<Option<VideoThumbnail>, ChoreographyStoreError> {
            Ok(None)
        }
    }

    fn threshold() -> Confidence {
        Confidence::new(0.3).unwrap()
    }

    fn detector() -> DanceSegmentDetector {
        DanceSegmentDetector::new(threshold())
    }

    /// The brief candidates of `cast`, by the default screen time threshold.
    fn brief(cast: &Cast) -> BriefCandidates {
        BriefCandidates::of(cast, detector(), ScreenTimeThreshold::default())
    }

    fn stitching() -> TrackStitching {
        TrackStitching::new(body::Confidence::new(0.3).unwrap())
    }

    #[test]
    fn describes_a_library_entry_with_everything_the_teacher_recognises() {
        let source =
            VideoSourceId::from_url(&VideoUrl::parse("https://youtu.be/abcdefghijk").unwrap());
        let mut cast = cast()
            .with_video_title(Some(VideoTitle::new("Kids group dance").unwrap()))
            .with_extraction_time(Some(ExtractionTime::from_unix_secs(1_798_000_000)))
            .with_last_danced(Some(LastDanced::from_unix_secs(1_798_600_000).unwrap()))
            .with_reference_mirroring(ReferenceMirroring::AsIs);
        cast.choose_reference_dancer(TrackId::new(1)).unwrap();
        let library = choreography_library(
            &ListedStore(vec![(source.clone(), cast)]),
            detector(),
            &stitching(),
            ScreenTimeThreshold::default(),
        );
        let cached = [CacheEntry::new(
            source,
            73_400_320,
            CacheTime::from_unix_secs(1_798_600_000),
        )];
        let dto = ChoreographyLibraryDto::new(&library, &cached);
        assert_eq!(dto.store_problems, Vec::<String>::new());
        assert_eq!(dto.playback_cache_bytes, 73_400_320);
        assert_eq!(
            serde_json::to_value(&dto.entries[0]).unwrap(),
            json!({
                "videoSourceId": "youtube:abcdefghijk",
                "videoUrl": "https://www.youtube.com/watch?v=abcdefghijk",
                "title": "Kids group dance",
                "signaturePose": null,
                "durationSecs": 30.0,
                "candidateCount": 2,
                "referenceDancer": 1,
                "referenceDancerRank": 2,
                "mirroring": "asIs",
                "danceSegmentCount": 0,
                "extractedAt": 1_798_000_000_000_u64,
                "lastDancedAt": 1_798_600_000_000_u64,
                "cachedBytes": 73_400_320
            })
        );
    }

    #[test]
    fn describes_an_entry_stored_before_titles_and_dates_with_nulls() {
        let source =
            VideoSourceId::from_url(&VideoUrl::parse("https://example.com/dance.mp4").unwrap());
        let library = choreography_library(
            &ListedStore(vec![(source, cast())]),
            detector(),
            &stitching(),
            ScreenTimeThreshold::default(),
        );
        let value = serde_json::to_value(LibraryEntryDto::from(&library.entries()[0])).unwrap();
        assert_eq!(value["title"], json!(null));
        assert_eq!(value["extractedAt"], json!(null));
        assert_eq!(value["lastDancedAt"], json!(null), "never danced");
        assert_eq!(value["videoUrl"], json!("https://example.com/dance.mp4"));
        assert_eq!(value["referenceDancerRank"], json!(1));
        assert_eq!(value["mirroring"], json!("mirrored"));
        assert_eq!(value["cachedBytes"], json!(null), "not cached");
    }

    #[test]
    fn marks_only_the_cached_entries_and_counts_every_cached_video() {
        let source = |url: &str| VideoSourceId::from_url(&VideoUrl::parse(url).unwrap());
        let cached_one = source("https://example.com/cached.mp4");
        let not_cached = source("https://example.com/not-cached.mp4");
        let library = choreography_library(
            &ListedStore(vec![(cached_one.clone(), cast()), (not_cached, cast())]),
            detector(),
            &stitching(),
            ScreenTimeThreshold::default(),
        );
        let used = CacheTime::from_unix_secs(1_798_000_000);
        let cached = [
            CacheEntry::new(cached_one, 1_000, used),
            // A cached video whose library entry was deleted still takes space.
            CacheEntry::new(source("https://example.com/deleted.mp4"), 500, used),
        ];
        let dto = ChoreographyLibraryDto::new(&library, &cached);
        let mut flags: Vec<(String, Option<u64>)> = dto
            .entries
            .iter()
            .map(|entry| (entry.video_source_id.clone(), entry.cached_bytes))
            .collect();
        flags.sort();
        assert_eq!(
            flags,
            [
                ("url:https://example.com/cached.mp4".to_owned(), Some(1_000)),
                ("url:https://example.com/not-cached.mp4".to_owned(), None),
            ]
        );
        assert_eq!(dto.playback_cache_bytes, 1_500);
    }

    #[test]
    fn counts_no_space_for_an_empty_playback_cache() {
        let library = choreography_library(
            &ListedStore(vec![(
                VideoSourceId::from_url(&VideoUrl::parse("https://example.com/a.mp4").unwrap()),
                cast(),
            )]),
            detector(),
            &stitching(),
            ScreenTimeThreshold::default(),
        );
        let dto = ChoreographyLibraryDto::new(&library, &[]);
        assert_eq!(dto.entries[0].cached_bytes, None);
        assert_eq!(dto.playback_cache_bytes, 0);
    }

    #[test]
    fn tells_the_space_freed_by_emptying_the_playback_cache() {
        assert_eq!(
            serde_json::to_value(PlaybackCacheEmptied::new(1_234_567_890)).unwrap(),
            json!({ "freedBytes": 1_234_567_890_u64 })
        );
        assert_eq!(
            serde_json::to_value(PlaybackCacheEmptied::new(0)).unwrap(),
            json!({ "freedBytes": 0 })
        );
    }

    /// A pose with distinct keypoints, its shoulders above its hips: eligible as a signature
    /// pose.
    fn standing(x: f32) -> Pose {
        Pose::from_fn(|landmark| {
            let step = f32::from(u8::try_from(landmark.index()).unwrap()) * 0.05;
            Keypoint::from_raw(x + step * 0.2, 0.1 + step, 0.9).unwrap()
        })
    }

    #[test]
    fn describes_the_signature_pose_of_a_library_entry_as_keypoints() {
        let source =
            VideoSourceId::from_url(&VideoUrl::parse("https://example.com/dance.mp4").unwrap());
        let track = PersonTrack::new(TrackId::new(0), vec![(secs(1.0), standing(0.5))]).unwrap();
        let cast = Cast::new(
            video(),
            FrameRate::new(10.0).unwrap(),
            vec![secs(1.0)],
            vec![track],
        )
        .unwrap();
        let library = choreography_library(
            &ListedStore(vec![(source, cast)]),
            detector(),
            &stitching(),
            ScreenTimeThreshold::default(),
        );
        let dto = LibraryEntryDto::from(&library.entries()[0]);
        assert_eq!(
            dto.signature_pose,
            Some(CandidatePoseDto::from(&standing(0.5)))
        );
        let value = serde_json::to_value(&dto).unwrap();
        let keypoints = value["signaturePose"]["keypoints"].as_array().unwrap();
        assert_eq!(keypoints.len(), 17);
        assert_eq!(
            keypoints[0],
            json!({ "x": 0.5_f32, "y": 0.1_f32, "confidence": 0.9_f32 })
        );
    }

    #[test]
    fn encodes_bytes_in_standard_base64_with_padding() {
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "Zg=="),
            (b"fo", "Zm8="),
            (b"foo", "Zm9v"),
            (b"foob", "Zm9vYg=="),
            (b"fooba", "Zm9vYmE="),
            (b"foobar", "Zm9vYmFy"),
            (&[0xFB, 0xFF], "+/8="),
            (&[0x00, 0x00, 0x00], "AAAA"),
        ] {
            assert_eq!(base64(bytes), text, "{bytes:?}");
        }
    }

    #[test]
    fn gives_a_video_thumbnail_as_a_jpeg_data_url() {
        let mut jpeg = vec![
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0xB4, 0x01, 0x40,
        ];
        jpeg.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        let thumbnail = VideoThumbnail::from_jpeg(jpeg.clone()).unwrap();
        let dto = VideoThumbnailDto::from(Some(&thumbnail));
        assert_eq!(
            dto.data_url,
            Some(format!("data:image/jpeg;base64,{}", base64(&jpeg)))
        );
        assert!(
            dto.data_url
                .unwrap()
                .starts_with("data:image/jpeg;base64,/9j/")
        );
    }

    #[test]
    fn gives_a_candidate_snapshot_as_a_jpeg_data_url_with_its_highlight() {
        // A JPEG header of 180×240 pixels, not a picture of any video.
        let mut jpeg = vec![
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08, 0x00, 0xF0, 0x00, 0xB4,
        ];
        jpeg.extend([0x01, 0x01, 0x11, 0x00, 0xFF, 0xD9]);
        let picture = choreography::SnapshotPicture::from_jpeg(jpeg.clone()).unwrap();
        let alone = CandidateSnapshot::new(picture.clone(), None);
        assert_eq!(
            serde_json::to_value(CandidateSnapshotDto::from(Some(&alone))).unwrap(),
            json!({
                "dataUrl": format!("data:image/jpeg;base64,{}", base64(&jpeg)),
                "highlight": null,
            })
        );
        let frame = choreography::FrameSize::new(1280, 720).unwrap();
        let crop = choreography::SnapshotCrop::new(frame, 360, 0, 360, 720).unwrap();
        let pose = Pose::from_fn(|landmark| {
            let (x, y) = if landmark.index() % 2 == 0 {
                (0.625, 0.25)
            } else {
                (0.875, 0.75)
            };
            Keypoint::from_raw(x, y, 0.9).unwrap()
        });
        let body_box = body::BodyBox::of(&pose, body::Confidence::new(0.5).unwrap()).unwrap();
        let highlight = SnapshotHighlight::of(body_box, crop, frame);
        let crowded = CandidateSnapshot::new(picture, highlight);
        // The body box (x 0.625 to 0.875, y 0.25 to 0.75), grown by 0.04 on every side, in a
        // crop spanning x 0.5 to 1 and y 0 to 1.
        let wire = serde_json::to_value(CandidateSnapshotDto::from(Some(&crowded))).unwrap();
        for (side, expected) in [
            ("left", 0.17),
            ("top", 0.21),
            ("width", 0.66),
            ("height", 0.58),
        ] {
            let value = wire["highlight"][side].as_f64().unwrap();
            assert!((value - expected).abs() < 1e-5, "{side}: {value}");
        }
    }

    #[test]
    fn gives_null_without_a_candidate_snapshot() {
        assert_eq!(
            serde_json::to_value(CandidateSnapshotDto::from(None)).unwrap(),
            json!({ "dataUrl": null, "highlight": null })
        );
        assert_eq!(
            CandidateSnapshotDto::from(None),
            CandidateSnapshotDto::none()
        );
    }

    #[test]
    fn gives_null_for_an_entry_without_a_video_thumbnail() {
        assert_eq!(
            serde_json::to_value(VideoThumbnailDto::from(None)).unwrap(),
            json!({ "dataUrl": null })
        );
    }

    #[test]
    fn describes_an_empty_library_with_the_store_problems() {
        let dto = ChoreographyLibraryDto::new(
            &choreography_library(
                &BrokenStore,
                detector(),
                &stitching(),
                ScreenTimeThreshold::default(),
            ),
            &[],
        );
        assert_eq!(
            serde_json::to_value(dto).unwrap(),
            json!({
                "entries": [],
                "storeProblems": ["the choreography storage is not available: disk unplugged"],
                "playbackCacheBytes": 0
            })
        );
    }

    #[test]
    fn saturates_an_extraction_time_too_far_in_the_future_for_milliseconds() {
        let source =
            VideoSourceId::from_url(&VideoUrl::parse("https://example.com/dance.mp4").unwrap());
        let cast = cast().with_extraction_time(Some(ExtractionTime::from_unix_secs(u64::MAX)));
        let library = choreography_library(
            &ListedStore(vec![(source, cast)]),
            detector(),
            &stitching(),
            ScreenTimeThreshold::default(),
        );
        assert_eq!(
            LibraryEntryDto::from(&library.entries()[0]).extracted_at,
            Some(u64::MAX)
        );
    }

    #[test]
    fn gives_the_latest_last_danced_date_in_milliseconds_exactly() {
        let source =
            VideoSourceId::from_url(&VideoUrl::parse("https://example.com/dance.mp4").unwrap());
        let cast = cast().with_last_danced(Some(LastDanced::LATEST));
        let library = choreography_library(
            &ListedStore(vec![(source, cast)]),
            detector(),
            &stitching(),
            ScreenTimeThreshold::default(),
        );
        assert_eq!(
            LibraryEntryDto::from(&library.entries()[0]).last_danced_at,
            Some(253_402_300_799_000),
            "9999-12-31T23:59:59Z"
        );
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
        let obtained = obtain_cast(
            &BrokenStore,
            &source,
            FrameRate::new(10.0).unwrap(),
            None,
            &stitching(),
            None,
            |_| Ok::<_, ()>(cast()),
        )
        .unwrap();
        let prepared = PreparedChoreography::new(
            &source,
            Path::new("C:/cache/videos/download-1/video.mp4"),
            &obtained,
            &segments(&[(1.0, 20.0)]),
            &brief(obtained.cast()),
            threshold(),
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
        assert_eq!(prepared.reference_dancer, 4);
        assert_eq!(prepared.mirroring, MirroringDto::Mirrored);
        assert_eq!(prepared.candidates.len(), 2);
        assert_eq!(prepared.store_problems.len(), 1);
        assert!(prepared.store_problems[0].contains("disk full"));
        assert_eq!(prepared.carried_over, None, "nothing was carried over");
        let reanalysed = prepared.with_carried_over(CarriedOver::new(false, 2, 1));
        assert_eq!(
            reanalysed.carried_over,
            Some(CarriedOverDto {
                reference_dancer: false,
                joins_kept: 2,
                joins_dropped: 1,
                player_dancers_dropped: 0,
            })
        );
    }

    #[test]
    fn counts_carried_over_joins_up_to_the_largest_number_the_ui_reads() {
        let carried = CarriedOverDto::from(CarriedOver::new(true, 0, usize::MAX));
        assert!(carried.reference_dancer);
        assert_eq!(carried.joins_kept, 0);
        assert_eq!(carried.joins_dropped, u32::MAX);
        assert_eq!(
            serde_json::to_value(carried).unwrap(),
            json!({
                "referenceDancer": true,
                "joinsKept": 0,
                "joinsDropped": u32::MAX,
                "playerDancersDropped": 0
            })
        );
    }

    #[test]
    fn describes_the_candidates_best_first_with_thumbnail_poses() {
        let candidates = CandidateDto::all(&cast(), &brief(&cast()), threshold());
        let ids: Vec<u32> = candidates
            .iter()
            .map(|candidate| candidate.track_id)
            .collect();
        assert_eq!(ids, [4, 1]);
        assert!(candidates[0].proposed);
        assert!(!candidates[1].proposed);
        assert!(!candidates[0].hidden);
        assert!(
            candidates[1].hidden,
            "seen for 0.1 s of a 30 s video, it is brief"
        );
        assert!((candidates[0].screen_time_secs - 1.2).abs() < 1e-9);
        assert!((candidates[1].screen_time_secs - 0.1).abs() < 1e-9);
        assert_eq!(candidates[0].poses.len(), CandidateDto::THUMBNAIL_POSES);
        assert_eq!(candidates[1].poses.len(), 1);
        assert!(
            candidates[0]
                .poses
                .iter()
                .all(|pose| pose.keypoints.len() == 17)
        );
        assert_eq!(candidates[1].poses[0].keypoints[0].x, 1.5);
    }

    #[test]
    fn keeps_marking_the_proposed_candidate_after_another_choice() {
        let mut cast = cast();
        cast.choose_reference_dancer(TrackId::new(1)).unwrap();
        let candidates = CandidateDto::all(&cast, &brief(&cast), threshold());
        assert!(candidates[0].proposed);
        assert!(
            !candidates[1].hidden,
            "the reference dancer is never hidden, however brief"
        );
        let selected = ReferenceDancerSelected::new(
            &cast,
            &segments(&[]),
            &[ChoreographyStoreError::Unavailable("disk full".into())],
        );
        assert_eq!(selected.reference_dancer, 1);
        assert_eq!(selected.dance_segments, []);
        assert_eq!(
            selected.store_problems,
            ["the choreography storage is not available: disk full"]
        );
    }

    #[test]
    fn describes_the_reference_mirroring_the_teacher_chose() {
        let url = VideoUrl::parse("https://youtu.be/abc").unwrap();
        let source = VideoSourceId::from_url(&url);
        let as_is = cast().with_reference_mirroring(ReferenceMirroring::AsIs);
        let obtained = obtain_cast(
            &BrokenStore,
            &source,
            FrameRate::new(10.0).unwrap(),
            None,
            &stitching(),
            None,
            |_| Ok::<_, ()>(as_is.clone()),
        )
        .unwrap();
        let prepared = PreparedChoreography::new(
            &source,
            Path::new("C:/cache/videos/download-1/video.mp4"),
            &obtained,
            &segments(&[]),
            &brief(obtained.cast()),
            threshold(),
        );
        assert_eq!(prepared.mirroring, MirroringDto::AsIs);
        assert_eq!(
            serde_json::to_value(&prepared).unwrap()["mirroring"],
            json!("asIs")
        );

        let selected = ReferenceMirroringSelected::new(&as_is, &[]);
        assert_eq!(selected.mirroring, MirroringDto::AsIs);
        assert_eq!(selected.store_problems, Vec::<String>::new());
        let mirrored = ReferenceMirroringSelected::new(
            &cast(),
            &[ChoreographyStoreError::Unavailable("disk full".into())],
        );
        assert_eq!(
            serde_json::to_value(mirrored).unwrap(),
            json!({
                "mirroring": "mirrored",
                "storeProblems": ["the choreography storage is not available: disk full"]
            })
        );
    }

    #[test]
    fn serializes_a_candidate_in_camel_case() {
        let value =
            serde_json::to_value(&CandidateDto::all(&cast(), &brief(&cast()), threshold())[1])
                .unwrap();
        assert_eq!(
            value,
            json!({
                "trackId": 1,
                "screenTimeSecs": 0.1,
                "proposed": false,
                "hidden": true,
                "poses": [{ "keypoints": vec![json!({ "x": 1.5, "y": 0.5, "confidence": 0.9_f32 }); 17] }],
                "parts": [],
                "automaticJoin": false,
                "stagePosition": null,
                "danceSegments": []
            })
        );
    }

    #[test]
    fn tells_the_parts_of_a_joined_candidate_and_the_candidates_changed() {
        let joined = choreography::CandidateJoining::new(body::Confidence::new(0.3).unwrap())
            .join(&cast(), &[TrackId::new(1), TrackId::new(4)])
            .unwrap();
        let changed = CandidatesChanged::new(
            &joined,
            &segments(&[(1.0, 2.0)]),
            &brief(&joined),
            threshold(),
            &[ChoreographyStoreError::Unavailable("disk full".into())],
        );
        assert_eq!(changed.candidates.len(), 1);
        assert_eq!(changed.candidates[0].track_id, 1);
        assert_eq!(changed.candidates[0].parts, vec![1, 4]);
        assert!(!changed.candidates[0].automatic_join, "the teacher's");
        assert!((changed.candidates[0].screen_time_secs - 1.3).abs() < 1e-9);
        assert_eq!(changed.reference_dancer, 1);
        assert_eq!(changed.dance_segments.len(), 1);
        assert_eq!(
            changed.store_problems,
            vec!["the choreography storage is not available: disk full".to_owned()]
        );
        let value = serde_json::to_value(&changed).unwrap();
        assert_eq!(value["candidates"][0]["parts"], json!([1, 4]));
        assert_eq!(value["referenceDancer"], json!(1));

        let plain =
            CandidatesChanged::new(&cast(), &segments(&[]), &brief(&cast()), threshold(), &[]);
        assert!(
            plain
                .candidates
                .iter()
                .all(|candidate| candidate.parts.is_empty())
        );
        assert_eq!(plain.dance_segments, Vec::new());
        assert_eq!(plain.store_problems, Vec::<String>::new());
    }

    #[test]
    fn serializes_every_field_in_camel_case() {
        let started = RoundStarted {
            dance_segments: vec![],
            moves: vec![],
            countdown_secs: 3.0,
            players: 2,
            bibs: Some(vec![BibColourDto::Green, BibColourDto::Red]),
            camera: CameraFormatDto {
                width: 1280,
                height: 720,
                frames_per_second: 30,
            },
            store_problems: Vec::new(),
            resting_players: vec![1],
        };
        assert_eq!(
            serde_json::to_value(started).unwrap(),
            json!({
                "danceSegments": [],
                "moves": [],
                "countdownSecs": 3.0,
                "players": 2,
                "bibs": ["green", "red"],
                "camera": { "width": 1280, "height": 720, "framesPerSecond": 30 },
                "storeProblems": [],
                "restingPlayers": [1]
            })
        );
    }

    #[test]
    fn sends_null_bibs_for_players_identified_by_zone() {
        let started = RoundStarted {
            dance_segments: vec![],
            moves: vec![],
            countdown_secs: 0.0,
            players: 1,
            bibs: None,
            camera: CameraFormatDto {
                width: 640,
                height: 480,
                frames_per_second: 15,
            },
            store_problems: Vec::new(),
            resting_players: Vec::new(),
        };
        assert_eq!(serde_json::to_value(started).unwrap()["bibs"], json!(null));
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
