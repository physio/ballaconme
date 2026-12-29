//! The IPC contract between the UI and the engine. See `docs/ipc.md`.
//!
//! Wire conventions, shared with the TypeScript types in `apps/desktop/src/ipc/contract.ts`:
//! - command names are `snake_case`, everything inside a payload is `camelCase`;
//! - unions are objects tagged by a `type` field;
//! - times are seconds, as JSON numbers, in fields whose names end in `Secs`;
//! - optional request fields may be left out; response and event fields are always present,
//!   with `null` when there is no value;
//! - only poses, judgements and scores cross the boundary, never a camera image; the only
//!   pictures that do are the video thumbnail the video site published (for a library entry, the
//!   video being prepared or a dance of the community library) and the candidate snapshots cut
//!   from the prepared reference video, held in memory only.
//!
//! The Rust tests write a sample of every command, event and error to
//! `apps/desktop/src/ipc/contract.fixtures.ts`, which the TypeScript type check verifies
//! against `contract.ts`: the two sides cannot drift apart unnoticed.

mod colleagues;
mod command_names;
mod community;
mod error;
mod events;
#[cfg(test)]
mod fixtures;
mod requests;
mod responses;
mod sink;
mod updates;

pub use colleagues::{
    ColleaguesServerDto, ConnectColleaguesServerRequest, ServerStatusDto, SetAnalysisSharingRequest,
};
pub use command_names::COMMAND_NAMES;
pub use community::{
    CommunityDanceDto, CommunityDancesDto, ListCommunityDancesRequest,
    LoadCommunityThumbnailRequest, MAX_SEARCH_CHARS,
};
pub use error::{ErrorCode, IpcError};
pub use events::{
    BestMomentDto, JudgementDto, KEYPOINTS_PER_PERSON, KeypointDto, PersonDto, PreparationProgress,
    RoundEventDto, ScorecardDto, TimedPoseDto,
};
pub use requests::{
    BibColourDto, DanceTrimRequest, DeleteChoreographyRequest, JoinCandidatesRequest,
    LoadCandidateSnapshotRequest, LoadVideoThumbnailRequest, MirroringDto, PlaybackReport,
    PrepareChoreographyRequest, ReanalyseChoreographyRequest, RoundSettingsRequest,
    SelectReferenceDancerRequest, SelectReferenceMirroringRequest, SeparateCandidateRequest,
    StartRoundRequest,
};
pub use responses::{
    AnalysisOriginDto, CameraFormatDto, CameraInfo, CandidateDto, CandidatePoseDto,
    CandidateSnapshotDto, CandidatesChanged, CarriedOverDto, ChoreographyLibraryDto,
    DanceSegmentDto, LibraryEntryDto, MoveDto, PlaybackCacheEmptied, PreparedChoreography,
    ReferenceDancerSelected, ReferenceMirroringSelected, RoundStarted, SnapshotHighlightDto,
    VideoThumbnailDto,
};
#[cfg(test)]
pub use sink::RecordingSink;
pub use sink::{EventSink, SinkClosed};
pub use updates::{MAX_NOTES_CHARS, UpdateCheck, UpdateProgress};
