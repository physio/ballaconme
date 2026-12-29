//! The engine's flows, with fake ports and real threads.

use core::time::Duration;
use std::sync::Arc;
use std::thread;

use body::{Confidence, PoseEstimatorError};
use choreography::{
    ChoreographyStoreError, ExtractionTime, VideoSourceError, VideoSourceId, VideoTitle,
};
use media::{LiveSettings, SystemMonotonicClock};
use session::CameraError;
use sharing::ServerHealth;

use super::fakes::{
    ANALYSIS_BYTES, CAMERA_FORMAT, Connecting, Dancer, Download, FakePorts, NOW_UNIX_SECS,
    left_arm_up, thumbnail_of,
};
use super::{Engine, EngineSettings};
use crate::ipc::{
    AnalysisOriginDto, BibColourDto, CameraFormatDto, CameraInfo, CandidateSnapshotDto,
    CandidatesChanged, ColleaguesServerDto, CommunityDanceDto, CommunityDancesDto,
    ConnectColleaguesServerRequest, DanceSegmentDto, DanceTrimRequest, DeleteChoreographyRequest,
    ErrorCode, IpcError, JoinCandidatesRequest, JudgementDto, LibraryEntryDto,
    ListCommunityDancesRequest, LoadCandidateSnapshotRequest, LoadCommunityThumbnailRequest,
    LoadVideoThumbnailRequest, MirroringDto, PlaybackReport, PreparationProgress,
    PrepareChoreographyRequest, PreparedChoreography, ReanalyseChoreographyRequest, RecordingSink,
    ReferenceMirroringSelected, RoundEventDto, RoundSettingsRequest, RoundStarted,
    SelectReferenceDancerRequest, SelectReferenceMirroringRequest, SeparateCandidateRequest,
    ServerStatusDto, SetAnalysisSharingRequest, StartRoundRequest, VideoThumbnailDto,
};
use crate::test_support::eventually;

/// How long a test waits for something that should happen at once.
const PATIENCE: Duration = Duration::from_secs(10);

fn settings() -> EngineSettings {
    EngineSettings {
        live: LiveSettings::new(Duration::from_millis(150)).unwrap(),
        tick: Duration::from_millis(2),
        shutdown_grace: Duration::from_secs(1),
        ..EngineSettings::new(Confidence::new(0.3).unwrap())
    }
}

fn engine_with(ports: FakePorts) -> Arc<Engine<FakePorts>> {
    Arc::new(Engine::new(
        ports,
        settings(),
        Arc::new(SystemMonotonicClock::new()),
    ))
}

fn engine() -> Arc<Engine<FakePorts>> {
    engine_with(FakePorts::new())
}

fn request(url: &str) -> PrepareChoreographyRequest {
    PrepareChoreographyRequest { url: url.into() }
}

const URL: &str = "https://www.youtube.com/watch?v=abcdefghijk";

fn prepare(engine: &Engine<FakePorts>) -> Result<PreparedChoreography, IpcError> {
    engine.prepare(&request(URL), &RecordingSink::new())
}

fn code<T: core::fmt::Debug>(result: Result<T, IpcError>) -> ErrorCode {
    result.unwrap_err().code
}

fn types(events: &[RoundEventDto]) -> Vec<String> {
    events
        .iter()
        .map(|event| {
            serde_json::to_value(event).unwrap()["type"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

/// A round request with no countdown.
fn no_countdown() -> StartRoundRequest {
    StartRoundRequest {
        settings: Some(RoundSettingsRequest {
            countdown_secs: Some(0.0),
            ..RoundSettingsRequest::default()
        }),
        ..StartRoundRequest::default()
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "each test builds the request it starts a round with"
)]
fn start(
    engine: &Engine<FakePorts>,
    request: StartRoundRequest,
) -> (
    Result<RoundStarted, IpcError>,
    Arc<RecordingSink<RoundEventDto>>,
) {
    let sink = Arc::new(RecordingSink::new());
    let started = engine.start_round(&request, sink.clone());
    (started, sink)
}

/// Starts a preparation whose download runs until cancelled, on its own thread, the playback
/// cache emptied first so that the video must be downloaded.
fn prepare_until_cancelled(
    engine: &Arc<Engine<FakePorts>>,
) -> thread::JoinHandle<Result<PreparedChoreography, IpcError>> {
    engine.ports().cache.lock().unwrap().clear();
    *engine.ports().download.lock().unwrap() = Download::UntilCancelled;
    let preparing = Arc::clone(engine);
    let handle = thread::spawn(move || prepare(&preparing));
    let ports = engine.ports();
    assert!(eventually(PATIENCE, || ports
        .downloading
        .load(std::sync::atomic::Ordering::SeqCst)));
    handle
}

// Preparation.

#[test]
fn prepares_a_video_reporting_each_stage_in_order() {
    let engine = engine();
    let progress = RecordingSink::new();
    let prepared = engine.prepare(&request(URL), &progress).unwrap();

    let events = progress.events();
    assert_eq!(
        events[..4],
        [
            PreparationProgress::Downloading {
                downloaded_bytes: 50,
                total_bytes: Some(100)
            },
            PreparationProgress::Downloading {
                downloaded_bytes: 100,
                total_bytes: Some(100)
            },
            PreparationProgress::video_fetched(
                Some(&VideoTitle::new("Fake dance").unwrap()),
                Some(&thumbnail_of(320, 180))
            ),
            PreparationProgress::PreparingPoseModels,
        ]
    );
    // 10 s sampled at 10 fps.
    assert_eq!(events.len(), 4 + 100);
    assert_eq!(
        events.last(),
        Some(&PreparationProgress::Extracting {
            reached_secs: 9.9,
            duration_secs: 10.0
        })
    );
    assert_eq!(prepared.video_source_id, "youtube:abcdefghijk");
    assert_eq!(prepared.video_path, "C:/cache/videos/download-0/video.mp4");
    assert_eq!(prepared.duration_secs, 10.0);
    assert!(!prepared.from_store);
    assert_ne!(prepared.dance_segments.len(), 0);
    assert_eq!(prepared.store_problems, Vec::<String>::new());
    assert_eq!(engine.ports().videos(), 1);
    assert_eq!(engine.ports().store.lock().unwrap().len(), 1);
}

#[test]
fn takes_a_stored_choreography_without_extracting_but_still_downloads_the_video() {
    let engine = engine();
    let first = prepare(&engine).unwrap();
    let progress = RecordingSink::new();
    let short_link = "https://youtu.be/abcdefghijk";
    let second = engine.prepare(&request(short_link), &progress).unwrap();

    assert!(second.from_store);
    assert_eq!(second.dance_segments, first.dance_segments);
    assert_ne!(second.video_path, first.video_path);
    let events = progress.events();
    // The download, then the video fetched for the loading screen, and nothing to study.
    assert!(matches!(
        events.last(),
        Some(PreparationProgress::VideoFetched { .. })
    ));
    assert!(
        events[..events.len() - 1]
            .iter()
            .all(|event| matches!(event, PreparationProgress::Downloading { .. }))
    );
    // The first video was deleted when the second preparation began.
    assert_eq!(engine.ports().videos(), 1);
}

#[test]
fn deletes_the_prepared_video_when_discarded() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    assert_eq!(engine.ports().videos(), 0);
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::NoChoreography
    );
    // Discarding again does nothing.
    engine.discard().unwrap();
}

#[test]
fn rejects_an_invalid_url_and_keeps_the_prepared_video() {
    let engine = engine();
    prepare(&engine).unwrap();
    let result = engine.prepare(&request("ftp://example.com/video"), &RecordingSink::new());
    assert_eq!(code(result), ErrorCode::InvalidUrl);
    assert_eq!(engine.ports().videos(), 1);
}

#[test]
fn cancels_a_preparation_in_progress_and_keeps_nothing() {
    let engine = engine();
    let preparing = prepare_until_cancelled(&engine);
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
    assert_eq!(engine.ports().videos(), 0);
    // The engine is free again.
    *engine.ports().download.lock().unwrap() = Download::Succeeds;
    prepare(&engine).unwrap();
}

#[test]
fn cancelling_without_a_preparation_does_nothing() {
    let engine = engine();
    engine.cancel_preparation();
    prepare(&engine).unwrap();
}

#[test]
fn is_busy_while_preparing() {
    let engine = engine();
    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(code(prepare(&engine)), ErrorCode::Busy);
    assert_eq!(code(start(&engine, no_countdown()).0), ErrorCode::Busy);
    // Nothing is prepared while preparing.
    engine.discard().unwrap();
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
}

#[test]
fn cancels_a_preparation_nobody_listens_to() {
    let engine = engine();
    let progress = RecordingSink::new();
    progress.close();
    assert_eq!(
        code(engine.prepare(&request(URL), &progress)),
        ErrorCode::Cancelled
    );
    assert_eq!(engine.ports().videos(), 0);
}

#[test]
fn reports_a_failed_download_and_keeps_nothing() {
    let ports = FakePorts::new();
    *ports.download.lock().unwrap() = Download::Fails(VideoSourceError::ToolMissing);
    let engine = engine_with(ports);
    assert_eq!(code(prepare(&engine)), ErrorCode::ToolMissing);
    assert_eq!(engine.ports().videos(), 0);
}

#[test]
fn reports_missing_pose_models_and_deletes_the_video() {
    let ports = FakePorts::new();
    *ports.reference_models_error.lock().unwrap() =
        Some(PoseEstimatorError::ModelUnavailable("offline".into()));
    let engine = engine_with(ports);
    assert_eq!(code(prepare(&engine)), ErrorCode::PoseModelUnavailable);
    assert_eq!(engine.ports().videos(), 0);
    assert!(engine.ports().store.lock().unwrap().is_empty());
}

#[test]
fn reports_a_video_without_a_dancer() {
    let ports = FakePorts::new();
    *ports.dancer.lock().unwrap() = Dancer::Absent;
    let engine = engine_with(ports);
    assert_eq!(code(prepare(&engine)), ErrorCode::NoDancerFound);
    assert_eq!(engine.ports().videos(), 0);
}

#[test]
fn prepares_a_video_without_dance_segments_that_needs_a_trim_to_dance() {
    let ports = FakePorts::new();
    *ports.dancer.lock().unwrap() = Dancer::Still;
    let engine = engine_with(ports);
    let prepared = prepare(&engine).unwrap();
    assert_eq!(prepared.dance_segments, []);
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::NoDanceSegment
    );
    let trimmed = StartRoundRequest {
        trim: Some(DanceTrimRequest {
            start_secs: Some(2.0),
            end_secs: Some(4.0),
        }),
        ..no_countdown()
    };
    let (started, _events) = start(&engine, trimmed);
    let started = started.unwrap();
    assert_eq!(started.dance_segments.len(), 1);
    assert_eq!(started.moves.len(), 2);
    engine.stop_round();
}

// Reference dancer.

fn select(
    engine: &Engine<FakePorts>,
    track_id: u32,
) -> Result<crate::ipc::ReferenceDancerSelected, IpcError> {
    engine.select_reference_dancer(SelectReferenceDancerRequest { track_id })
}

fn engine_with_poster() -> Arc<Engine<FakePorts>> {
    let ports = FakePorts::new();
    *ports.dancer.lock().unwrap() = Dancer::WithPoster;
    engine_with(ports)
}

#[test]
fn lists_a_single_dancer_as_the_only_proposed_candidate() {
    let engine = engine();
    let prepared = prepare(&engine).unwrap();
    assert_eq!(prepared.candidates.len(), 1);
    let candidate = &prepared.candidates[0];
    assert!(candidate.proposed);
    assert_eq!(prepared.reference_dancer, candidate.track_id);
    assert!((candidate.screen_time_secs - 10.0).abs() < 1e-6);
    assert_eq!(candidate.poses.len(), 8);
}

#[test]
fn proposes_the_dancer_over_a_poster_and_lists_both() {
    let engine = engine_with_poster();
    let prepared = prepare(&engine).unwrap();
    let ids: Vec<u32> = prepared.candidates.iter().map(|c| c.track_id).collect();
    // The poster is found first, so it is track 0; the dancer, track 1, ranks first.
    assert_eq!(ids, [1, 0]);
    assert!(prepared.candidates[0].proposed);
    assert!(!prepared.candidates[1].proposed);
    assert_eq!(prepared.reference_dancer, 1);
    assert_ne!(prepared.dance_segments, []);
}

#[test]
fn selects_another_reference_dancer_without_extracting_again() {
    let engine = engine_with_poster();
    let prepared = prepare(&engine).unwrap();

    let poster = select(&engine, 0).unwrap();
    assert_eq!(poster.reference_dancer, 0);
    assert_eq!(poster.dance_segments, [], "a poster does not dance");
    assert_eq!(poster.store_problems, Vec::<String>::new());
    // The round follows the new reference dancer.
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::NoDanceSegment
    );

    let dancer = select(&engine, 1).unwrap();
    assert_eq!(dancer.reference_dancer, 1);
    assert_eq!(dancer.dance_segments, prepared.dance_segments);
    let (started, _events) = start(&engine, no_countdown());
    assert_eq!(started.unwrap().dance_segments, prepared.dance_segments);
    engine.stop_round();
}

#[test]
fn remembers_the_teachers_choice_for_the_next_preparation() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    select(&engine, 0).unwrap();
    let again = prepare(&engine).unwrap();
    assert!(again.from_store);
    assert_eq!(again.reference_dancer, 0);
    assert!(
        again.candidates[0].proposed,
        "the proposal stays the best ranked"
    );
    assert_eq!(again.candidates[0].track_id, 1);
    assert_eq!(again.dance_segments, []);
}

#[test]
fn keeps_the_choice_when_the_store_cannot_remember_it() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    *engine.ports().store_save_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk full".into()));
    let selected = select(&engine, 0).unwrap();
    assert_eq!(selected.reference_dancer, 0);
    assert_eq!(selected.store_problems.len(), 1);
    assert!(selected.store_problems[0].contains("disk full"));
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::NoDanceSegment
    );
}

#[test]
fn refuses_an_unknown_candidate_and_keeps_the_reference_dancer() {
    let engine = engine_with_poster();
    let prepared = prepare(&engine).unwrap();
    assert_eq!(code(select(&engine, 7)), ErrorCode::InvalidRequest);
    let (started, _events) = start(&engine, no_countdown());
    assert_eq!(started.unwrap().dance_segments, prepared.dance_segments);
    engine.stop_round();
}

#[test]
fn refuses_to_select_without_a_choreography_or_during_a_round() {
    let engine = engine();
    assert_eq!(code(select(&engine, 0)), ErrorCode::NoChoreography);
    prepare(&engine).unwrap();
    let (started, _events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    assert_eq!(code(select(&engine, 0)), ErrorCode::Busy);
    engine.stop_round();
    assert_eq!(select(&engine, 0).unwrap().reference_dancer, 0);
    engine.discard().unwrap();
    assert_eq!(code(select(&engine, 0)), ErrorCode::NoChoreography);
}

#[test]
fn is_busy_selecting_while_preparing() {
    let engine = engine();
    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(code(select(&engine, 0)), ErrorCode::Busy);
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
}

// Candidate joins.

const SOURCE: &str = "youtube:abcdefghijk";

fn join(engine: &Engine<FakePorts>, track_ids: &[u32]) -> Result<CandidatesChanged, IpcError> {
    engine.join_candidates(&JoinCandidatesRequest {
        video_source_id: SOURCE.into(),
        track_ids: track_ids.to_vec(),
    })
}

fn separate(engine: &Engine<FakePorts>, track_id: u32) -> Result<CandidatesChanged, IpcError> {
    engine.separate_candidate(&SeparateCandidateRequest {
        video_source_id: SOURCE.into(),
        track_id,
    })
}

fn engine_with_cut() -> Arc<Engine<FakePorts>> {
    let ports = FakePorts::new();
    *ports.dancer.lock().unwrap() = Dancer::CutAway;
    engine_with(ports)
}

fn track_ids(candidates: &[crate::ipc::CandidateDto]) -> Vec<u32> {
    candidates
        .iter()
        .map(|candidate| candidate.track_id)
        .collect()
}

#[test]
fn offers_a_dancer_split_by_a_camera_cut_as_two_candidates() {
    let engine = engine_with_cut();
    let prepared = prepare(&engine).unwrap();
    assert_eq!(track_ids(&prepared.candidates), [0, 1]);
    assert!(
        prepared
            .candidates
            .iter()
            .all(|candidate| candidate.parts.is_empty())
    );
    assert_eq!(prepared.reference_dancer, 0);
}

#[test]
fn joins_two_candidates_and_follows_the_joined_one() {
    let engine = engine_with_cut();
    let prepared = prepare(&engine).unwrap();
    let joined = join(&engine, &[1, 0]).unwrap();
    assert_eq!(track_ids(&joined.candidates), [0]);
    let candidate = &joined.candidates[0];
    assert_eq!(candidate.parts, [0, 1]);
    assert!(candidate.proposed);
    assert!(!candidate.hidden);
    assert!((candidate.screen_time_secs - 10.0).abs() < 1e-6);
    assert_eq!(joined.reference_dancer, 0);
    assert_eq!(joined.store_problems, Vec::<String>::new());
    let danced = |segments: &[crate::ipc::DanceSegmentDto]| -> f64 {
        segments
            .iter()
            .map(|segment| segment.end_secs - segment.start_secs)
            .sum()
    };
    assert!(
        danced(&joined.dance_segments) > danced(&prepared.dance_segments) + 3.0,
        "both halves are danced: {:?}",
        joined.dance_segments
    );
    let (started, _events) = start(&engine, no_countdown());
    assert_eq!(started.unwrap().dance_segments, joined.dance_segments);
    engine.stop_round();
}

#[test]
fn remembers_a_join_for_the_next_preparation_and_the_library() {
    let engine = engine_with_cut();
    prepare(&engine).unwrap();
    join(&engine, &[0, 1]).unwrap();
    let again = prepare(&engine).unwrap();
    assert!(again.from_store);
    assert_eq!(track_ids(&again.candidates), [0]);
    assert_eq!(again.candidates[0].parts, [0, 1]);
    let library = engine.list_choreographies();
    assert_eq!(library.entries[0].candidate_count, 1);
    assert_eq!(library.entries[0].reference_dancer, 0);
}

#[test]
fn separates_a_joined_candidate_again_and_remembers_it() {
    let engine = engine_with_cut();
    let prepared = prepare(&engine).unwrap();
    join(&engine, &[0, 1]).unwrap();
    let separated = separate(&engine, 0).unwrap();
    assert_eq!(separated.candidates, prepared.candidates);
    assert_eq!(separated.reference_dancer, 0);
    assert_eq!(separated.dance_segments, prepared.dance_segments);
    let again = prepare(&engine).unwrap();
    assert_eq!(again.candidates, prepared.candidates);
    assert_eq!(engine.list_choreographies().entries[0].candidate_count, 2);
}

#[test]
fn keeps_a_join_when_the_store_cannot_remember_it() {
    let engine = engine_with_cut();
    prepare(&engine).unwrap();
    *engine.ports().store_save_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk full".into()));
    let joined = join(&engine, &[0, 1]).unwrap();
    assert_eq!(track_ids(&joined.candidates), [0]);
    assert_eq!(joined.store_problems.len(), 1);
    assert!(joined.store_problems[0].contains("disk full"));
}

#[test]
fn refuses_to_join_or_separate_what_cannot_be_and_changes_nothing() {
    let engine = engine_with_cut();
    let prepared = prepare(&engine).unwrap();
    assert_eq!(code(join(&engine, &[0])), ErrorCode::InvalidRequest);
    assert_eq!(code(join(&engine, &[0, 0])), ErrorCode::InvalidRequest);
    assert_eq!(code(join(&engine, &[0, 7])), ErrorCode::InvalidRequest);
    assert_eq!(code(separate(&engine, 0)), ErrorCode::InvalidRequest);
    assert_eq!(code(separate(&engine, 7)), ErrorCode::InvalidRequest);
    let bad_source = engine.join_candidates(&JoinCandidatesRequest {
        video_source_id: "not an id".into(),
        track_ids: vec![0, 1],
    });
    assert_eq!(code(bad_source), ErrorCode::InvalidRequest);
    let other_video = engine.separate_candidate(&SeparateCandidateRequest {
        video_source_id: "youtube:aEOgKkd-4mM".into(),
        track_id: 0,
    });
    assert_eq!(code(other_video), ErrorCode::NoChoreography);
    let other_video = engine.join_candidates(&JoinCandidatesRequest {
        video_source_id: "youtube:aEOgKkd-4mM".into(),
        track_ids: vec![0, 1],
    });
    assert_eq!(code(other_video), ErrorCode::NoChoreography);
    assert_eq!(prepare(&engine).unwrap().candidates, prepared.candidates);
}

#[test]
fn refuses_to_join_without_a_choreography_or_during_a_round() {
    let engine = engine_with_cut();
    assert_eq!(code(join(&engine, &[0, 1])), ErrorCode::NoChoreography);
    assert_eq!(code(separate(&engine, 0)), ErrorCode::NoChoreography);
    prepare(&engine).unwrap();
    let (started, _events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    assert_eq!(code(join(&engine, &[0, 1])), ErrorCode::Busy);
    assert_eq!(code(separate(&engine, 0)), ErrorCode::Busy);
    engine.stop_round();
    assert_eq!(join(&engine, &[0, 1]).unwrap().candidates.len(), 1);
    engine.discard().unwrap();
    assert_eq!(code(join(&engine, &[0, 1])), ErrorCode::NoChoreography);
}

#[test]
fn is_busy_joining_while_preparing() {
    let engine = engine();
    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(code(join(&engine, &[0, 1])), ErrorCode::Busy);
    assert_eq!(code(separate(&engine, 0)), ErrorCode::Busy);
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
}

#[test]
fn snapshots_the_joined_candidate() {
    let engine = engine_with_cut();
    prepare(&engine).unwrap();
    join(&engine, &[0, 1]).unwrap();
    let snapshot = engine
        .load_candidate_snapshot(&LoadCandidateSnapshotRequest {
            video_source_id: SOURCE.into(),
            track_id: 0,
        })
        .unwrap();
    assert!(snapshot.data_url.is_some());
    let part = engine
        .load_candidate_snapshot(&LoadCandidateSnapshotRequest {
            video_source_id: SOURCE.into(),
            track_id: 1,
        })
        .unwrap_err();
    assert_eq!(
        part.code,
        ErrorCode::InvalidRequest,
        "a part is no candidate"
    );
}

// Reference mirroring.

fn mirror(
    engine: &Engine<FakePorts>,
    mirroring: MirroringDto,
) -> Result<ReferenceMirroringSelected, IpcError> {
    engine.select_reference_mirroring(SelectReferenceMirroringRequest { mirroring })
}

#[test]
fn prepares_a_choreography_to_be_copied_like_a_mirror_by_default() {
    let engine = engine();
    assert_eq!(prepare(&engine).unwrap().mirroring, MirroringDto::Mirrored);
}

#[test]
fn switches_the_reference_mirroring_and_remembers_it_for_the_next_preparation() {
    let engine = engine();
    prepare(&engine).unwrap();
    let selected = mirror(&engine, MirroringDto::AsIs).unwrap();
    assert_eq!(selected.mirroring, MirroringDto::AsIs);
    assert_eq!(selected.store_problems, Vec::<String>::new());
    let again = prepare(&engine).unwrap();
    assert!(again.from_store);
    assert_eq!(again.mirroring, MirroringDto::AsIs);

    // Choosing the same again changes nothing; switching back is remembered too.
    assert_eq!(
        mirror(&engine, MirroringDto::AsIs).unwrap().mirroring,
        MirroringDto::AsIs
    );
    mirror(&engine, MirroringDto::Mirrored).unwrap();
    assert_eq!(prepare(&engine).unwrap().mirroring, MirroringDto::Mirrored);
}

#[test]
fn keeps_the_reference_mirroring_when_another_reference_dancer_is_chosen() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    mirror(&engine, MirroringDto::AsIs).unwrap();
    select(&engine, 0).unwrap();
    let again = prepare(&engine).unwrap();
    assert_eq!(again.reference_dancer, 0);
    assert_eq!(again.mirroring, MirroringDto::AsIs);
}

#[test]
fn keeps_the_reference_mirroring_when_the_store_cannot_remember_it() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().store_save_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk full".into()));
    let selected = mirror(&engine, MirroringDto::AsIs).unwrap();
    assert_eq!(selected.mirroring, MirroringDto::AsIs);
    assert_eq!(selected.store_problems.len(), 1);
    assert!(selected.store_problems[0].contains("disk full"));
    // The store still holds the extracted cast, copied like a mirror.
    let stored = engine.ports().store.lock().unwrap();
    assert!(
        stored
            .values()
            .all(|cast| cast.reference_mirroring().is_mirrored())
    );
}

#[test]
fn refuses_to_switch_the_reference_mirroring_without_a_choreography_or_while_busy() {
    let engine = engine();
    assert_eq!(
        code(mirror(&engine, MirroringDto::AsIs)),
        ErrorCode::NoChoreography
    );
    prepare(&engine).unwrap();
    let (started, _events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    assert_eq!(code(mirror(&engine, MirroringDto::AsIs)), ErrorCode::Busy);
    engine.stop_round();
    assert_eq!(
        mirror(&engine, MirroringDto::AsIs).unwrap().mirroring,
        MirroringDto::AsIs
    );
    engine.discard().unwrap();
    assert_eq!(
        code(mirror(&engine, MirroringDto::Mirrored)),
        ErrorCode::NoChoreography
    );

    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(code(mirror(&engine, MirroringDto::AsIs)), ErrorCode::Busy);
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
}

/// Plays a round of a dancer with their left arm up, filmed by a player with their right arm
/// up, until the first move is judged, and tells its judgement.
fn first_judgement_of_a_player_raising_the_other_arm(mirroring: MirroringDto) -> JudgementDto {
    let ports = FakePorts::new();
    *ports.dancer.lock().unwrap() = Dancer::LeftArmUp;
    *ports.player_pose.lock().unwrap() = left_arm_up(0.0).mirrored();
    let engine = engine_with(ports);
    prepare(&engine).unwrap();
    mirror(&engine, mirroring).unwrap();
    let (started, events) = start(&engine, no_countdown());
    let first = started.unwrap().moves[0];
    assert!(eventually(PATIENCE, || events
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    // Film the player through the first move and its lag tolerance.
    let judged_at = first.end_secs + 0.6;
    assert!(eventually(PATIENCE, || events.events().iter().any(
        |event| matches!(
            event,
            RoundEventDto::LivePoses {
                timestamp_secs: Some(at),
                ..
            } if *at >= judged_at
        )
    )));
    engine
        .report_playback(PlaybackReport::TimeUpdate {
            position_secs: judged_at,
        })
        .unwrap();
    let judgement = events.events().into_iter().find_map(|event| match event {
        RoundEventDto::MoveJudged {
            dance_move,
            judgement,
            ..
        } if dance_move.index == 0 => Some(judgement),
        _ => None,
    });
    engine.stop_round();
    judgement.expect("the first move is judged")
}

#[test]
fn judges_a_mirrored_round_against_the_mirrored_reference() {
    assert_eq!(
        first_judgement_of_a_player_raising_the_other_arm(MirroringDto::Mirrored),
        JudgementDto::Perfect
    );
}

#[test]
fn judges_a_round_as_is_against_the_reference_as_it_is() {
    assert_ne!(
        first_judgement_of_a_player_raising_the_other_arm(MirroringDto::AsIs),
        JudgementDto::Perfect
    );
}

// Choreography library.

fn library_entries(engine: &Engine<FakePorts>) -> Vec<LibraryEntryDto> {
    let library = engine.list_choreographies();
    assert_eq!(library.store_problems, Vec::<String>::new());
    library.entries
}

fn delete(engine: &Engine<FakePorts>, video_source_id: &str) -> Result<(), IpcError> {
    engine.delete_choreography(&DeleteChoreographyRequest {
        video_source_id: video_source_id.into(),
    })
}

fn source_of(url: &str) -> VideoSourceId {
    VideoSourceId::from_url(&choreography::VideoUrl::parse(url).unwrap())
}

#[test]
fn lists_an_empty_library_before_anything_is_prepared() {
    assert_eq!(library_entries(&engine()), []);
}

#[test]
fn lists_a_prepared_choreography_with_its_title_date_and_choices() {
    let engine = engine_with_poster();
    let prepared = prepare(&engine).unwrap();
    mirror(&engine, MirroringDto::AsIs).unwrap();
    let entries = library_entries(&engine);
    let signature_pose = entries[0].signature_pose.clone();
    assert_eq!(
        signature_pose.as_ref().map(|pose| pose.keypoints.len()),
        Some(17),
        "the dancer is seen clearly"
    );
    assert_eq!(
        entries,
        [LibraryEntryDto {
            video_source_id: "youtube:abcdefghijk".into(),
            video_url: "https://www.youtube.com/watch?v=abcdefghijk".into(),
            title: Some("Fake dance".into()),
            signature_pose,
            duration_secs: 10.0,
            candidate_count: 2,
            reference_dancer: prepared.reference_dancer,
            reference_dancer_rank: 1,
            mirroring: MirroringDto::AsIs,
            dance_segment_count: prepared.dance_segments.len().try_into().unwrap(),
            extracted_at: Some(NOW_UNIX_SECS * 1000),
            last_danced_at: None,
            cached_bytes: Some(super::fakes::VIDEO_BYTES),
        }]
    );
}

#[test]
fn prepares_a_library_entry_from_its_url_without_extracting_again() {
    let engine = engine_with_poster();
    let first = prepare(&engine).unwrap();
    let other = first
        .candidates
        .iter()
        .find(|candidate| !candidate.proposed)
        .unwrap()
        .track_id;
    select(&engine, other).unwrap();
    mirror(&engine, MirroringDto::AsIs).unwrap();
    engine.discard().unwrap();
    let entry = library_entries(&engine).remove(0);
    assert_eq!(entry.cached_bytes, Some(super::fakes::VIDEO_BYTES));
    assert_eq!(entry.reference_dancer, other);
    assert_eq!(entry.reference_dancer_rank, 2);

    *engine.ports().reference_models_error.lock().unwrap() = Some(
        PoseEstimatorError::ModelUnavailable("extraction must not be needed".into()),
    );
    let progress = RecordingSink::new();
    let again = engine
        .prepare(&request(&entry.video_url), &progress)
        .unwrap();
    assert!(again.from_store);
    assert_eq!(again.reference_dancer, other, "the stored choice is kept");
    assert_eq!(again.mirroring, MirroringDto::AsIs);
    let events = progress.events();
    assert!(
        events.len() == 1 && matches!(events[0], PreparationProgress::VideoFetched { .. }),
        "nothing to extract, and the video comes from the playback cache: {events:?}"
    );
    assert_eq!(engine.ports().videos(), 1);
    assert_eq!(engine.ports().downloads(), 1, "downloaded once");
}

#[test]
fn prepares_a_library_entry_downloading_only_its_video_once_out_of_the_cache() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    engine.ports().cache.lock().unwrap().clear();
    *engine.ports().reference_models_error.lock().unwrap() = Some(
        PoseEstimatorError::ModelUnavailable("extraction must not be needed".into()),
    );
    let progress = RecordingSink::new();
    assert!(engine.prepare(&request(URL), &progress).unwrap().from_store);
    assert!(
        progress.events().iter().all(|event| matches!(
            event,
            PreparationProgress::Downloading { .. } | PreparationProgress::VideoFetched { .. }
        )),
        "only the download and the video fetched are reported"
    );
    assert_eq!(
        engine.ports().downloads(),
        2,
        "the video is downloaded again"
    );
}

#[test]
fn gives_a_choreography_stored_without_a_title_the_one_the_download_reports() {
    let engine = engine();
    *engine.ports().video_title.lock().unwrap() = None;
    prepare(&engine).unwrap();
    assert_eq!(library_entries(&engine)[0].title, None);

    *engine.ports().video_title.lock().unwrap() = Some(VideoTitle::new("Now named").unwrap());
    // Downloaded again, out of the playback cache: the site reports the title now.
    engine.ports().cache.lock().unwrap().clear();
    assert!(prepare(&engine).unwrap().from_store);
    let entry = library_entries(&engine).remove(0);
    assert_eq!(entry.title.as_deref(), Some("Now named"));
    assert_eq!(
        entry.extracted_at,
        Some(NOW_UNIX_SECS * 1000),
        "the extraction date stays the first one"
    );
}

#[test]
fn keeps_the_stored_choreography_when_the_video_site_refuses_the_download() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    // Out of the playback cache: the video must be downloaded again.
    engine.ports().cache.lock().unwrap().clear();
    let before = library_entries(&engine);
    *engine.ports().download.lock().unwrap() = Download::Fails(VideoSourceError::Refused(
        "HTTP Error 403: Forbidden".into(),
    ));
    let refused = engine.prepare(&request(&before[0].video_url), &RecordingSink::new());
    assert_eq!(code(refused), ErrorCode::DownloadRefused);
    assert_eq!(library_entries(&engine), before);
    assert_eq!(engine.ports().videos(), 0);

    // Once the site lets the video through again, the stored choreography is used.
    *engine.ports().download.lock().unwrap() = Download::Succeeds;
    assert!(prepare(&engine).unwrap().from_store);
}

// Re-analysis.

fn reanalyse(
    engine: &Engine<FakePorts>,
    video_source_id: &str,
    progress: &RecordingSink<PreparationProgress>,
) -> Result<PreparedChoreography, IpcError> {
    engine.reanalyse(
        &ReanalyseChoreographyRequest {
            video_source_id: video_source_id.into(),
        },
        progress,
    )
}

#[test]
fn reanalyses_a_library_entry_and_keeps_the_teachers_choices() {
    let engine = engine_with_poster();
    let first = prepare(&engine).unwrap();
    let other = first
        .candidates
        .iter()
        .find(|candidate| !candidate.proposed)
        .unwrap()
        .track_id;
    select(&engine, other).unwrap();
    mirror(&engine, MirroringDto::AsIs).unwrap();
    let lineup = vec![other, first.reference_dancer];
    start_and_stop(&engine, Some(lineup.clone())).unwrap();
    engine.discard().unwrap();
    *engine.ports().now.lock().unwrap() += Duration::from_secs(3600);

    let progress = RecordingSink::new();
    let again = reanalyse(&engine, SOURCE, &progress).unwrap();
    assert!(!again.from_store, "extracted again");
    assert_eq!(
        again.reference_dancer, other,
        "the same person, found again"
    );
    assert_eq!(again.mirroring, MirroringDto::AsIs);
    assert_eq!(
        again.dancer_lineup,
        Some(lineup),
        "each player's dancer, found again"
    );
    assert_eq!(
        again.carried_over,
        Some(crate::ipc::CarriedOverDto {
            reference_dancer: true,
            joins_kept: 0,
            joins_dropped: 0,
            player_dancers_dropped: 0,
        })
    );
    let events = progress.events();
    assert!(
        matches!(events[0], PreparationProgress::VideoFetched { .. }),
        "the video comes from the playback cache"
    );
    assert_eq!(events[1], PreparationProgress::PreparingPoseModels);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, PreparationProgress::Extracting { .. }))
    );
    assert_eq!(engine.ports().videos(), 1, "the video is prepared to dance");
    let entry = library_entries(&engine).remove(0);
    assert_eq!(entry.reference_dancer, other);
    assert_eq!(entry.mirroring, MirroringDto::AsIs);
    assert_eq!(
        entry.extracted_at,
        Some((NOW_UNIX_SECS + 3600) * 1000),
        "the stored choreography is replaced"
    );
    assert_eq!(
        entry.last_danced_at,
        Some(NOW_UNIX_SECS * 1000),
        "the class danced it before the re-analysis"
    );
    // The fresh choreography is the prepared one.
    select(&engine, first.reference_dancer).unwrap();
}

#[test]
fn prepare_answers_without_carried_over_choices() {
    let engine = engine();
    assert_eq!(prepare(&engine).unwrap().carried_over, None);
}

#[test]
fn drops_a_join_that_cannot_be_made_again_and_says_so() {
    let engine = engine_with_cut();
    prepare(&engine).unwrap();
    join(&engine, &[0, 1]).unwrap();
    engine.discard().unwrap();
    // The video analysed again shows the dancer at the centre only.
    *engine.ports().dancer.lock().unwrap() = Dancer::Dancing;
    let again = reanalyse(&engine, SOURCE, &RecordingSink::new()).unwrap();
    let carried = again.carried_over.unwrap();
    assert_eq!(carried.joins_kept, 0);
    assert_eq!(carried.joins_dropped, 1);
    assert!(
        again
            .candidates
            .iter()
            .all(|candidate| candidate.parts.is_empty())
    );
}

#[test]
fn a_player_whose_dancer_is_not_found_again_follows_the_reference_dancer_and_says_so() {
    let engine = engine_with_poster();
    let first = prepare(&engine).unwrap();
    // The dancer (1) and the poster (0).
    start_and_stop(&engine, Some(vec![1, 0])).unwrap();
    engine.discard().unwrap();
    // The video analysed again shows the dancer only.
    *engine.ports().dancer.lock().unwrap() = Dancer::Dancing;
    let again = reanalyse(&engine, SOURCE, &RecordingSink::new()).unwrap();
    let carried = again.carried_over.unwrap();
    assert!(carried.reference_dancer);
    assert_eq!(carried.player_dancers_dropped, 1);
    let dancer = again.reference_dancer;
    assert_eq!(again.dancer_lineup, Some(vec![dancer, dancer]));
    assert_eq!(first.reference_dancer, 1);
}

#[test]
fn keeps_the_stored_choreography_when_the_video_site_refuses_a_reanalysis() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    // Out of the playback cache: the video must be downloaded again.
    engine.ports().cache.lock().unwrap().clear();
    let before = library_entries(&engine);
    *engine.ports().download.lock().unwrap() = Download::Fails(VideoSourceError::Refused(
        "HTTP Error 429: Too Many Requests".into(),
    ));
    let refused = reanalyse(&engine, SOURCE, &RecordingSink::new());
    assert_eq!(code(refused), ErrorCode::DownloadRefused);
    assert_eq!(library_entries(&engine), before);
    assert_eq!(engine.ports().videos(), 0);
}

#[test]
fn keeps_the_stored_choreography_when_a_reanalysis_fails() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    let before = library_entries(&engine);
    *engine.ports().reference_models_error.lock().unwrap() =
        Some(PoseEstimatorError::ModelUnavailable("offline".into()));
    let failed = reanalyse(&engine, SOURCE, &RecordingSink::new());
    assert_eq!(code(failed), ErrorCode::PoseModelUnavailable);
    assert_eq!(library_entries(&engine), before);
    assert_eq!(engine.ports().videos(), 0, "the video is deleted");
}

#[test]
fn cancels_a_reanalysis_and_keeps_the_stored_choreography() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    // Out of the playback cache: the video must be downloaded again.
    engine.ports().cache.lock().unwrap().clear();
    let before = library_entries(&engine);
    *engine.ports().download.lock().unwrap() = Download::UntilCancelled;
    let reanalysing = Arc::clone(&engine);
    let handle = thread::spawn(move || reanalyse(&reanalysing, SOURCE, &RecordingSink::new()));
    let ports = engine.ports();
    assert!(eventually(PATIENCE, || ports
        .downloading
        .load(std::sync::atomic::Ordering::SeqCst)));
    assert_eq!(
        code(prepare(&engine)),
        ErrorCode::Busy,
        "one preparation at a time"
    );
    engine.cancel_preparation();
    assert_eq!(code(handle.join().unwrap()), ErrorCode::Cancelled);
    assert_eq!(library_entries(&engine), before);
    assert_eq!(engine.ports().videos(), 0);
}

#[test]
fn refuses_to_reanalyse_what_is_not_in_the_library() {
    let engine = engine();
    assert_eq!(
        code(reanalyse(&engine, "not a source", &RecordingSink::new())),
        ErrorCode::InvalidRequest
    );
    assert_eq!(
        code(reanalyse(&engine, SOURCE, &RecordingSink::new())),
        ErrorCode::NoChoreography
    );
    assert_eq!(engine.ports().videos(), 0, "nothing downloaded");
}

#[test]
fn refuses_to_reanalyse_while_preparing() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(
        code(reanalyse(&engine, SOURCE, &RecordingSink::new())),
        ErrorCode::Busy
    );
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
}

#[test]
fn lists_the_most_recently_extracted_choreography_first() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().now.lock().unwrap() += Duration::from_secs(60);
    engine
        .prepare(
            &request("https://example.com/dance.mp4"),
            &RecordingSink::new(),
        )
        .unwrap();
    let ids: Vec<String> = library_entries(&engine)
        .into_iter()
        .map(|entry| entry.video_source_id)
        .collect();
    assert_eq!(
        ids,
        ["url:https://example.com/dance.mp4", "youtube:abcdefghijk"]
    );
}

#[test]
fn reports_a_library_that_cannot_be_listed_as_empty_with_a_problem() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().store_list_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk unplugged".into()));
    let library = engine.list_choreographies();
    assert_eq!(library.entries, []);
    assert_eq!(
        library.store_problems,
        ["the choreography storage is not available: disk unplugged"]
    );
}

#[test]
fn deletes_a_library_entry() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine
        .prepare(
            &request("https://example.com/dance.mp4"),
            &RecordingSink::new(),
        )
        .unwrap();
    engine.discard().unwrap();
    delete(&engine, "youtube:abcdefghijk").unwrap();
    let ids: Vec<String> = library_entries(&engine)
        .into_iter()
        .map(|entry| entry.video_source_id)
        .collect();
    assert_eq!(ids, ["url:https://example.com/dance.mp4"]);
    // Deleting it again does nothing; preparing it again extracts it again.
    delete(&engine, "youtube:abcdefghijk").unwrap();
    assert!(!prepare(&engine).unwrap().from_store);
}

#[test]
fn deleting_the_prepared_choreography_discards_it_and_its_video() {
    let engine = engine();
    prepare(&engine).unwrap();
    delete(&engine, "youtube:abcdefghijk").unwrap();
    assert_eq!(engine.ports().videos(), 0);
    assert_eq!(
        code(mirror(&engine, MirroringDto::AsIs)),
        ErrorCode::NoChoreography,
        "a later choice cannot store it again"
    );
    assert_eq!(library_entries(&engine), []);
}

#[test]
fn deleting_another_entry_keeps_the_prepared_choreography() {
    let engine = engine();
    engine
        .prepare(
            &request("https://example.com/dance.mp4"),
            &RecordingSink::new(),
        )
        .unwrap();
    prepare(&engine).unwrap();
    delete(&engine, "url:https://example.com/dance.mp4").unwrap();
    assert_eq!(engine.ports().videos(), 1);
    assert!(mirror(&engine, MirroringDto::AsIs).is_ok());
}

#[test]
fn refuses_to_delete_an_entry_that_is_no_video_source_id() {
    let engine = engine();
    prepare(&engine).unwrap();
    for id in ["", "abcdefghijk", "youtube:abc", "url:C:/Windows"] {
        assert_eq!(code(delete(&engine, id)), ErrorCode::InvalidRequest, "{id}");
    }
    assert_eq!(library_entries(&engine).len(), 1);
}

#[test]
fn refuses_to_delete_while_preparing_or_during_a_round() {
    let engine = engine();
    prepare(&engine).unwrap();
    let (started, _events) = start(&engine, no_countdown());
    started.unwrap();
    assert_eq!(
        code(delete(&engine, "youtube:abcdefghijk")),
        ErrorCode::Busy
    );
    engine.stop_round();

    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(
        code(delete(&engine, "youtube:abcdefghijk")),
        ErrorCode::Busy
    );
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
    assert!(
        engine
            .ports()
            .store
            .lock()
            .unwrap()
            .contains_key(&source_of(URL))
    );
}

#[test]
fn reports_an_entry_that_cannot_be_deleted_and_keeps_it() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().store_delete_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("read-only".into()));
    let error = delete(&engine, "youtube:abcdefghijk").unwrap_err();
    assert_eq!(error.code, ErrorCode::StoreUnavailable);
    assert!(error.message.contains("read-only"));
    assert_eq!(library_entries(&engine).len(), 1);
    assert_eq!(engine.ports().videos(), 1, "the prepared video is kept");
}

// Video thumbnails.

fn thumbnail(
    engine: &Engine<FakePorts>,
    video_source_id: &str,
) -> Result<Option<String>, IpcError> {
    engine
        .load_video_thumbnail(&LoadVideoThumbnailRequest {
            video_source_id: video_source_id.into(),
        })
        .map(|thumbnail| thumbnail.data_url)
}

fn stored_thumbnail(engine: &Engine<FakePorts>) -> Option<choreography::VideoThumbnail> {
    engine
        .ports()
        .thumbnails
        .lock()
        .unwrap()
        .get(&source_of("https://youtu.be/abcdefghijk"))
        .cloned()
}

#[test]
fn keeps_the_published_thumbnail_of_a_prepared_video_and_shows_it_as_a_data_url() {
    let engine = engine();
    let prepared = prepare(&engine).unwrap();
    assert_eq!(prepared.store_problems, Vec::<String>::new());
    assert_eq!(
        *engine.ports().thumbnails_made_from.lock().unwrap(),
        [std::path::PathBuf::from(
            "C:/cache/videos/download-0/thumbnail.webp"
        )]
    );
    assert_eq!(stored_thumbnail(&engine), Some(thumbnail_of(320, 180)));
    let data_url = thumbnail(&engine, "youtube:abcdefghijk").unwrap().unwrap();
    assert!(
        data_url.starts_with("data:image/jpeg;base64,/9j/"),
        "{data_url}"
    );
}

#[test]
fn makes_the_thumbnail_once_and_shows_it_on_the_loading_screen_before_the_study() {
    let engine = engine();
    let progress = RecordingSink::new();
    engine.prepare(&request(URL), &progress).unwrap();
    let events = progress.events();
    let fetched = events
        .iter()
        .position(|event| matches!(event, PreparationProgress::VideoFetched { .. }))
        .unwrap();
    let models = events
        .iter()
        .position(|event| *event == PreparationProgress::PreparingPoseModels)
        .unwrap();
    assert!(fetched < models);
    let PreparationProgress::VideoFetched { title, thumbnail } = &events[fetched] else {
        unreachable!()
    };
    assert_eq!(title.as_deref(), Some("Fake dance"));
    assert!(
        thumbnail
            .as_deref()
            .unwrap()
            .starts_with("data:image/jpeg;base64,/9j/")
    );
    assert_eq!(engine.ports().thumbnails_made_from.lock().unwrap().len(), 1);
    assert_eq!(stored_thumbnail(&engine), Some(thumbnail_of(320, 180)));
}

#[test]
fn tells_the_loading_screen_of_a_video_without_title_or_thumbnail() {
    let engine = engine();
    *engine.ports().video_title.lock().unwrap() = None;
    engine
        .ports()
        .publishes_thumbnail
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let progress = RecordingSink::new();
    engine.prepare(&request(URL), &progress).unwrap();
    assert!(
        progress
            .events()
            .contains(&PreparationProgress::VideoFetched {
                title: None,
                thumbnail: None
            })
    );
}

#[test]
fn tells_the_loading_screen_of_no_thumbnail_when_it_cannot_be_made() {
    let engine = engine();
    *engine.ports().thumbnail_made.lock().unwrap() =
        Err(media::ThumbnailError::Failed("Invalid data found".into()));
    let progress = RecordingSink::new();
    engine.prepare(&request(URL), &progress).unwrap();
    assert!(progress.events().iter().any(|event| matches!(
        event,
        PreparationProgress::VideoFetched {
            title: Some(_),
            thumbnail: None
        }
    )));
}

#[test]
fn prepares_a_video_without_a_published_thumbnail() {
    let engine = engine();
    engine
        .ports()
        .publishes_thumbnail
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let prepared = prepare(&engine).unwrap();
    assert_eq!(prepared.store_problems, Vec::<String>::new());
    assert!(
        engine
            .ports()
            .thumbnails_made_from
            .lock()
            .unwrap()
            .is_empty()
    );
    assert_eq!(thumbnail(&engine, "youtube:abcdefghijk").unwrap(), None);
}

#[test]
fn never_fails_a_preparation_for_a_thumbnail_that_cannot_be_made() {
    let engine = engine();
    *engine.ports().thumbnail_made.lock().unwrap() =
        Err(media::ThumbnailError::Failed("Invalid data found".into()));
    let prepared = prepare(&engine).unwrap();
    assert_eq!(prepared.store_problems, Vec::<String>::new());
    assert_eq!(stored_thumbnail(&engine), None);
    assert_eq!(engine.ports().videos(), 1, "the video is ready to play");
}

#[test]
fn reports_a_thumbnail_that_cannot_be_kept_among_the_store_problems() {
    let engine = engine();
    *engine.ports().thumbnail_save_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk full".into()));
    let prepared = prepare(&engine).unwrap();
    assert_eq!(
        prepared.store_problems,
        ["the choreography storage is not available: disk full"]
    );
    assert_eq!(library_entries(&engine).len(), 1, "the cast is kept");
}

#[test]
fn fills_in_a_missing_thumbnail_when_a_library_entry_is_prepared_again() {
    let engine = engine();
    engine
        .ports()
        .publishes_thumbnail
        .store(false, std::sync::atomic::Ordering::SeqCst);
    prepare(&engine).unwrap();
    assert_eq!(stored_thumbnail(&engine), None);

    engine
        .ports()
        .publishes_thumbnail
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let again = prepare(&engine).unwrap();
    assert!(again.from_store);
    assert_eq!(stored_thumbnail(&engine), Some(thumbnail_of(320, 180)));
}

#[test]
fn replaces_the_thumbnail_with_the_one_published_now_but_keeps_it_when_none_comes() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().thumbnail_made.lock().unwrap() = Ok(thumbnail_of(180, 320));
    prepare(&engine).unwrap();
    assert_eq!(stored_thumbnail(&engine), Some(thumbnail_of(180, 320)));

    *engine.ports().thumbnail_made.lock().unwrap() = Err(media::ThumbnailError::ToolMissing);
    prepare(&engine).unwrap();
    engine
        .ports()
        .publishes_thumbnail
        .store(false, std::sync::atomic::Ordering::SeqCst);
    prepare(&engine).unwrap();
    assert_eq!(stored_thumbnail(&engine), Some(thumbnail_of(180, 320)));
}

#[test]
fn keeps_no_thumbnail_when_the_preparation_fails() {
    let engine = engine();
    *engine.ports().dancer.lock().unwrap() = Dancer::Absent;
    assert_eq!(code(prepare(&engine)), ErrorCode::NoDancerFound);
    assert_eq!(stored_thumbnail(&engine), None);
}

#[test]
fn deletes_the_thumbnail_with_its_library_entry() {
    let engine = engine();
    prepare(&engine).unwrap();
    delete(&engine, "youtube:abcdefghijk").unwrap();
    assert_eq!(stored_thumbnail(&engine), None);
    assert_eq!(thumbnail(&engine, "youtube:abcdefghijk").unwrap(), None);
}

#[test]
fn shows_no_thumbnail_for_an_unknown_entry_or_one_that_cannot_be_read() {
    let engine = engine();
    assert_eq!(
        thumbnail(&engine, "url:https://example.com/x.mp4").unwrap(),
        None
    );
    prepare(&engine).unwrap();
    *engine.ports().thumbnail_load_error.lock().unwrap() =
        Some(ChoreographyStoreError::Corrupted("not a JPEG".into()));
    assert_eq!(thumbnail(&engine, "youtube:abcdefghijk").unwrap(), None);
}

#[test]
fn refuses_a_thumbnail_request_that_is_no_video_source_id() {
    let engine = engine();
    for id in ["", "abcdefghijk", "youtube:short"] {
        assert_eq!(
            code(thumbnail(&engine, id)),
            ErrorCode::InvalidRequest,
            "{id}"
        );
    }
}

#[test]
fn shows_thumbnails_while_a_preparation_runs() {
    let engine = engine();
    prepare(&engine).unwrap();
    let preparing = prepare_until_cancelled(&engine);
    assert!(thumbnail(&engine, "youtube:abcdefghijk").unwrap().is_some());
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
}

// Candidate snapshots.

fn snapshot(
    engine: &Engine<FakePorts>,
    video_source_id: &str,
    track_id: u32,
) -> Result<CandidateSnapshotDto, IpcError> {
    engine.load_candidate_snapshot(&LoadCandidateSnapshotRequest {
        video_source_id: video_source_id.into(),
        track_id,
    })
}

/// The track id of the first candidate of the prepared video.
fn first_candidate(prepared: &PreparedChoreography) -> u32 {
    prepared.candidates[0].track_id
}

/// Takes a snapshot of the first candidate on its own thread, waiting until it is cancelled.
fn snapshot_until_cancelled(
    engine: &Arc<Engine<FakePorts>>,
    track_id: u32,
) -> thread::JoinHandle<Result<CandidateSnapshotDto, IpcError>> {
    let ports = engine.ports();
    ports
        .snapshot_until_cancelled
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let taking = Arc::clone(engine);
    let handle = thread::spawn(move || snapshot(&taking, "youtube:abcdefghijk", track_id));
    assert!(eventually(PATIENCE, || ports
        .snapshot_waiting
        .load(std::sync::atomic::Ordering::SeqCst)));
    handle
}

#[test]
fn takes_a_snapshot_of_a_candidate_from_the_prepared_video_as_a_data_url() {
    let engine = engine();
    let prepared = prepare(&engine).unwrap();
    let taken = snapshot(&engine, "youtube:abcdefghijk", first_candidate(&prepared)).unwrap();
    let data_url = taken.data_url.unwrap();
    assert!(
        data_url.starts_with("data:image/jpeg;base64,/9j/"),
        "{data_url}"
    );
    assert_eq!(taken.highlight, None, "nobody else is close by");
    let shots = engine.ports().snapshots_taken.lock().unwrap().clone();
    assert_eq!(shots.len(), 1);
    let (video, _, crop) = &shots[0];
    assert_eq!(
        video,
        &std::path::PathBuf::from("C:/cache/videos/download-0/video.mp4")
    );
    assert!(crop.left() + crop.width() <= 1280 && crop.top() + crop.height() <= 720);
    assert_eq!(engine.ports().videos(), 1, "the video is kept for playback");
}

#[test]
fn gives_no_snapshot_without_the_prepared_video() {
    let engine = engine();
    assert_eq!(
        snapshot(&engine, "youtube:abcdefghijk", 0).unwrap(),
        CandidateSnapshotDto::none()
    );
    let prepared = prepare(&engine).unwrap();
    let id = first_candidate(&prepared);
    assert_eq!(
        snapshot(&engine, "url:https://example.org/other.mp4", id).unwrap(),
        CandidateSnapshotDto::none(),
        "another video"
    );
    engine.discard().unwrap();
    assert_eq!(
        snapshot(&engine, "youtube:abcdefghijk", id).unwrap(),
        CandidateSnapshotDto::none(),
        "the video was discarded"
    );
    assert!(engine.ports().snapshots_taken.lock().unwrap().is_empty());
}

#[test]
fn refuses_a_snapshot_of_somebody_who_is_not_a_candidate_or_of_no_video_source() {
    let engine = engine();
    let prepared = prepare(&engine).unwrap();
    assert_eq!(
        code(snapshot(&engine, "youtube:abcdefghijk", 999)),
        ErrorCode::InvalidRequest
    );
    assert_eq!(
        code(snapshot(
            &engine,
            "C:/videos/x.mp4",
            first_candidate(&prepared)
        )),
        ErrorCode::InvalidRequest
    );
}

#[test]
fn gives_no_snapshot_when_the_video_cannot_be_read_or_the_frame_decoded() {
    let engine = engine();
    let id = first_candidate(&prepare(&engine).unwrap());
    *engine.ports().snapshot_frame.lock().unwrap() = Err(choreography::SnapshotError::Unreadable(
        "No such file or directory".into(),
    ));
    assert_eq!(
        snapshot(&engine, "youtube:abcdefghijk", id).unwrap(),
        CandidateSnapshotDto::none()
    );
    *engine.ports().snapshot_frame.lock().unwrap() =
        Ok(choreography::FrameSize::new(1280, 720).unwrap());
    *engine.ports().snapshot_picture.lock().unwrap() = Err(choreography::SnapshotError::Failed(
        "Error while decoding".into(),
    ));
    assert_eq!(
        snapshot(&engine, "youtube:abcdefghijk", id).unwrap(),
        CandidateSnapshotDto::none()
    );
    *engine.ports().snapshot_frame.lock().unwrap() = Err(choreography::SnapshotError::ToolMissing);
    assert_eq!(
        snapshot(&engine, "youtube:abcdefghijk", id).unwrap(),
        CandidateSnapshotDto::none()
    );
}

#[test]
fn gives_no_snapshot_while_a_preparation_runs() {
    let engine = engine();
    let id = first_candidate(&prepare(&engine).unwrap());
    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(
        snapshot(&engine, "youtube:abcdefghijk", id).unwrap(),
        CandidateSnapshotDto::none()
    );
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
    assert!(engine.ports().snapshots_taken.lock().unwrap().is_empty());
}

#[test]
fn cancels_a_snapshot_and_deletes_the_video_after_it_when_the_video_is_discarded() {
    let engine = engine();
    let id = first_candidate(&prepare(&engine).unwrap());
    let taking = snapshot_until_cancelled(&engine, id);
    engine.discard().unwrap();
    assert_eq!(
        taking.join().unwrap().unwrap(),
        CandidateSnapshotDto::none()
    );
    assert_eq!(
        engine.ports().videos(),
        0,
        "deleted once the snapshot let go of it"
    );
}

#[test]
fn cancels_a_snapshot_when_candidates_are_joined_or_separated() {
    let engine = engine_with_cut();
    prepare(&engine).unwrap();
    let taking = snapshot_until_cancelled(&engine, 1);
    join(&engine, &[0, 1]).unwrap();
    assert_eq!(
        taking.join().unwrap().unwrap(),
        CandidateSnapshotDto::none()
    );
    let taking = snapshot_until_cancelled(&engine, 0);
    separate(&engine, 0).unwrap();
    assert_eq!(
        taking.join().unwrap().unwrap(),
        CandidateSnapshotDto::none()
    );
}

#[test]
fn cancels_a_snapshot_when_a_round_starts() {
    let engine = engine();
    let id = first_candidate(&prepare(&engine).unwrap());
    let taking = snapshot_until_cancelled(&engine, id);
    let (started, _events) = start(&engine, no_countdown());
    started.unwrap();
    assert_eq!(
        taking.join().unwrap().unwrap(),
        CandidateSnapshotDto::none()
    );
    assert_eq!(
        snapshot(&engine, "youtube:abcdefghijk", id).unwrap(),
        CandidateSnapshotDto::none(),
        "none while the round runs"
    );
    engine.stop_round();
    engine
        .ports()
        .snapshot_until_cancelled
        .store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(
        snapshot(&engine, "youtube:abcdefghijk", id)
            .unwrap()
            .data_url
            .is_some(),
        "again once the round is over"
    );
}

#[test]
fn cancels_a_snapshot_when_another_video_is_prepared() {
    let engine = engine();
    let id = first_candidate(&prepare(&engine).unwrap());
    let taking = snapshot_until_cancelled(&engine, id);
    prepare(&engine).unwrap();
    assert_eq!(
        taking.join().unwrap().unwrap(),
        CandidateSnapshotDto::none()
    );
    assert_eq!(engine.ports().videos(), 1, "only the new video is kept");
}

#[test]
fn dates_an_extracted_choreography_with_the_wall_clock() {
    let engine = engine();
    prepare(&engine).unwrap();
    let stored = engine.ports().store.lock().unwrap()[&source_of(URL)].clone();
    assert_eq!(
        stored.extraction_time(),
        Some(ExtractionTime::from_unix_secs(NOW_UNIX_SECS))
    );
    assert_eq!(
        stored.video_title().map(VideoTitle::as_str),
        Some("Fake dance")
    );
}

// Cameras.

#[test]
fn lists_the_cameras_with_their_indices() {
    let engine = engine();
    *engine.ports().cameras.lock().unwrap() = Ok(vec!["Front".into(), "USB".into()]);
    let cameras = engine.list_cameras().unwrap();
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
    *engine.ports().cameras.lock().unwrap() = Ok(Vec::new());
    assert_eq!(engine.list_cameras().unwrap(), []);
    *engine.ports().cameras.lock().unwrap() = Err(CameraError::Failed("no driver".into()));
    assert_eq!(code(engine.list_cameras()), ErrorCode::CameraFailed);
}

// Rounds.

#[test]
fn refuses_a_round_without_a_prepared_choreography() {
    let engine = engine();
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::NoChoreography
    );
    assert_eq!(engine.ports().open_cameras(), 0);
}

#[test]
fn refuses_a_bad_trim_or_settings_without_opening_the_camera() {
    let engine = engine();
    prepare(&engine).unwrap();
    let beyond = StartRoundRequest {
        trim: Some(DanceTrimRequest {
            start_secs: Some(20.0),
            end_secs: None,
        }),
        ..no_countdown()
    };
    assert_eq!(code(start(&engine, beyond).0), ErrorCode::InvalidTrim);
    let slow = StartRoundRequest {
        settings: Some(RoundSettingsRequest {
            countdown_secs: Some(60.0),
            ..RoundSettingsRequest::default()
        }),
        ..StartRoundRequest::default()
    };
    assert_eq!(code(start(&engine, slow).0), ErrorCode::InvalidSettings);
    for players in [0, 5] {
        let crowd = StartRoundRequest {
            players: Some(players),
            ..no_countdown()
        };
        assert_eq!(code(start(&engine, crowd).0), ErrorCode::InvalidSettings);
    }
    assert_eq!(engine.ports().open_cameras(), 0);
}

#[test]
fn starts_a_round_of_several_players_and_judges_each_of_them() {
    let engine = engine();
    prepare(&engine).unwrap();
    let pair = StartRoundRequest {
        players: Some(2),
        ..no_countdown()
    };
    let (started, events) = start(&engine, pair);
    let started = started.unwrap();
    assert_eq!(started.players, 2);
    assert!(eventually(PATIENCE, || events
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    engine
        .report_playback(PlaybackReport::Ended {
            position_secs: 10.0,
        })
        .unwrap();
    assert!(eventually(PATIENCE, || events
        .events()
        .last()
        .is_some_and(RoundEventDto::ends_the_round)));
    let all = events.events();
    // The video ends at once: each move is judged or unseen for each player.
    let settled = all
        .iter()
        .filter(|event| {
            matches!(
                event,
                RoundEventDto::MoveJudged { .. } | RoundEventDto::MoveUnseen { .. }
            )
        })
        .count();
    assert_eq!(settled, 2 * started.moves.len());
    let Some(RoundEventDto::Finished { scorecards, .. }) = all.last() else {
        panic!("{all:?}");
    };
    let players: Vec<_> = scorecards.iter().map(|card| card.player).collect();
    assert_eq!(players, [0, 1]);
}

// Dancer line-up.

/// Starts a round of as many players as `dancers`, each following their dancer, or of two
/// players following the reference dancer without `dancers`, then stops it.
fn start_and_stop(
    engine: &Engine<FakePorts>,
    dancers: Option<Vec<u32>>,
) -> Result<RoundStarted, IpcError> {
    let players = dancers
        .as_ref()
        .map_or(2, |dancers| u8::try_from(dancers.len()).unwrap());
    let (started, _events) = start(
        engine,
        StartRoundRequest {
            players: Some(players),
            dancers,
            ..no_countdown()
        },
    );
    engine.stop_round();
    started
}

#[test]
fn places_each_candidate_where_they_stand_in_the_video() {
    let engine = engine_with_poster();
    let prepared = prepare(&engine).unwrap();
    let positions: Vec<(u32, f32)> = prepared
        .candidates
        .iter()
        .map(|candidate| (candidate.track_id, candidate.stage_position.unwrap()))
        .collect();
    assert_eq!(positions.len(), 2);
    assert!(
        (positions[0].1 - 0.6).abs() < 1e-4,
        "the dancer: {positions:?}"
    );
    assert!(
        (positions[1].1 - 0.25).abs() < 1e-4,
        "the poster: {positions:?}"
    );
    assert_eq!(
        prepared.dancer_lineup, None,
        "everyone follows the reference dancer"
    );
}

#[test]
fn starts_a_round_where_each_player_follows_their_own_dancer() {
    let engine = engine_with_poster();
    let prepared = prepare(&engine).unwrap();
    // Player 1 follows the dancer, player 2 the poster, who never dances.
    let (started, events) = start(
        &engine,
        StartRoundRequest {
            players: Some(2),
            dancers: Some(vec![1, 0]),
            ..no_countdown()
        },
    );
    let started = started.unwrap();
    assert_eq!(started.players, 2);
    assert_eq!(started.dance_segments, prepared.dance_segments);
    assert_eq!(started.store_problems, Vec::<String>::new());
    assert_eq!(started.resting_players, [1], "the poster never dances");
    assert!(eventually(PATIENCE, || events
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    engine
        .report_playback(PlaybackReport::Ended {
            position_secs: 10.0,
        })
        .unwrap();
    assert!(eventually(PATIENCE, || events
        .events()
        .last()
        .is_some_and(RoundEventDto::ends_the_round)));
    let all = events.events();
    let outcomes_of = |player: u8| {
        all.iter()
            .filter(|event| match event {
                RoundEventDto::MoveJudged { scorecard, .. }
                | RoundEventDto::MoveUnseen { scorecard, .. } => scorecard.player == player,
                _ => false,
            })
            .count()
    };
    assert_eq!(outcomes_of(0), started.moves.len());
    assert_eq!(outcomes_of(1), 0, "the poster's moves rest player 2");
    let Some(RoundEventDto::Finished { scorecards, .. }) = all.last() else {
        panic!("{all:?}");
    };
    assert_eq!(scorecards.len(), 2);
    engine.stop_round();
}

/// A dance trim from `start_secs` to `end_secs`.
fn trim_request(start_secs: f64, end_secs: f64) -> DanceTrimRequest {
    DanceTrimRequest {
        start_secs: Some(start_secs),
        end_secs: Some(end_secs),
    }
}

#[test]
fn rests_a_player_whose_dancer_does_not_dance_inside_the_trim() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    // Player 1 follows the dancer, player 2 the poster, who never dances: with a trim, the
    // poster no longer gets the whole trim to dance.
    let (started, events) = start(
        &engine,
        StartRoundRequest {
            players: Some(2),
            dancers: Some(vec![1, 0]),
            trim: Some(trim_request(2.0, 4.0)),
            ..no_countdown()
        },
    );
    let started = started.unwrap();
    assert_eq!(started.resting_players, [1]);
    assert_eq!(
        started.dance_segments,
        [DanceSegmentDto {
            start_secs: 2.0,
            end_secs: 4.0
        }]
    );
    assert!(eventually(PATIENCE, || events
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    engine
        .report_playback(PlaybackReport::Ended {
            position_secs: 10.0,
        })
        .unwrap();
    assert!(eventually(PATIENCE, || events
        .events()
        .last()
        .is_some_and(RoundEventDto::ends_the_round)));
    let all = events.events();
    let player_two_outcomes = all
        .iter()
        .filter(|event| match event {
            RoundEventDto::MoveJudged { scorecard, .. }
            | RoundEventDto::MoveUnseen { scorecard, .. } => scorecard.player == 1,
            _ => false,
        })
        .count();
    assert_eq!(player_two_outcomes, 0, "player 2 rests for the whole round");
    let Some(RoundEventDto::Finished {
        scorecards,
        best_moments,
    }) = all.last()
    else {
        panic!("{all:?}");
    };
    assert_eq!(scorecards[1].score, 0);
    assert_eq!(scorecards[1].judged_moves + scorecards[1].unseen_moves, 0);
    assert!(best_moments.iter().all(|moment| moment.player != 1));
    engine.stop_round();
}

#[test]
fn every_player_dances_the_whole_trim_when_no_dancer_dances_inside_it() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    // Both players follow the poster, who never dances: the trim alone says what to dance.
    let (started, _events) = start(
        &engine,
        StartRoundRequest {
            players: Some(2),
            dancers: Some(vec![0, 0]),
            trim: Some(trim_request(2.0, 4.0)),
            ..no_countdown()
        },
    );
    let started = started.unwrap();
    assert_eq!(started.resting_players, Vec::<u8>::new());
    assert_eq!(started.moves.len(), 2);
    engine.stop_round();
}

#[test]
fn rests_a_player_until_their_dancer_enters_the_trim() {
    let ports = FakePorts::new();
    *ports.dancer.lock().unwrap() = Dancer::WithLateEntry;
    let engine = engine_with(ports);
    let prepared = prepare(&engine).unwrap();
    // Track 0 dances all along; track 1 enters halfway through the 10 s video.
    assert_eq!(prepared.reference_dancer, 0);
    let entry = prepared
        .candidates
        .iter()
        .find(|candidate| candidate.track_id == 1)
        .and_then(|candidate| candidate.dance_segments.first())
        .map(|segment| segment.start_secs)
        .unwrap();
    assert!((5.0..6.0).contains(&entry), "enters at {entry} s");
    let (started, events) = start(
        &engine,
        StartRoundRequest {
            players: Some(3),
            dancers: Some(vec![0, 1, 1]),
            trim: Some(trim_request(1.0, 9.0)),
            ..no_countdown()
        },
    );
    let started = started.unwrap();
    assert_eq!(started.resting_players, Vec::<u8>::new());
    assert_eq!(
        started.dance_segments,
        [DanceSegmentDto {
            start_secs: 1.0,
            end_secs: 9.0
        }],
        "the first dancer is on stage at the trim's start"
    );
    assert!(eventually(PATIENCE, || events
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    engine
        .report_playback(PlaybackReport::Ended {
            position_secs: 10.0,
        })
        .unwrap();
    assert!(eventually(PATIENCE, || events
        .events()
        .last()
        .is_some_and(RoundEventDto::ends_the_round)));
    let all = events.events();
    let moves_of = |player: u8| -> Vec<f64> {
        all.iter()
            .filter_map(|event| match event {
                RoundEventDto::MoveJudged {
                    dance_move,
                    scorecard,
                    ..
                }
                | RoundEventDto::MoveUnseen {
                    dance_move,
                    scorecard,
                    ..
                } if scorecard.player == player => Some(dance_move.start_secs),
                _ => None,
            })
            .collect()
    };
    assert_eq!(moves_of(0).len(), started.moves.len());
    let late = moves_of(1);
    assert_ne!(late, Vec::<f64>::new());
    assert!(
        late.iter().all(|&start| start + 0.5 >= entry),
        "player 2 rests until their dancer enters at {entry} s: {late:?}"
    );
    assert!(late.len() < started.moves.len());
    assert_eq!(moves_of(2), late, "player 3 follows the same late dancer");
    engine.stop_round();
}

#[test]
fn tells_each_candidates_own_dance_segments() {
    let engine = engine_with_poster();
    let prepared = prepare(&engine).unwrap();
    let dancer = prepared
        .candidates
        .iter()
        .find(|candidate| candidate.track_id == prepared.reference_dancer)
        .unwrap();
    assert_eq!(dancer.dance_segments, prepared.dance_segments);
    assert_ne!(dancer.dance_segments, [], "the dancer dances");
    let poster = prepared
        .candidates
        .iter()
        .find(|candidate| candidate.track_id != prepared.reference_dancer)
        .unwrap();
    assert_eq!(poster.dance_segments, [], "the poster never dances");
}

#[test]
fn remembers_the_dancer_lineup_of_the_last_round_for_the_next_preparation() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    start_and_stop(&engine, Some(vec![1, 0, 1])).unwrap();
    let again = prepare(&engine).unwrap();
    assert!(again.from_store);
    assert_eq!(again.dancer_lineup, Some(vec![1, 0, 1]));
    assert_eq!(again.reference_dancer, 1, "the reference dancer stays");

    start_and_stop(&engine, None).unwrap();
    let cleared = prepare(&engine).unwrap();
    assert_eq!(
        cleared.dancer_lineup, None,
        "a round of several players without a line-up clears it"
    );
}

#[test]
fn remembers_that_everyone_follows_one_dancer_apart_from_never_choosing() {
    let engine = engine_with_poster();
    assert_eq!(
        prepare(&engine).unwrap().dancer_lineup,
        None,
        "never chosen"
    );
    start_and_stop(&engine, Some(vec![1, 1])).unwrap();
    assert_eq!(
        prepare(&engine).unwrap().dancer_lineup,
        Some(vec![1, 1]),
        "everyone following the reference dancer by the line-up is the teacher's choice too"
    );
    start_and_stop(&engine, Some(vec![0, 1])).unwrap();
    start_and_stop(&engine, Some(vec![1, 1, 1])).unwrap();
    assert_eq!(
        prepare(&engine).unwrap().dancer_lineup,
        Some(vec![1, 1, 1]),
        "a line-up of one dancer replaces a line-up of different ones, as given"
    );
}

#[test]
fn leaves_the_kept_dancer_lineup_as_it_is_after_a_round_of_one_player() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    start_and_stop(&engine, Some(vec![1, 0])).unwrap();
    // The poster (track 0) never dances: a single player follows the reference dancer.
    for dancers in [None, Some(vec![1])] {
        let (started, _events) = start(
            &engine,
            StartRoundRequest {
                players: Some(1),
                dancers,
                ..no_countdown()
            },
        );
        engine.stop_round();
        started.unwrap();
    }
    assert_eq!(
        prepare(&engine).unwrap().dancer_lineup,
        Some(vec![1, 0]),
        "one player says nothing about whom several players follow"
    );
}

#[test]
fn keeps_the_dancer_lineup_when_the_store_cannot_remember_it() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    *engine.ports().store_save_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk full".into()));
    let started = start_and_stop(&engine, Some(vec![1, 0])).unwrap();
    assert_eq!(started.store_problems.len(), 1);
    assert!(started.store_problems[0].contains("disk full"));
    // The same line-up again changes nothing, so nothing is saved.
    let again = start_and_stop(&engine, Some(vec![1, 0])).unwrap();
    assert_eq!(again.store_problems, Vec::<String>::new());
}

// Last danced.

const OTHER_URL: &str = "https://example.com/other.mp4";

/// The video source ids of the library, in its order, with when each was last danced.
fn library_order(engine: &Engine<FakePorts>) -> Vec<(String, Option<u64>)> {
    library_entries(engine)
        .into_iter()
        .map(|entry| (entry.video_source_id, entry.last_danced_at))
        .collect()
}

/// Moves the fake wall clock on by `secs`.
fn wait_secs(engine: &Engine<FakePorts>, secs: u64) {
    *engine.ports().now.lock().unwrap() += Duration::from_secs(secs);
}

#[test]
fn dates_a_video_when_a_round_starts_and_lists_it_first() {
    let engine = engine();
    prepare(&engine).unwrap();
    wait_secs(&engine, 60);
    engine
        .prepare(&request(OTHER_URL), &RecordingSink::new())
        .unwrap();
    let other = "url:https://example.com/other.mp4".to_owned();
    assert_eq!(
        library_order(&engine),
        [(other.clone(), None), (SOURCE.to_owned(), None)],
        "never danced: the most recently extracted first"
    );

    prepare(&engine).unwrap();
    wait_secs(&engine, 60);
    let started = start_and_stop(&engine, None).unwrap();
    assert_eq!(started.store_problems, Vec::<String>::new());
    let danced = (NOW_UNIX_SECS + 120) * 1000;
    assert_eq!(
        library_order(&engine),
        [(SOURCE.to_owned(), Some(danced)), (other.clone(), None)],
        "the video danced comes first, though extracted earlier"
    );

    engine
        .prepare(&request(OTHER_URL), &RecordingSink::new())
        .unwrap();
    wait_secs(&engine, 1);
    start_and_stop(&engine, None).unwrap();
    assert_eq!(
        library_order(&engine),
        [
            (other, Some(danced + 1000)),
            (SOURCE.to_owned(), Some(danced))
        ],
        "the last danced first"
    );
}

#[test]
fn dates_each_round_again_and_keeps_the_date_for_the_next_preparation() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    start_and_stop(&engine, None).unwrap();
    wait_secs(&engine, 3600);
    start_and_stop(&engine, Some(vec![1, 0])).unwrap();
    let again = prepare(&engine).unwrap();
    assert!(again.from_store);
    assert_eq!(
        again.dancer_lineup,
        Some(vec![1, 0]),
        "the line-up is kept too"
    );
    assert_eq!(
        library_order(&engine),
        [(SOURCE.to_owned(), Some((NOW_UNIX_SECS + 3600) * 1000))]
    );
}

#[test]
fn starts_the_round_when_the_store_cannot_date_the_video() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().store_save_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk full".into()));
    let (started, events) = start(&engine, no_countdown());
    let started = started.unwrap();
    assert_eq!(started.store_problems.len(), 1);
    assert!(started.store_problems[0].contains("disk full"));
    assert!(
        eventually(PATIENCE, || events
            .events()
            .contains(&RoundEventDto::CountdownFinished)),
        "the round runs"
    );
    engine.stop_round();
    *engine.ports().store_save_error.lock().unwrap() = None;
    assert_eq!(
        library_order(&engine),
        [(SOURCE.to_owned(), None)],
        "the stored choreography stays as it was"
    );
}

#[test]
fn does_not_date_a_video_whose_round_did_not_start() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().live_models_error.lock().unwrap() =
        Some(PoseEstimatorError::ModelUnavailable("offline".into()));
    let (started, _events) = start(&engine, no_countdown());
    assert_eq!(code(started), ErrorCode::PoseModelUnavailable);
    assert_eq!(library_order(&engine), [(SOURCE.to_owned(), None)]);
}

#[test]
fn saves_nothing_for_a_second_round_in_the_same_second_with_the_same_line_up() {
    let engine = engine();
    prepare(&engine).unwrap();
    start_and_stop(&engine, None).unwrap();
    *engine.ports().store_save_error.lock().unwrap() =
        Some(ChoreographyStoreError::Unavailable("disk full".into()));
    let again = start_and_stop(&engine, None).unwrap();
    assert_eq!(
        again.store_problems,
        Vec::<String>::new(),
        "nothing changed"
    );
}

#[test]
fn dates_a_round_in_whole_seconds_whatever_the_clock_says() {
    use std::time::UNIX_EPOCH;

    use choreography::LastDanced;

    use super::last_danced;

    assert_eq!(
        last_danced(UNIX_EPOCH + Duration::from_millis(1_798_000_000_999)).unix_secs(),
        1_798_000_000
    );
    assert_eq!(last_danced(UNIX_EPOCH).unix_secs(), 0);
    assert_eq!(
        last_danced(UNIX_EPOCH - Duration::from_secs(3600)).unix_secs(),
        0,
        "a clock set before the epoch"
    );
    assert_eq!(
        last_danced(UNIX_EPOCH + Duration::from_secs(253_402_300_801)),
        LastDanced::LATEST,
        "a clock set past the year 9999"
    );
}

#[test]
fn refuses_dancers_that_do_not_fit_without_opening_the_camera_or_saving() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    for (dancers, expected) in [
        (vec![1, 7], ErrorCode::InvalidRequest),
        (vec![1], ErrorCode::InvalidSettings),
    ] {
        let (started, _events) = start(
            &engine,
            StartRoundRequest {
                players: Some(2),
                dancers: Some(dancers.clone()),
                ..no_countdown()
            },
        );
        assert_eq!(code(started), expected, "{dancers:?}");
    }
    assert_eq!(engine.ports().open_cameras(), 0);
    assert_eq!(
        prepare(&engine).unwrap().dancer_lineup,
        None,
        "nothing saved"
    );
}

#[test]
fn refuses_a_round_where_no_players_dancer_dances() {
    let engine = engine_with_poster();
    prepare(&engine).unwrap();
    let (started, _events) = start(
        &engine,
        StartRoundRequest {
            players: Some(2),
            dancers: Some(vec![0, 0]),
            ..no_countdown()
        },
    );
    assert_eq!(code(started), ErrorCode::NoDanceSegment);
    assert_eq!(engine.ports().open_cameras(), 0);
}

#[test]
fn refuses_bib_colours_that_do_not_fit_without_opening_the_camera() {
    let engine = engine();
    prepare(&engine).unwrap();
    for (players, bibs) in [
        (None, vec![BibColourDto::Red, BibColourDto::Red]),
        (Some(3), vec![BibColourDto::Red, BibColourDto::Blue]),
        (None, vec![]),
    ] {
        let request = StartRoundRequest {
            players,
            bibs: Some(bibs),
            ..no_countdown()
        };
        assert_eq!(code(start(&engine, request).0), ErrorCode::InvalidSettings);
    }
    assert_eq!(engine.ports().open_cameras(), 0);
}

#[test]
fn starts_a_round_by_bib_colour_and_falls_back_to_zones_for_an_unread_bib() {
    let engine = engine();
    prepare(&engine).unwrap();
    let request = StartRoundRequest {
        bibs: Some(vec![BibColourDto::Green, BibColourDto::Blue]),
        ..no_countdown()
    };
    let (started, events) = start(&engine, request);
    let started = started.unwrap();
    assert_eq!(started.players, 2);
    assert_eq!(
        started.bibs,
        Some(vec![BibColourDto::Green, BibColourDto::Blue])
    );
    // The fake camera films a tiny black frame: no torso colour can be read, so the player in
    // front of it is assigned by zone.
    assert!(eventually(PATIENCE, || events.events().iter().any(
        |event| {
            matches!(event, RoundEventDto::LivePoses { people, .. }
            if people.iter().any(|person| person.player.is_some()))
        }
    )));
    engine.stop_round();
}

#[test]
fn answers_null_bibs_for_a_round_by_zone() {
    let engine = engine();
    prepare(&engine).unwrap();
    let (started, _events) = start(&engine, no_countdown());
    assert_eq!(started.unwrap().bibs, None);
    engine.stop_round();
}

#[test]
fn reports_a_missing_camera_and_leaves_nothing_running() {
    let engine = engine();
    prepare(&engine).unwrap();
    let elsewhere = StartRoundRequest {
        camera_index: Some(3),
        ..no_countdown()
    };
    let (started, events) = start(&engine, elsewhere);
    assert_eq!(code(started), ErrorCode::CameraNotFound);
    assert_eq!(events.events(), []);
    assert_eq!(engine.ports().open_cameras(), 0);
    // Nothing is busy: the first camera works.
    let (started, _events) = start(&engine, no_countdown());
    started.unwrap();
    engine.stop_round();
}

#[test]
fn reports_a_camera_in_use() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.ports().camera.lock().unwrap().open_error =
        Some(CameraError::Unavailable("used by another app".into()));
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::CameraUnavailable
    );
}

#[test]
fn reports_missing_live_pose_models_without_opening_the_camera() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().live_models_error.lock().unwrap() =
        Some(PoseEstimatorError::ModelUnavailable("gone".into()));
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::PoseModelUnavailable
    );
    assert_eq!(engine.ports().open_cameras(), 0);
}

#[test]
fn runs_a_round_from_the_countdown_to_the_results() {
    let engine = engine();
    let prepared = prepare(&engine).unwrap();
    let (started, events) = start(&engine, no_countdown());
    let started = started.unwrap();

    let (width, height, frames_per_second) = CAMERA_FORMAT;
    assert_eq!(
        started.camera,
        CameraFormatDto {
            width,
            height,
            frames_per_second
        }
    );
    assert_eq!(started.countdown_secs, 0.0);
    assert_eq!(started.players, 1);
    assert_eq!(started.dance_segments, prepared.dance_segments);
    assert_ne!(started.moves.len(), 0);
    assert_eq!(engine.ports().open_cameras(), 1);

    // The UI plays the video once the countdown is over, and the player is filmed.
    assert!(eventually(PATIENCE, || events
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    assert!(eventually(PATIENCE, || events.events().iter().any(
        |event| matches!(
            event,
            RoundEventDto::LivePoses {
                timestamp_secs: Some(_),
                people,
                ..
            } if people.len() == 1 && people[0].player == Some(0)
        )
    )));
    engine
        .report_playback(PlaybackReport::TimeUpdate {
            position_secs: 0.25,
        })
        .unwrap();
    engine
        .report_playback(PlaybackReport::Ended {
            position_secs: 10.0,
        })
        .unwrap();
    // The round ends once the poses captured before the end of the video are in.
    assert!(eventually(PATIENCE, || events
        .events()
        .last()
        .is_some_and(RoundEventDto::ends_the_round)));

    let all = events.events();
    let round_events: Vec<_> = types(&all)
        .into_iter()
        .filter(|kind| kind != "livePoses")
        .collect();
    assert_eq!(
        round_events.first().map(String::as_str),
        Some("countdownFinished")
    );
    assert_eq!(round_events.last().map(String::as_str), Some("finished"));
    let settled = round_events
        .iter()
        .filter(|kind| *kind == "moveJudged" || *kind == "moveUnseen")
        .count();
    assert_eq!(settled, started.moves.len());
    assert!(all.last().unwrap().ends_the_round());

    // The camera is released once the round is over, and nothing follows its results.
    assert!(eventually(PATIENCE, || engine.ports().open_cameras() == 0));
    thread::sleep(Duration::from_millis(50));
    assert_eq!(events.events().len(), all.len());

    // Another round may start at once.
    let (again, _events) = start(&engine, no_countdown());
    again.unwrap();
    engine.stop_round();
}

#[test]
fn restarts_a_round_without_the_poses_or_best_moments_of_the_stopped_one() {
    let engine = engine();
    prepare(&engine).unwrap();
    // The first round takes the filmed player's poses, then the teacher restarts it.
    let (started, first) = start(&engine, no_countdown());
    started.unwrap();
    assert!(eventually(PATIENCE, || first
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    assert!(eventually(PATIENCE, || first.events().iter().any(
        |event| {
            matches!(
                event,
                RoundEventDto::LivePoses {
                    timestamp_secs: Some(_),
                    people,
                    ..
                } if !people.is_empty()
            )
        }
    )));
    engine.stop_round();
    assert!(matches!(
        first.events().last(),
        Some(RoundEventDto::Stopped { .. })
    ));

    // The new round never plays the video, so it takes no pose of its own: it ends with every
    // move unseen, and nothing of the first round's poses becomes a best moment.
    let (again, second) = start(&engine, no_countdown());
    again.unwrap();
    assert!(eventually(PATIENCE, || second
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    engine
        .report_playback(PlaybackReport::Ended {
            position_secs: 10.0,
        })
        .unwrap();
    assert!(eventually(PATIENCE, || second
        .events()
        .last()
        .is_some_and(RoundEventDto::ends_the_round)));
    let Some(RoundEventDto::Finished {
        scorecards,
        best_moments,
    }) = second.events().last().cloned()
    else {
        panic!("{:?}", second.events());
    };
    assert_eq!(scorecards[0].judged_moves, 0);
    assert_eq!(best_moments, []);
}

#[test]
fn counts_down_before_playing() {
    let engine = engine();
    prepare(&engine).unwrap();
    let one_second = StartRoundRequest {
        settings: Some(RoundSettingsRequest {
            countdown_secs: Some(1.0),
            ..RoundSettingsRequest::default()
        }),
        ..StartRoundRequest::default()
    };
    let (started, events) = start(&engine, one_second);
    assert_eq!(started.unwrap().countdown_secs, 1.0);
    let begun = std::time::Instant::now();
    assert!(eventually(PATIENCE, || events
        .events()
        .contains(&RoundEventDto::CountdownFinished)));
    assert!(begun.elapsed() >= Duration::from_millis(900));
    let round_events: Vec<_> = types(&events.events())
        .into_iter()
        .filter(|kind| kind != "livePoses")
        .collect();
    assert_eq!(round_events, ["countdownTick", "countdownFinished"]);
    engine.stop_round();
}

#[test]
fn stops_a_round_and_releases_the_camera_before_returning() {
    let engine = engine();
    prepare(&engine).unwrap();
    let (started, events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    assert!(eventually(PATIENCE, || types(&events.events())
        .contains(&"livePoses".to_owned())));

    engine.stop_round();
    assert_eq!(engine.ports().open_cameras(), 0);
    let sent = events.events();
    assert!(matches!(sent.last(), Some(RoundEventDto::Stopped { .. })));
    thread::sleep(Duration::from_millis(50));
    assert_eq!(events.events().len(), sent.len());

    // Stopping again, or reporting playback, does nothing.
    engine.stop_round();
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 0.0 })
        .unwrap();
    assert_eq!(events.events().len(), sent.len());
}

#[test]
fn is_busy_during_a_round() {
    let engine = engine();
    prepare(&engine).unwrap();
    let (started, _events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    assert_eq!(code(start(&engine, no_countdown()).0), ErrorCode::Busy);
    assert_eq!(code(prepare(&engine)), ErrorCode::Busy);
    assert_eq!(code(engine.discard()), ErrorCode::Busy);
    engine.stop_round();
    engine.discard().unwrap();
    assert_eq!(engine.ports().videos(), 0);
}

#[test]
fn reports_a_stalled_camera_and_its_recovery() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.ports().camera.lock().unwrap().stall = Some((3, Duration::from_millis(600)));
    let (started, events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    assert!(eventually(PATIENCE, || types(&events.events())
        .contains(&"cameraRecovered".to_owned())));
    let kinds: Vec<_> = types(&events.events())
        .into_iter()
        .filter(|kind| kind.starts_with("camera"))
        .collect();
    assert_eq!(kinds, ["cameraStalled", "cameraRecovered"]);
    engine.stop_round();
}

#[test]
fn reports_a_disconnected_camera_and_keeps_the_round_until_stopped() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.ports().camera.lock().unwrap().disconnect_after = Some(3);
    let (started, events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    assert!(eventually(PATIENCE, || types(&events.events())
        .contains(&"cameraFailed".to_owned())));
    let failed_at = events.events().len();
    thread::sleep(Duration::from_millis(50));
    assert!(
        types(&events.events()[failed_at..])
            .iter()
            .all(|kind| kind != "livePoses")
    );
    assert_eq!(engine.ports().open_cameras(), 0);
    assert_eq!(code(prepare(&engine)), ErrorCode::Busy);
    engine.stop_round();
    assert!(matches!(
        events.events().last(),
        Some(RoundEventDto::Stopped { .. })
    ));
}

#[test]
fn stops_a_round_the_ui_no_longer_listens_to() {
    let engine = engine();
    prepare(&engine).unwrap();
    let (started, events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    events.close();
    assert!(eventually(PATIENCE, || engine.ports().open_cameras() == 0));
    // The engine is free again.
    prepare(&engine).unwrap();
}

#[test]
fn ignores_playback_reports_outside_a_round() {
    let engine = engine();
    engine
        .report_playback(PlaybackReport::Playing { position_secs: 1.0 })
        .unwrap();
    prepare(&engine).unwrap();
    engine
        .report_playback(PlaybackReport::Ended { position_secs: 1.0 })
        .unwrap();
}

#[test]
fn rejects_a_playback_report_with_an_invalid_position_even_outside_a_round() {
    let engine = engine();
    let report = PlaybackReport::Seeked {
        position_secs: -1.0,
    };
    assert_eq!(
        code(engine.report_playback(report)),
        ErrorCode::InvalidRequest
    );
}

#[test]
fn shuts_down_the_round_the_camera_and_the_video() {
    let engine = engine();
    prepare(&engine).unwrap();
    let (started, events) = start(&engine, StartRoundRequest::default());
    started.unwrap();
    engine.shut_down();
    assert_eq!(engine.ports().open_cameras(), 0);
    assert_eq!(engine.ports().videos(), 0);
    assert!(matches!(
        events.events().last(),
        Some(RoundEventDto::Stopped { .. })
    ));
    assert_eq!(code(prepare(&engine)), ErrorCode::Cancelled);
}

#[test]
fn shuts_down_a_preparation_in_progress() {
    let engine = engine();
    let preparing = prepare_until_cancelled(&engine);
    engine.shut_down();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
    assert_eq!(engine.ports().videos(), 0);
}

// Playback cache.

/// The fake wall clock's time now.
fn fake_now(engine: &Engine<FakePorts>) -> std::time::SystemTime {
    *engine.ports().now.lock().unwrap()
}

#[test]
fn keeps_a_downloaded_video_in_the_playback_cache() {
    let engine = engine();
    prepare(&engine).unwrap();
    assert_eq!(engine.ports().downloads(), 1);
    let cache = engine.ports().cache.lock().unwrap().clone();
    assert_eq!(cache.len(), 1);
    assert_eq!(cache[&source_of(URL)].last_used, fake_now(&engine));
}

#[test]
fn prepares_a_cached_video_without_any_download() {
    let engine = engine();
    engine.ports().cache_video(URL, fake_now(&engine));
    let progress = RecordingSink::new();
    let prepared = engine.prepare(&request(URL), &progress).unwrap();
    assert_eq!(engine.ports().downloads(), 0, "a cache hit");
    assert!(
        progress
            .events()
            .iter()
            .all(|event| !matches!(event, PreparationProgress::Downloading { .. })),
        "no download progress"
    );
    // The loading screen still gets the video's title and thumbnail, first.
    assert!(matches!(
        &progress.events()[0],
        PreparationProgress::VideoFetched {
            title: Some(_),
            thumbnail: Some(_)
        }
    ));
    assert_eq!(
        prepared.video_path,
        "C:/cache/videos/video-cached/video.mp4"
    );
    assert_eq!(prepared.video_source_id, SOURCE);
    assert_eq!(engine.ports().videos(), 1, "in use while prepared");
}

#[test]
fn dances_a_video_again_without_downloading_it_again() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    let progress = RecordingSink::new();
    let again = engine.prepare(&request(URL), &progress).unwrap();
    assert!(again.from_store);
    assert_eq!(engine.ports().downloads(), 1, "downloaded once");
    let events = progress.events();
    assert_eq!(
        events.len(),
        1,
        "nothing to download or extract: {events:?}"
    );
    assert!(
        matches!(events[0], PreparationProgress::VideoFetched { .. }),
        "only the video fetched, for the loading screen"
    );
}

#[test]
fn downloads_a_video_again_when_the_cache_no_longer_holds_it() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    // Expired, evicted or damaged: the cache misses it.
    engine.ports().cache.lock().unwrap().clear();
    let progress = RecordingSink::new();
    engine.prepare(&request(URL), &progress).unwrap();
    assert_eq!(engine.ports().downloads(), 2);
    assert!(matches!(
        progress.events()[0],
        PreparationProgress::Downloading { .. }
    ));
    assert!(
        engine
            .ports()
            .cache
            .lock()
            .unwrap()
            .contains_key(&source_of(URL))
    );
}

#[test]
fn dates_a_cached_video_when_it_is_prepared_again() {
    let engine = engine();
    let a_day_ago = fake_now(&engine) - Duration::from_hours(24);
    engine.ports().cache_video(URL, a_day_ago);
    prepare(&engine).unwrap();
    assert_eq!(
        engine.ports().cache.lock().unwrap()[&source_of(URL)].last_used,
        fake_now(&engine)
    );
}

#[test]
fn reanalyses_a_cached_video_without_downloading_it() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    let progress = RecordingSink::new();
    let reanalysed = reanalyse(&engine, SOURCE, &progress).unwrap();
    assert!(!reanalysed.from_store);
    assert_eq!(engine.ports().downloads(), 1, "the cached video is reused");
    let events = progress.events();
    assert!(
        matches!(events[0], PreparationProgress::VideoFetched { .. }),
        "no download first, the video fetched at once"
    );
    assert_eq!(events[1], PreparationProgress::PreparingPoseModels);
}

#[test]
fn marks_the_video_used_when_a_round_starts() {
    let engine = engine();
    prepare(&engine).unwrap();
    wait_secs(&engine, 3600);
    start_and_stop(&engine, None).unwrap();
    assert_eq!(
        *engine.ports().marked_used.lock().unwrap(),
        [source_of(URL)]
    );
    assert_eq!(
        engine.ports().cache.lock().unwrap()[&source_of(URL)].last_used,
        fake_now(&engine),
        "seven days from the last dance"
    );
}

#[test]
fn marks_nothing_used_when_a_round_fails_to_start() {
    let engine = engine();
    prepare(&engine).unwrap();
    *engine.ports().cameras.lock().unwrap() = Ok(Vec::new());
    let (started, _events) = start(&engine, no_countdown());
    assert!(started.is_err());
    assert_eq!(*engine.ports().marked_used.lock().unwrap(), []);
}

#[test]
fn cleans_the_cache_up_after_preparations_discards_and_stopped_rounds() {
    let engine = engine();
    assert_eq!(engine.ports().clean_ups(), 0);
    prepare(&engine).unwrap();
    assert_eq!(engine.ports().clean_ups(), 1, "after the preparation");
    start_and_stop(&engine, None).unwrap();
    assert_eq!(engine.ports().clean_ups(), 2, "after the round");
    engine.discard().unwrap();
    assert_eq!(engine.ports().clean_ups(), 3, "after the discard");
    engine.discard().unwrap();
    engine.stop_round();
    assert_eq!(
        engine.ports().clean_ups(),
        3,
        "nothing discarded or stopped: nothing to clean up"
    );
}

#[test]
fn cleans_the_cache_up_after_a_failed_or_cancelled_preparation_too() {
    let engine = engine();
    *engine.ports().download.lock().unwrap() =
        Download::Fails(VideoSourceError::Network("timed out".into()));
    assert_eq!(code(prepare(&engine)), ErrorCode::Network);
    assert_eq!(engine.ports().clean_ups(), 1);
    let preparing = prepare_until_cancelled(&engine);
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
    assert_eq!(engine.ports().clean_ups(), 2);
    assert_eq!(
        engine.ports().cache.lock().unwrap().len(),
        0,
        "nothing partial cached"
    );
}

#[test]
fn tells_which_library_entries_are_cached_and_how_much_the_cache_takes() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine
        .prepare(&request(OTHER_URL), &RecordingSink::new())
        .unwrap();
    engine.discard().unwrap();
    engine
        .ports()
        .cache
        .lock()
        .unwrap()
        .remove(&source_of(OTHER_URL));
    // A cached video whose library entry is gone still takes space.
    engine.ports().cache_video(
        "https://www.youtube.com/watch?v=zzzzzzzzzzz",
        fake_now(&engine),
    );
    let library = engine.list_choreographies();
    let cached: Vec<(String, Option<u64>)> = library
        .entries
        .iter()
        .map(|entry| (entry.video_source_id.clone(), entry.cached_bytes))
        .collect();
    assert_eq!(
        cached,
        [
            ("url:https://example.com/other.mp4".to_owned(), None),
            (SOURCE.to_owned(), Some(super::fakes::VIDEO_BYTES)),
        ]
    );
    assert_eq!(library.playback_cache_bytes, 2 * super::fakes::VIDEO_BYTES);
}

#[test]
fn tells_an_empty_cache_with_an_empty_library() {
    let library = engine().list_choreographies();
    assert_eq!(library.entries, []);
    assert_eq!(library.playback_cache_bytes, 0);
}

#[test]
fn empties_the_playback_cache_and_tells_the_space_freed() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine.ports().cache_video(OTHER_URL, fake_now(&engine));
    let emptied = engine.empty_playback_cache().unwrap();
    assert_eq!(emptied.freed_bytes, 2 * super::fakes::VIDEO_BYTES);
    assert_eq!(engine.ports().cache.lock().unwrap().len(), 0);
    assert_eq!(
        engine.ports().videos(),
        0,
        "the prepared video is discarded"
    );
    assert_eq!(
        code(start(&engine, no_countdown()).0),
        ErrorCode::NoChoreography
    );
    assert_eq!(library_entries(&engine).len(), 1, "the library stays");
    assert_eq!(library_entries(&engine)[0].cached_bytes, None);
}

#[test]
fn empties_an_empty_playback_cache() {
    let engine = engine();
    assert_eq!(engine.empty_playback_cache().unwrap().freed_bytes, 0);
}

#[test]
fn refuses_to_empty_the_playback_cache_while_preparing_or_during_a_round() {
    let engine = engine();
    let preparing = prepare_until_cancelled(&engine);
    assert_eq!(code(engine.empty_playback_cache()), ErrorCode::Busy);
    engine.cancel_preparation();
    let _ = preparing.join().unwrap();

    *engine.ports().download.lock().unwrap() = Download::Succeeds;
    prepare(&engine).unwrap();
    let (started, _events) = start(&engine, no_countdown());
    started.unwrap();
    assert_eq!(code(engine.empty_playback_cache()), ErrorCode::Busy);
    assert_eq!(
        engine.ports().cache.lock().unwrap().len(),
        1,
        "nothing changed"
    );
    engine.stop_round();
    assert!(engine.empty_playback_cache().is_ok());
}

#[test]
fn deletes_the_cached_video_with_its_library_entry() {
    let engine = engine();
    prepare(&engine).unwrap();
    engine
        .prepare(&request(OTHER_URL), &RecordingSink::new())
        .unwrap();
    delete(&engine, SOURCE).unwrap();
    let cache = engine.ports().cache.lock().unwrap().clone();
    assert!(!cache.contains_key(&source_of(URL)));
    assert!(cache.contains_key(&source_of(OTHER_URL)), "the others stay");
}

// The colleagues' server.

/// What the fake colleagues' server shares: the analysis this video's extraction makes on
/// another computer.
fn colleague_s_analysis(video_secs: u64) -> choreography::SharedAnalysis {
    let other = engine_with(FakePorts::lasting(video_secs));
    other.ports().colleagues.connect_ready(true);
    prepare(&other).unwrap();
    let offered = other.ports().colleagues.offered.lock().unwrap().clone();
    assert_eq!(offered.len(), 1);
    offered.into_iter().next().unwrap()
}

/// An engine connected to a fake colleagues' server holding `analyses`, sharing as `sharing`
/// says.
fn engine_with_colleagues(
    sharing: bool,
    analyses: Vec<choreography::SharedAnalysis>,
) -> Arc<Engine<FakePorts>> {
    let engine = engine();
    let colleagues = &engine.ports().colleagues;
    colleagues.connect_ready(sharing);
    colleagues.analyses.lock().unwrap().extend(
        analyses
            .into_iter()
            .map(|analysis| (analysis.key(), analysis)),
    );
    engine
}

fn tags(events: &[PreparationProgress]) -> Vec<String> {
    events
        .iter()
        .map(|event| {
            serde_json::to_value(event).unwrap()["type"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[test]
fn dances_a_colleague_s_analysis_without_extracting() {
    let shared = colleague_s_analysis(10);
    let engine = engine_with_colleagues(true, vec![shared.clone()]);
    let progress = RecordingSink::new();
    let prepared = engine.prepare(&request(URL), &progress).unwrap();

    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Colleagues);
    assert!(!prepared.from_store);
    assert_ne!(prepared.dance_segments.len(), 0);
    assert_eq!(
        tags(&progress.events()),
        [
            "downloading",
            "downloading",
            "videoFetched",
            "lookingUpSharedAnalysis",
            "downloadingSharedAnalysis",
            "downloadingSharedAnalysis",
        ]
    );
    assert_eq!(
        progress.events().last(),
        Some(&PreparationProgress::DownloadingSharedAnalysis {
            downloaded_bytes: ANALYSIS_BYTES,
            total_bytes: Some(ANALYSIS_BYTES)
        })
    );
    let colleagues = &engine.ports().colleagues;
    assert_eq!(*colleagues.looked_up.lock().unwrap(), [shared.key()]);
    assert_eq!(
        colleagues.offered.lock().unwrap().len(),
        0,
        "nothing new to share"
    );
    // Kept, with the title of this download, so that the next time is the store.
    let stored = engine.ports().store.lock().unwrap()[&source_of(URL)].clone();
    assert_eq!(stored.video_title().unwrap().as_str(), "Fake dance");
    let again = prepare(&engine).unwrap();
    assert_eq!(again.analysis_origin, AnalysisOriginDto::Store);
    assert_eq!(colleagues.looked_up.lock().unwrap().len(), 1);
}

#[test]
fn extracts_and_offers_the_analysis_when_no_colleague_shared_it() {
    let engine = engine_with_colleagues(true, vec![]);
    let progress = RecordingSink::new();
    let prepared = engine.prepare(&request(URL), &progress).unwrap();

    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Extracted);
    assert_eq!(
        tags(&progress.events())[2..5],
        [
            "videoFetched",
            "lookingUpSharedAnalysis",
            "preparingPoseModels"
        ]
    );
    let offered = engine.ports().colleagues.offered.lock().unwrap().clone();
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].source(), &source_of(URL));
    assert_eq!(offered[0].video_title().as_str(), "Fake dance");
}

#[test]
fn shares_nothing_with_analysis_sharing_off_but_still_looks_up() {
    let engine = engine_with_colleagues(false, vec![]);
    let prepared = prepare(&engine).unwrap();
    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Extracted);
    let colleagues = &engine.ports().colleagues;
    assert_eq!(colleagues.looked_up.lock().unwrap().len(), 1);
    assert_eq!(colleagues.offered.lock().unwrap().len(), 0);
}

#[test]
fn extracts_when_the_server_fails() {
    for failure in [
        choreography::SharedAnalysesError::Unreachable("timed out".into()),
        choreography::SharedAnalysesError::KeyRefused,
        choreography::SharedAnalysesError::Invalid("not gzip".into()),
    ] {
        let engine = engine_with_colleagues(true, vec![]);
        *engine.ports().colleagues.find_error.lock().unwrap() = Some(failure);
        let prepared = prepare(&engine).unwrap();
        assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Extracted);
        assert_eq!(engine.ports().colleagues.offered.lock().unwrap().len(), 1);
    }
}

#[test]
fn extracts_when_the_shared_analysis_does_not_fit_the_local_copy() {
    // A colleague's copy of the video lasts 30 s; this one, 10 s.
    let engine = engine_with_colleagues(true, vec![colleague_s_analysis(30)]);
    let progress = RecordingSink::new();
    let prepared = engine.prepare(&request(URL), &progress).unwrap();
    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Extracted);
    assert_eq!(prepared.duration_secs, 10.0);
    assert!(tags(&progress.events()).contains(&"preparingPoseModels".to_owned()));
}

#[test]
fn leaves_a_server_alone_that_failed_lately_or_refused_the_key() {
    for health in [ServerHealth::Unreachable, ServerHealth::KeyRefused] {
        let engine = engine_with_colleagues(true, vec![colleague_s_analysis(10)]);
        engine.ports().colleagues.set_health(health);
        let progress = RecordingSink::new();
        let prepared = engine.prepare(&request(URL), &progress).unwrap();
        assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Extracted);
        assert!(!tags(&progress.events()).contains(&"lookingUpSharedAnalysis".to_owned()));
        assert_eq!(engine.ports().colleagues.looked_up.lock().unwrap().len(), 0);
    }
}

#[test]
fn never_asks_the_server_for_a_video_off_youtube() {
    let engine = engine_with_colleagues(true, vec![]);
    let progress = RecordingSink::new();
    let prepared = engine.prepare(&request(OTHER_URL), &progress).unwrap();
    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Extracted);
    let colleagues = &engine.ports().colleagues;
    assert_eq!(colleagues.looked_up.lock().unwrap().len(), 0);
    assert_eq!(colleagues.offered.lock().unwrap().len(), 0, "never shared");
}

#[test]
fn prepares_as_before_without_a_server() {
    let engine = engine();
    let progress = RecordingSink::new();
    let prepared = engine.prepare(&request(URL), &progress).unwrap();
    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Extracted);
    assert!(!tags(&progress.events()).contains(&"lookingUpSharedAnalysis".to_owned()));
    assert_eq!(engine.ports().colleagues.offered.lock().unwrap().len(), 0);
}

#[test]
fn re_analysis_never_asks_the_server_but_offers_its_extraction() {
    let engine = engine();
    prepare(&engine).unwrap();
    let colleagues = &engine.ports().colleagues;
    colleagues.connect_ready(true);
    colleagues
        .analyses
        .lock()
        .unwrap()
        .insert(colleague_s_analysis(10).key(), colleague_s_analysis(10));
    let progress = RecordingSink::new();
    let reanalysed = reanalyse(&engine, SOURCE, &progress).unwrap();
    assert_eq!(reanalysed.analysis_origin, AnalysisOriginDto::Extracted);
    assert!(!tags(&progress.events()).contains(&"lookingUpSharedAnalysis".to_owned()));
    assert_eq!(colleagues.looked_up.lock().unwrap().len(), 0);
    assert_eq!(colleagues.offered.lock().unwrap().len(), 1);
}

#[test]
fn sends_the_sharing_queue_after_every_preparation() {
    let engine = engine_with_colleagues(true, vec![]);
    prepare(&engine).unwrap();
    assert_eq!(engine.ports().colleagues.queue_sends(), 1);
    *engine.ports().download.lock().unwrap() =
        Download::Fails(VideoSourceError::Network("offline".into()));
    engine.ports().cache.lock().unwrap().clear();
    engine.ports().store.lock().unwrap().clear();
    assert_eq!(code(prepare(&engine)), ErrorCode::Network);
    assert_eq!(engine.ports().colleagues.queue_sends(), 2);
    engine.send_sharing_queue();
    assert_eq!(engine.ports().colleagues.queue_sends(), 3);
}

#[test]
fn cancelling_a_lookup_cancels_the_preparation_before_the_pose_models() {
    let engine = engine_with_colleagues(true, vec![]);
    engine
        .ports()
        .colleagues
        .find_until_cancelled
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let progress = Arc::new(RecordingSink::new());
    let preparing = {
        let (engine, progress) = (Arc::clone(&engine), Arc::clone(&progress));
        thread::spawn(move || engine.prepare(&request(URL), &*progress))
    };
    assert!(eventually(PATIENCE, || !engine
        .ports()
        .colleagues
        .looked_up
        .lock()
        .unwrap()
        .is_empty()));
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
    assert!(!tags(&progress.events()).contains(&"preparingPoseModels".to_owned()));
    assert_eq!(engine.ports().colleagues.offered.lock().unwrap().len(), 0);
}

fn invitation_request(text: &str) -> ConnectColleaguesServerRequest {
    ConnectColleaguesServerRequest {
        invitation: text.into(),
    }
}

fn valid_invitation() -> String {
    let key = sharing::AccessKey::from_values([7; sharing::RANDOM_SYMBOLS]).unwrap();
    format!("https://ballaconme.example.org/#{}", key.header_value())
}

#[test]
fn connects_to_a_colleagues_server_and_tells_it_without_the_key() {
    let engine = engine();
    assert_eq!(
        engine.colleagues_server(),
        ColleaguesServerDto::NotConnected
    );
    let connected = engine
        .connect_colleagues_server(&invitation_request(&valid_invitation()))
        .unwrap();
    assert_eq!(
        connected,
        ColleaguesServerDto::Connected {
            host: "ballaconme.example.org".into(),
            label: "Anna".into(),
            sharing: true,
            status: ServerStatusDto::Ready,
        }
    );
    assert_eq!(engine.colleagues_server(), connected);
    let wire = serde_json::to_string(&connected).unwrap();
    assert!(!wire.contains(&valid_invitation()[31..40]), "{wire}");
    assert_eq!(engine.ports().colleagues.queue_sends(), 1);
}

#[test]
fn tells_why_connecting_to_a_colleagues_server_failed() {
    let engine = engine();
    assert_eq!(
        code(engine.connect_colleagues_server(&invitation_request("https://example.org/"))),
        ErrorCode::InvalidInvitation
    );
    for (connecting, expected) in [
        (Connecting::Unreachable, ErrorCode::Network),
        (Connecting::KeyRefused, ErrorCode::AccessKeyRefused),
        (Connecting::NotAServer, ErrorCode::ServerIncompatible),
    ] {
        *engine.ports().colleagues.connecting.lock().unwrap() = connecting;
        assert_eq!(
            code(engine.connect_colleagues_server(&invitation_request(&valid_invitation()))),
            expected
        );
        assert_eq!(
            engine.colleagues_server(),
            ColleaguesServerDto::NotConnected
        );
    }
}

#[test]
fn switches_analysis_sharing_and_forgets_the_server() {
    let engine = engine();
    assert_eq!(
        code(engine.set_analysis_sharing(SetAnalysisSharingRequest { sharing: false })),
        ErrorCode::InvalidRequest
    );
    engine
        .connect_colleagues_server(&invitation_request(&valid_invitation()))
        .unwrap();
    let off = engine
        .set_analysis_sharing(SetAnalysisSharingRequest { sharing: false })
        .unwrap();
    assert!(matches!(
        off,
        ColleaguesServerDto::Connected { sharing: false, .. }
    ));
    // Connecting again keeps the switch.
    let again = engine
        .connect_colleagues_server(&invitation_request(&valid_invitation()))
        .unwrap();
    assert!(matches!(
        again,
        ColleaguesServerDto::Connected { sharing: false, .. }
    ));
    engine.disconnect_colleagues_server().unwrap();
    assert_eq!(
        engine.colleagues_server(),
        ColleaguesServerDto::NotConnected
    );
    engine.disconnect_colleagues_server().unwrap();
}

#[test]
fn connects_during_a_preparation() {
    let engine = engine();
    let preparing = prepare_until_cancelled(&engine);
    assert!(
        engine
            .connect_colleagues_server(&invitation_request(&valid_invitation()))
            .is_ok()
    );
    engine.cancel_preparation();
    assert_eq!(code(preparing.join().unwrap()), ErrorCode::Cancelled);
}

// The community library.

/// The community entry of the youtube.com video `video_id`, titled `title`, of this app's
/// analysis profile, shared on 12 December 2026 and downloaded `downloads` times.
fn community_entry(video_id: &str, title: &str, downloads: u64) -> choreography::CommunityEntry {
    let source = source_of(&format!("https://youtu.be/{video_id}"));
    let profile = super::analysis_profile(choreography::FrameRate::new(10.0).unwrap()).unwrap();
    choreography::CommunityEntry::new(
        profile.key_of(&source).unwrap(),
        source,
        VideoTitle::new(title).unwrap(),
        Duration::from_secs(185),
        choreography::ShareDate::parse("2026-12-12").unwrap(),
        downloads,
    )
    .unwrap()
}

/// `count` community entries, `video00000a`, `video00000b`… titled "Dance 1", "Dance 2"…
fn community_entries(count: u8) -> Vec<choreography::CommunityEntry> {
    (0..count)
        .map(|index| {
            let id = format!("video00000{}", char::from(b'a' + index));
            community_entry(&id, &format!("Dance {}", index + 1), u64::from(index))
        })
        .collect()
}

fn community_request(page: u32, search: Option<&str>, retry: bool) -> ListCommunityDancesRequest {
    ListCommunityDancesRequest {
        page,
        search: search.map(str::to_owned),
        retry,
    }
}

fn community_page(
    engine: &Engine<FakePorts>,
    request: &ListCommunityDancesRequest,
) -> CommunityDancesDto {
    engine.list_community_dances(request).unwrap()
}

/// The entries of a page, or a panic for another state.
fn dances_of(listed: CommunityDancesDto) -> (u32, u64, u64, Vec<CommunityDanceDto>) {
    match listed {
        CommunityDancesDto::Page {
            page,
            total,
            page_count,
            entries,
            per_page,
        } => {
            assert_eq!(per_page, 8, "the 4 × 2 grid");
            (page, total, page_count, entries)
        }
        other => panic!("not a page: {other:?}"),
    }
}

#[test]
fn lists_no_community_library_without_a_colleagues_server() {
    let engine = engine();
    engine
        .ports()
        .colleagues
        .community
        .lock()
        .unwrap()
        .extend(community_entries(2));
    assert_eq!(
        community_page(&engine, &community_request(1, None, false)),
        CommunityDancesDto::NotConnected
    );
    assert_eq!(
        community_page(&engine, &community_request(1, None, true)),
        CommunityDancesDto::NotConnected
    );
    assert!(engine.ports().colleagues.browsed.lock().unwrap().is_empty());
}

#[test]
fn lists_a_community_page_marking_the_dances_already_in_the_library() {
    let engine = engine_with_colleagues(true, vec![]);
    prepare(&engine).unwrap();
    let mine = community_entry("abcdefghijk", "Fake dance", 5);
    {
        let mut community = engine.ports().colleagues.community.lock().unwrap();
        community.push(mine.clone());
        community.extend(community_entries(2));
    }
    let (page, total, page_count, entries) =
        dances_of(community_page(&engine, &community_request(1, None, false)));
    assert_eq!((page, total, page_count), (1, 3, 1));
    assert_eq!(
        entries[0],
        CommunityDanceDto {
            key: mine.key().to_string(),
            video_source_id: "youtube:abcdefghijk".into(),
            video_url: "https://www.youtube.com/watch?v=abcdefghijk".into(),
            title: "Fake dance".into(),
            duration_secs: 185.0,
            shared_on: "2026-12-12".into(),
            downloads: 5,
            in_library: true,
        }
    );
    assert!(entries[1..].iter().all(|entry| !entry.in_library));
    let browsed = engine.ports().colleagues.browsed.lock().unwrap().clone();
    assert_eq!(
        browsed,
        [(choreography::CommunityQuery::first_page(), false)]
    );
    let wire = serde_json::to_string(&entries).unwrap();
    assert!(!wire.contains("Anna"), "never who shared it: {wire}");
}

#[test]
fn pages_and_searches_the_community_library_on_the_server() {
    let engine = engine_with_colleagues(true, vec![]);
    engine
        .ports()
        .colleagues
        .community
        .lock()
        .unwrap()
        .extend(community_entries(10));
    let (page, total, page_count, entries) =
        dances_of(community_page(&engine, &community_request(2, None, false)));
    assert_eq!((page, total, page_count), (2, 10, 2));
    let titles: Vec<&str> = entries.iter().map(|entry| entry.title.as_str()).collect();
    assert_eq!(titles, ["Dance 9", "Dance 10"]);
    let (_, total, page_count, entries) = dances_of(community_page(
        &engine,
        &community_request(1, Some(" DÀNCE 1"), false),
    ));
    assert_eq!((total, page_count), (2, 1), "Dance 1 and Dance 10");
    assert_eq!(entries.len(), 2);
    let (_, total, page_count, entries) = dances_of(community_page(
        &engine,
        &community_request(1, Some("salsa"), false),
    ));
    assert_eq!((total, page_count, entries.len()), (0, 1, 0));
    let (_, total, _, entries) =
        dances_of(community_page(&engine, &community_request(5, None, false)));
    assert_eq!(
        (total, entries.len()),
        (10, 0),
        "a page past the last one is empty"
    );
    let searched = engine.ports().colleagues.browsed.lock().unwrap()[1]
        .0
        .clone();
    assert_eq!(searched.search().unwrap().as_str(), "dance 1");
}

#[test]
fn tells_a_refused_key_without_asking_the_server_unless_the_teacher_retries() {
    let engine = engine_with_colleagues(true, vec![]);
    engine
        .ports()
        .colleagues
        .set_health(ServerHealth::KeyRefused);
    assert_eq!(
        community_page(&engine, &community_request(1, None, false)),
        CommunityDancesDto::KeyRefused
    );
    assert!(engine.ports().colleagues.browsed.lock().unwrap().is_empty());
    *engine.ports().colleagues.browse_error.lock().unwrap() =
        Some(choreography::SharedAnalysesError::KeyRefused);
    assert_eq!(
        community_page(&engine, &community_request(1, None, true)),
        CommunityDancesDto::KeyRefused
    );
    *engine.ports().colleagues.browse_error.lock().unwrap() = None;
    let (_, total, _, _) = dances_of(community_page(&engine, &community_request(1, None, true)));
    assert_eq!(total, 0);
    assert_eq!(engine.ports().colleagues.browsed.lock().unwrap().len(), 2);
}

#[test]
fn tells_an_unreachable_server_and_asks_it_again_when_the_teacher_retries() {
    let engine = engine_with_colleagues(true, vec![]);
    *engine.ports().colleagues.browse_error.lock().unwrap() = Some(
        choreography::SharedAnalysesError::Unreachable("timed out".into()),
    );
    assert_eq!(
        community_page(&engine, &community_request(1, None, false)),
        CommunityDancesDto::Unreachable
    );
    // The server failed a moment ago: it is left alone, unless the teacher asks again.
    engine
        .ports()
        .colleagues
        .set_health(ServerHealth::Unreachable);
    *engine.ports().colleagues.browse_error.lock().unwrap() = None;
    assert_eq!(
        community_page(&engine, &community_request(1, None, false)),
        CommunityDancesDto::Unreachable
    );
    assert_eq!(engine.ports().colleagues.browsed.lock().unwrap().len(), 1);
    assert!(matches!(
        community_page(&engine, &community_request(1, None, true)),
        CommunityDancesDto::Page { .. }
    ));
    for failure in [
        choreography::SharedAnalysesError::Invalid("not a page".into()),
        choreography::SharedAnalysesError::Refused("badRequest".into()),
    ] {
        *engine.ports().colleagues.browse_error.lock().unwrap() = Some(failure);
        assert_eq!(
            community_page(&engine, &community_request(1, None, true)),
            CommunityDancesDto::Unreachable
        );
    }
}

#[test]
fn refuses_a_community_page_that_makes_no_sense_without_asking_the_server() {
    let engine = engine_with_colleagues(true, vec![]);
    assert_eq!(
        code(engine.list_community_dances(&community_request(0, None, false))),
        ErrorCode::InvalidRequest
    );
    let long = "a".repeat(crate::ipc::MAX_SEARCH_CHARS + 1);
    assert_eq!(
        code(engine.list_community_dances(&community_request(1, Some(&long), false))),
        ErrorCode::InvalidRequest
    );
    assert!(engine.ports().colleagues.browsed.lock().unwrap().is_empty());
}

#[test]
fn prepares_a_community_dance_from_the_colleague_s_analysis_then_lists_it_as_yours() {
    let shared = colleague_s_analysis(10);
    let engine = engine_with_colleagues(true, vec![shared.clone()]);
    engine
        .ports()
        .colleagues
        .community
        .lock()
        .unwrap()
        .push(community_entry("abcdefghijk", "Fake dance", 1));
    let (_, _, _, entries) = dances_of(community_page(&engine, &community_request(1, None, false)));
    assert_eq!(entries[0].key, shared.key().to_string());
    assert!(!entries[0].in_library);

    let progress = RecordingSink::new();
    let prepared = engine
        .prepare(&request(&entries[0].video_url), &progress)
        .unwrap();
    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Colleagues);
    let phases = tags(&progress.events());
    assert!(
        phases.contains(&"lookingUpSharedAnalysis".to_owned()),
        "{phases:?}"
    );
    assert!(
        phases.contains(&"downloadingSharedAnalysis".to_owned()),
        "{phases:?}"
    );
    assert!(!phases.contains(&"extracting".to_owned()), "{phases:?}");

    let (_, _, _, entries) = dances_of(community_page(&engine, &community_request(1, None, false)));
    assert!(entries[0].in_library, "now in the teacher's own library");
    assert_eq!(library_entries(&engine).len(), 1);
}

#[test]
fn prepares_a_community_dance_already_yours_from_the_library() {
    let engine = engine_with_colleagues(true, vec![colleague_s_analysis(10)]);
    prepare(&engine).unwrap();
    engine.discard().unwrap();
    let looked_up = engine.ports().colleagues.looked_up.lock().unwrap().len();
    engine
        .ports()
        .colleagues
        .community
        .lock()
        .unwrap()
        .push(community_entry("abcdefghijk", "Fake dance", 1));
    let (_, _, _, entries) = dances_of(community_page(&engine, &community_request(1, None, false)));
    assert!(entries[0].in_library);
    let prepared = engine
        .prepare(&request(&entries[0].video_url), &RecordingSink::new())
        .unwrap();
    assert_eq!(prepared.analysis_origin, AnalysisOriginDto::Store);
    assert_eq!(
        engine.ports().colleagues.looked_up.lock().unwrap().len(),
        looked_up,
        "the teacher's own choices win: the server is not asked"
    );
}

fn community_thumbnail(
    engine: &Engine<FakePorts>,
    id: &str,
) -> Result<VideoThumbnailDto, IpcError> {
    engine.load_community_thumbnail(&LoadCommunityThumbnailRequest {
        video_source_id: id.into(),
    })
}

#[test]
fn loads_the_published_picture_of_a_community_dance_without_keeping_it() {
    let engine = engine();
    let source = VideoSourceId::parse("youtube:cK-nxKOJUY8").unwrap();
    engine
        .ports()
        .published
        .lock()
        .unwrap()
        .insert(source.clone(), thumbnail_of(320, 180));
    let loaded = community_thumbnail(&engine, "youtube:cK-nxKOJUY8").unwrap();
    assert!(
        loaded
            .data_url
            .as_deref()
            .is_some_and(|url| url.starts_with("data:image/jpeg;base64,")),
        "{loaded:?}"
    );
    assert_eq!(*engine.ports().published_asked.lock().unwrap(), [source]);
    assert!(
        engine.ports().thumbnails.lock().unwrap().is_empty(),
        "never kept in the store"
    );
    assert!(engine.ports().store.lock().unwrap().is_empty());
    assert!(engine.ports().cache.lock().unwrap().is_empty());
}

#[test]
fn answers_no_picture_when_the_site_has_none_or_cannot_be_reached() {
    let engine = engine();
    assert_eq!(
        community_thumbnail(&engine, "youtube:cK-nxKOJUY8")
            .unwrap()
            .data_url,
        None
    );
    for failure in [
        media::PublishedThumbnailError::Unreachable("offline".into()),
        media::PublishedThumbnailError::Invalid(choreography::VideoThumbnailError::NotJpeg),
    ] {
        *engine.ports().published_error.lock().unwrap() = Some(failure);
        assert_eq!(
            community_thumbnail(&engine, "youtube:cK-nxKOJUY8")
                .unwrap()
                .data_url,
            None
        );
    }
}

#[test]
fn refuses_a_community_picture_of_no_youtube_video_without_asking_the_site() {
    let engine = engine();
    for id in ["url:https://example.com/v.mp4", "C:/Windows", ""] {
        assert_eq!(
            code(community_thumbnail(&engine, id)),
            ErrorCode::InvalidRequest,
            "{id}"
        );
    }
    assert!(engine.ports().published_asked.lock().unwrap().is_empty());
}
