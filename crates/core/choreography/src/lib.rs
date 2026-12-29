//! Choreography bounded context.
//!
//! Turns a reference video into a choreography: reference videos, person tracking, the cast
//! with its reference dancer and reference mirroring, choreographies, dance segments and moves,
//! and the choreography library of stored casts, with their video thumbnails and signature poses,
//! the candidate snapshots the teacher recognises the candidates by, the candidate joins the
//! teacher makes of candidates that are one person, the camera cuts and the clothing signatures
//! that re-link the person tracks of one person across them, and the dancer line-up that gives
//! each player their own dancer, and when each video was last danced, and the policy of the
//! playback cache that keeps downloaded videos for a while, and the shared analyses that the
//! colleagues' server keeps, with their analysis profiles and keys, and the community library.
//! See `docs/domain.md`.
//!
//! This crate is pure. Downloading and decoding videos, estimating poses, storing
//! choreographies and reaching the colleagues' server are reached through ports implemented in
//! `crates/adapters`.

mod analysis_profile;
mod appearance;
mod assignment;
mod brief_candidates;
mod camera_cut;
mod cancellation;
mod candidate_join;
mod candidate_snapshot;
mod candidates;
mod cast;
mod cast_assembly;
mod choice_carry_over;
mod choreography;
mod choreography_store;
mod clothing;
mod community_library;
mod dance_detection;
mod dance_move;
mod dance_segment;
mod dancer_lineup;
mod duplicate_pose;
mod extraction;
mod extraction_time;
mod frame_decoder;
mod jpeg;
mod last_danced;
mod library;
mod merged_pose;
mod playback_cache;
mod pose_distance;
mod reference_mirroring;
mod relinking;
mod shared_analyses;
mod shared_analysis;
mod signature_pose;
mod snapshot_plan;
mod stage_position;
mod stitching;
mod swap_repair;
#[cfg(test)]
mod test_support;
mod timeline;
mod tracking;
mod video_source;
mod video_source_id;
mod video_thumbnail;
mod video_title;
mod video_url;

pub use analysis_profile::{
    ANALYSIS_REVISION, AnalysisKey, AnalysisProfile, AnalysisProfileError, DigestError,
    ModelIdentity, ModelIdentityError, NotShareable, ProfileId, Sha256Digest,
};
pub use appearance::AppearanceSampler;
pub use brief_candidates::{
    BriefCandidates, ScreenTimeThreshold, ScreenTimeThresholdError, dance_time,
};
pub use camera_cut::{
    CameraCuts, CameraCutsError, CutDetection, CutLimits, CutLimitsError, EmptyFrameHistogram,
    FrameHistogram,
};
pub use cancellation::Cancellation;
pub use candidate_join::{CandidateJoin, CandidateJoinError, CandidateJoining};
pub use candidate_snapshot::{
    CandidateSnapshot, SNAPSHOT_PICTURE_HEIGHT, SnapshotError, SnapshotPicture,
    SnapshotPictureError, SnapshotTaker, take_candidate_snapshot,
};
pub use candidates::{CandidateAssessment, CandidateRanking};
pub use cast::{Cast, CastError, PersonTrack, TrackId};
pub use cast_assembly::{CastAssembly, ObservedFrame, ObservedPerson};
pub use choice_carry_over::{CarriedOver, CarryOverLimits, CarryOverLimitsError, ChoiceCarryOver};
pub use choreography::{Choreography, ChoreographyError, PoseSample};
pub use choreography_store::{
    AnalysisOrigin, ChoreographyStore, ChoreographyStoreError, ObtainedCast, ReanalysedCast,
    StoredCasts, obtain_cast, reanalyse_cast,
};
pub use clothing::{
    ClothingColour, ClothingColourError, ClothingSample, ClothingSignature, SignaturePart,
};
pub use community_library::{
    CommunityEntry, CommunityEntryError, CommunityLibrary, CommunityPage, CommunityPageError,
    CommunityQuery, CommunityQueryError, CommunitySearch, ShareDate, ShareDateError,
    community_library, fold_for_search,
};
pub use dance_detection::{DanceDetectionError, DanceSegmentDetector, MotionEnergy};
pub use dance_move::{Move, MoveLength, MoveLengthError};
pub use dance_segment::{
    DanceSegment, DanceSegmentError, DanceSegments, DanceTrim, DanceTrimError,
};
pub use dancer_lineup::{DancerLineup, DancerLineupError};
pub use duplicate_pose::{DuplicatePoses, WeakDuplicateLimits, WeakDuplicateLimitsError};
pub use extraction::{
    ChoreographyExtractor, DEFAULT_SAMPLING_FPS, ExtractionError, ExtractionProgress,
};
pub use extraction_time::ExtractionTime;
pub use frame_decoder::{DecodedFrame, FrameDecoder, FrameDecoderError, VideoInfo};
pub use last_danced::{LastDanced, LastDancedError};
pub use library::{ChoreographyLibrary, LibraryEntry, choreography_library};
pub use merged_pose::{MergedPoseLimits, MergedPoseLimitsError, MergedPoses};
pub use playback_cache::{
    CacheCleanUp, CacheEntry, CacheLimits, CacheLimitsError, CacheTime, total_bytes,
};
pub use reference_mirroring::ReferenceMirroring;
pub use relinking::{RelinkLimits, RelinkLimitsError, TrackRelinking};
pub use shared_analyses::{
    ColleaguesLookup, ShareAnalysisError, Shared, SharedAnalyses, SharedAnalysesError,
    share_analysis,
};
pub use shared_analysis::{AnalysisMisfit, SharedAnalysis, SharedAnalysisError, TeacherChoice};
pub use signature_pose::{SIGNATURE_MAX_REACH, SIGNATURE_MIN_RELIABLE_KEYPOINTS, signature_pose};
pub use snapshot_plan::{
    FrameSize, FrameSizeError, SNAPSHOT_ASPECT, SNAPSHOT_EDGE_MARGIN, SNAPSHOT_HIGHLIGHT_PAD,
    SNAPSHOT_MARGIN, SNAPSHOT_MAX_COVER, SNAPSHOT_MIN_HEIGHT, SNAPSHOT_MIN_RELIABLE_KEYPOINTS,
    SnapshotCrop, SnapshotCropError, SnapshotHighlight, SnapshotMoment, SnapshotPlan,
};
pub use stage_position::StagePosition;
pub use stitching::{StitchedTracks, StitchingLimits, StitchingLimitsError, TrackStitching};
pub use swap_repair::{RepairedSwap, SwapLimits, SwapLimitsError, SwapRepair};
pub use timeline::{FrameRate, TimelineError, Timestamp};
pub use tracking::{ClaimRatio, ClaimRatioError, HoldLimit, HoldLimitError, PersonTracker};
pub use video_source::{DownloadProgress, VideoSource, VideoSourceError};
pub use video_source_id::{VideoSourceId, VideoSourceIdError};
pub use video_thumbnail::{VideoThumbnail, VideoThumbnailError};
pub use video_title::{VideoTitle, VideoTitleError};
pub use video_url::{VideoUrl, VideoUrlError};
