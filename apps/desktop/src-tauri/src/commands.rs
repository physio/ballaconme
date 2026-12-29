//! The IPC commands the UI invokes. See `docs/ipc.md` for the contract.
//!
//! Each command only hands its arguments to the [`Engine`](crate::engine::Engine), managed by
//! Tauri as [`AppEngine`]. The signatures, apart from the managed engine, are the contract and
//! must not change without updating `docs/ipc.md`, the TypeScript types in
//! `apps/desktop/src/ipc/contract.ts` and the fixtures.
//!
//! The commands that wait (`prepare_choreography`, `reanalyse_choreography`,
//! `select_reference_dancer`, `select_reference_mirroring`, `join_candidates`, `separate_candidate`, `discard_choreography`, `list_choreographies`,
//! `load_video_thumbnail`, `load_candidate_snapshot`, `delete_choreography`,
//! `empty_playback_cache`, `list_cameras`, `start_round`, `stop_round`,
//! `connect_colleagues_server`, `disconnect_colleagues_server`, `set_analysis_sharing`,
//! `list_community_dances`, `load_community_thumbnail`) are
//! `async` and run their work on Tauri's blocking thread pool, never on the main thread. The
//! quick ones (`cancel_preparation`, `report_playback`, `cancel_update`,
//! `get_colleagues_server`) run on the main thread. The app's own updates (`check_for_update`,
//! `install_update`, `cancel_update`) go to [`AppUpdates`] instead of the engine, and wait on the
//! network asynchronously. Separate invokes may be handled out of order, so the UI client sends playback
//! reports one at a time, and waits for a choice of the ready screen to be answered before
//! starting a round.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::{AppHandle, Runtime, State};

use crate::engine::Engine;
use crate::ipc::{
    CameraInfo, CandidateSnapshotDto, CandidatesChanged, ChoreographyLibraryDto,
    ColleaguesServerDto, CommunityDancesDto, ConnectColleaguesServerRequest,
    DeleteChoreographyRequest, IpcError, JoinCandidatesRequest, ListCommunityDancesRequest,
    LoadCandidateSnapshotRequest, LoadCommunityThumbnailRequest, LoadVideoThumbnailRequest,
    PlaybackCacheEmptied, PlaybackReport, PreparationProgress, PrepareChoreographyRequest,
    PreparedChoreography, ReanalyseChoreographyRequest, ReferenceDancerSelected,
    ReferenceMirroringSelected, RoundEventDto, RoundStarted, SelectReferenceDancerRequest,
    SelectReferenceMirroringRequest, SeparateCandidateRequest, SetAnalysisSharingRequest,
    StartRoundRequest, UpdateCheck, UpdateProgress, VideoThumbnailDto,
};
use crate::system::SystemPorts;
use crate::updates::AppUpdates;

/// The engine, as Tauri manages it.
pub type AppEngine = Arc<Engine<SystemPorts>>;

/// Runs `work` on the blocking thread pool and waits for it without blocking the caller's
/// thread.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, IpcError> + Send + 'static,
) -> Result<T, IpcError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| IpcError::internal(format!("the engine failed: {error}")))?
}

/// Downloads the reference video at the request's URL, obtains its choreography (from the
/// choreography store, or by extraction) and detects its dance segments. Progress goes to
/// `on_progress`. Any choreography prepared before is discarded first.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn prepare_choreography(
    request: PrepareChoreographyRequest,
    on_progress: Channel<PreparationProgress>,
    engine: State<'_, AppEngine>,
) -> Result<PreparedChoreography, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.prepare(&request, &on_progress)).await
}

/// Analyses the request's library entry again: downloads its video, extracts a fresh
/// choreography, carries the teacher's choices over to it and replaces the stored one. Progress
/// goes to `on_progress`. Any choreography prepared before is discarded first.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn reanalyse_choreography(
    request: ReanalyseChoreographyRequest,
    on_progress: Channel<PreparationProgress>,
    engine: State<'_, AppEngine>,
) -> Result<PreparedChoreography, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.reanalyse(&request, &on_progress)).await
}

/// Cancels the preparation in progress, if any. Its `prepare_choreography` or
/// `reanalyse_choreography` rejects with `cancelled`.
///
/// # Errors
///
/// Never fails.
#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands managed state over by value"
)]
pub fn cancel_preparation(engine: State<'_, AppEngine>) -> Result<(), IpcError> {
    engine.cancel_preparation();
    Ok(())
}

/// Chooses the request's candidate as the reference dancer of the prepared choreography,
/// remembers the choice in the choreography store, and detects the new dance segments.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn select_reference_dancer(
    request: SelectReferenceDancerRequest,
    engine: State<'_, AppEngine>,
) -> Result<ReferenceDancerSelected, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.select_reference_dancer(request)).await
}

/// Chooses how the players copy the reference dancer of the prepared choreography, and
/// remembers the choice in the choreography store.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn select_reference_mirroring(
    request: SelectReferenceMirroringRequest,
    engine: State<'_, AppEngine>,
) -> Result<ReferenceMirroringSelected, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.select_reference_mirroring(request)).await
}

/// Joins the request's candidates of the prepared choreography into one, the teacher telling
/// that they are one person, and remembers the join in the choreography store.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn join_candidates(
    request: JoinCandidatesRequest,
    engine: State<'_, AppEngine>,
) -> Result<CandidatesChanged, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.join_candidates(&request)).await
}

/// Separates the request's joined candidate of the prepared choreography again into its parts,
/// and remembers it in the choreography store.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn separate_candidate(
    request: SeparateCandidateRequest,
    engine: State<'_, AppEngine>,
) -> Result<CandidatesChanged, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.separate_candidate(&request)).await
}

/// Forgets the prepared choreography and deletes the local copy of its reference video.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn discard_choreography(engine: State<'_, AppEngine>) -> Result<(), IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.discard()).await
}

/// The choreography library: the choreographies in the choreography store, the most recently
/// extracted first.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn list_choreographies(
    engine: State<'_, AppEngine>,
) -> Result<ChoreographyLibraryDto, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || Ok(engine.list_choreographies())).await
}

/// The video thumbnail of an entry of the choreography library, as a data URL, or none.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn load_video_thumbnail(
    request: LoadVideoThumbnailRequest,
    engine: State<'_, AppEngine>,
) -> Result<VideoThumbnailDto, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.load_video_thumbnail(&request)).await
}

/// The candidate snapshot of a candidate of the prepared choreography, as a data URL, or none.
/// It is cut from the prepared video for this answer and not kept.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn load_candidate_snapshot(
    request: LoadCandidateSnapshotRequest,
    engine: State<'_, AppEngine>,
) -> Result<CandidateSnapshotDto, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.load_candidate_snapshot(&request)).await
}

/// Deletes an entry of the choreography library.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn delete_choreography(
    request: DeleteChoreographyRequest,
    engine: State<'_, AppEngine>,
) -> Result<(), IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.delete_choreography(&request)).await
}

/// Empties the playback cache: every downloaded video is deleted, the choreography library is
/// kept. Answers the space freed.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn empty_playback_cache(
    engine: State<'_, AppEngine>,
) -> Result<PlaybackCacheEmptied, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.empty_playback_cache()).await
}

/// The cameras the players can be filmed with.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn list_cameras(engine: State<'_, AppEngine>) -> Result<Vec<CameraInfo>, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.list_cameras()).await
}

/// Opens the camera, starts the live pose pipeline and the round of the prepared
/// choreography, which starts counting down. Round events go to `on_event`.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn start_round(
    request: StartRoundRequest,
    on_event: Channel<RoundEventDto>,
    engine: State<'_, AppEngine>,
) -> Result<RoundStarted, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.start_round(&request, Arc::new(on_event))).await
}

/// Tells the engine what the `<video>` element just did. Ignored when no round is running.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands managed state over by value"
)]
pub fn report_playback(
    report: PlaybackReport,
    engine: State<'_, AppEngine>,
) -> Result<(), IpcError> {
    engine.report_playback(report)
}

/// Stops the round, if any: its channel receives `stopped`, and the camera is released before
/// this resolves.
///
/// # Errors
///
/// Never fails.
#[tauri::command]
pub async fn stop_round(engine: State<'_, AppEngine>) -> Result<(), IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || {
        engine.stop_round();
        Ok(())
    })
    .await
}

/// Asks the update manifest on GitHub Releases whether a newer version of the app is published
/// (ADR 0031). Sends nothing about the players or the use of the game.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn check_for_update<R: Runtime>(
    app: AppHandle<R>,
    updates: State<'_, AppUpdates<R>>,
) -> Result<UpdateCheck, IpcError> {
    updates.check(&app).await
}

/// Downloads the update the last `check_for_update` found, telling `on_progress`, verifies its
/// signature and runs its installer: the app closes and starts again in the new version. The UI
/// calls it only from the home screen, never during a preparation or a round.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; the installed version stays.
#[tauri::command]
pub async fn install_update<R: Runtime>(
    on_progress: Channel<UpdateProgress>,
    app: AppHandle<R>,
    updates: State<'_, AppUpdates<R>>,
) -> Result<(), IpcError> {
    updates.install(&app, &on_progress).await
}

/// Stops the download of the update, if any: its `install_update` rejects with `cancelled`.
///
/// # Errors
///
/// Never fails.
#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands managed state over by value"
)]
pub fn cancel_update<R: Runtime>(
    _app: AppHandle<R>,
    updates: State<'_, AppUpdates<R>>,
) -> Result<(), IpcError> {
    updates.cancel();
    Ok(())
}

/// The colleagues' server of this computer (ADR 0033), as the game menu's dialog shows it:
/// its host, the label of its access key, the sharing switch and how it fared lately. Never the
/// access key.
///
/// # Errors
///
/// Never fails.
#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands managed state over by value"
)]
pub fn get_colleagues_server(
    engine: State<'_, AppEngine>,
) -> Result<ColleaguesServerDto, IpcError> {
    Ok(engine.colleagues_server())
}

/// Connects to the colleagues' server of the invitation the teacher pasted, checking with the
/// server that it knows the access key, and keeps it.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn connect_colleagues_server(
    request: ConnectColleaguesServerRequest,
    engine: State<'_, AppEngine>,
) -> Result<ColleaguesServerDto, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.connect_colleagues_server(&request)).await
}

/// Forgets the colleagues' server, its access key and the analyses waiting to be shared.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn disconnect_colleagues_server(engine: State<'_, AppEngine>) -> Result<(), IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.disconnect_colleagues_server()).await
}

/// Turns analysis sharing on or off: whether the analyses extracted on this computer are offered
/// to the colleagues' server.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn set_analysis_sharing(
    request: SetAnalysisSharingRequest,
    engine: State<'_, AppEngine>,
) -> Result<ColleaguesServerDto, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.set_analysis_sharing(request)).await
}

/// One page of the community library (ADR 0033): the dances colleagues already studied, those
/// already in this computer's library marked, or why there is none (no server, unreachable,
/// the key refused). Never who shared a dance.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn list_community_dances(
    request: ListCommunityDancesRequest,
    engine: State<'_, AppEngine>,
) -> Result<CommunityDancesDto, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.list_community_dances(&request)).await
}

/// The picture youtube.com published for a dance of the community library, fetched into memory
/// and answered as a data URL, never written to disk; or none.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`.
#[tauri::command]
pub async fn load_community_thumbnail(
    request: LoadCommunityThumbnailRequest,
    engine: State<'_, AppEngine>,
) -> Result<VideoThumbnailDto, IpcError> {
    let engine = Arc::clone(&engine);
    blocking(move || engine.load_community_thumbnail(&request)).await
}

#[cfg(test)]
mod tests {
    use body::Confidence;
    use media::SystemMonotonicClock;
    use serde_json::{Value, json};
    use tauri::test::{
        INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
    };
    use tauri::webview::InvokeRequest;
    use tauri::{WebviewWindow, WebviewWindowBuilder};

    use super::*;
    use crate::engine::EngineSettings;
    use crate::system::AppFolders;
    use crate::test_support::TempFolder;
    use crate::tools::{ToolEnvironment, ToolSearch};

    /// A mock app serving the commands with an engine whose files live in `root`, and its
    /// window.
    fn app(root: &TempFolder) -> (tauri::App<MockRuntime>, WebviewWindow<MockRuntime>) {
        app_with(root, |ports| ports)
    }

    /// As [`app`], with the ports changed by `change`.
    fn app_with(
        root: &TempFolder,
        change: impl FnOnce(SystemPorts) -> SystemPorts,
    ) -> (tauri::App<MockRuntime>, WebviewWindow<MockRuntime>) {
        let folders = AppFolders::new(root.path(), root.path());
        let ports = change(SystemPorts::new(
            &folders,
            ToolSearch::new(ToolEnvironment::default()),
        ));
        let engine: AppEngine = Arc::new(Engine::new(
            ports,
            EngineSettings::new(Confidence::new(0.3).unwrap()),
            Arc::new(SystemMonotonicClock::new()),
        ));
        let app = mock_builder()
            .manage(engine)
            .invoke_handler(tauri::generate_handler![
                prepare_choreography,
                reanalyse_choreography,
                cancel_preparation,
                select_reference_dancer,
                select_reference_mirroring,
                discard_choreography,
                list_choreographies,
                load_video_thumbnail,
                load_candidate_snapshot,
                delete_choreography,
                empty_playback_cache,
                list_cameras,
                start_round,
                report_playback,
                stop_round,
                get_colleagues_server,
                connect_colleagues_server,
                disconnect_colleagues_server,
                set_analysis_sharing,
                list_community_dances,
                load_community_thumbnail,
            ])
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .build()
            .unwrap();
        (app, window)
    }

    /// Invokes `command` with `body` through IPC, as the UI does.
    fn invoke(
        window: &WebviewWindow<MockRuntime>,
        command: &str,
        body: Value,
    ) -> Result<Value, Value> {
        get_ipc_response(
            window,
            InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: "http://tauri.localhost".parse().unwrap(),
                body: body.into(),
                headers: tauri::http::HeaderMap::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|response| response.deserialize::<Value>().unwrap())
    }

    #[test]
    fn answers_the_commands_without_a_preparation_or_a_round() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        assert_eq!(
            invoke(&window, "cancel_preparation", json!({})),
            Ok(Value::Null)
        );
        assert_eq!(
            invoke(&window, "discard_choreography", json!({})),
            Ok(Value::Null)
        );
        assert_eq!(invoke(&window, "stop_round", json!({})), Ok(Value::Null));
        let report = json!({ "report": { "type": "playing", "positionSecs": 1.5 } });
        assert_eq!(invoke(&window, "report_playback", report), Ok(Value::Null));
    }

    #[test]
    fn lists_an_empty_library_and_deletes_an_entry_that_is_not_there() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        assert_eq!(
            invoke(&window, "list_choreographies", json!({})),
            Ok(json!({ "entries": [], "storeProblems": [], "playbackCacheBytes": 0 }))
        );
        let body = json!({ "request": { "videoSourceId": "youtube:abcdefghijk" } });
        assert_eq!(
            invoke(&window, "delete_choreography", body),
            Ok(Value::Null)
        );
    }

    #[test]
    fn answers_no_thumbnail_for_an_entry_that_is_not_there() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body = json!({ "request": { "videoSourceId": "youtube:abcdefghijk" } });
        assert_eq!(
            invoke(&window, "load_video_thumbnail", body),
            Ok(json!({ "dataUrl": null }))
        );
        let bad = json!({ "request": { "videoSourceId": "C:/Windows" } });
        let error = invoke(&window, "load_video_thumbnail", bad).unwrap_err();
        assert_eq!(error["code"], "invalidRequest");
    }

    #[test]
    fn answers_no_snapshot_while_no_video_is_prepared() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body = json!({ "request": { "videoSourceId": "youtube:abcdefghijk", "trackId": 1 } });
        assert_eq!(
            invoke(&window, "load_candidate_snapshot", body),
            Ok(json!({ "dataUrl": null, "highlight": null }))
        );
        let bad = json!({ "request": { "videoSourceId": "C:/Windows", "trackId": 1 } });
        let error = invoke(&window, "load_candidate_snapshot", bad).unwrap_err();
        assert_eq!(error["code"], "invalidRequest");
    }

    #[test]
    fn refuses_to_delete_an_entry_that_is_no_video_source_id() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body = json!({ "request": { "videoSourceId": "C:/Windows" } });
        let error = invoke(&window, "delete_choreography", body).unwrap_err();
        assert_eq!(error["code"], "invalidRequest");
    }

    #[test]
    fn rejects_a_playback_report_with_a_negative_position() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let report = json!({ "report": { "type": "seeked", "positionSecs": -2 } });
        let error = invoke(&window, "report_playback", report).unwrap_err();
        assert_eq!(error["code"], "invalidRequest");
    }

    #[test]
    fn rejects_malformed_arguments() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let report = json!({ "report": { "type": "rewound", "positionSecs": 1 } });
        assert!(invoke(&window, "report_playback", report).is_err());
    }

    #[test]
    fn refuses_a_round_without_a_prepared_choreography() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body = json!({ "request": {}, "onEvent": "__CHANNEL__:7" });
        let error = invoke(&window, "start_round", body).unwrap_err();
        assert_eq!(error["code"], "noChoreography");
    }

    #[test]
    fn refuses_to_select_a_reference_dancer_without_a_prepared_choreography() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body = json!({ "request": { "trackId": 2 } });
        let error = invoke(&window, "select_reference_dancer", body).unwrap_err();
        assert_eq!(error["code"], "noChoreography");
    }

    #[test]
    fn refuses_to_select_a_reference_mirroring_without_a_prepared_choreography() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body = json!({ "request": { "mirroring": "asIs" } });
        let error = invoke(&window, "select_reference_mirroring", body).unwrap_err();
        assert_eq!(error["code"], "noChoreography");
        let unknown = json!({ "request": { "mirroring": "sideways" } });
        assert!(invoke(&window, "select_reference_mirroring", unknown).is_err());
    }

    #[test]
    fn rejects_an_invalid_video_url_before_downloading() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body =
            json!({ "request": { "url": "file:///C:/video.mp4" }, "onProgress": "__CHANNEL__:8" });
        let error = invoke(&window, "prepare_choreography", body).unwrap_err();
        assert_eq!(error["code"], "invalidUrl");
    }

    #[test]
    fn answers_no_colleagues_server_at_first() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        assert_eq!(
            invoke(&window, "get_colleagues_server", json!({})),
            Ok(json!({ "type": "notConnected" }))
        );
        assert_eq!(
            invoke(&window, "disconnect_colleagues_server", json!({})),
            Ok(Value::Null)
        );
    }

    #[test]
    fn refuses_a_pasted_text_that_is_no_invitation_without_the_network() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        for invitation in [
            "",
            "https://youtu.be/abcdefghijk",
            "http://example.org/#BCM0",
        ] {
            let body = json!({ "request": { "invitation": invitation } });
            let error = invoke(&window, "connect_colleagues_server", body).unwrap_err();
            assert_eq!(error["code"], "invalidInvitation", "{invitation}");
        }
        assert!(
            invoke(
                &window,
                "connect_colleagues_server",
                json!({ "request": {} })
            )
            .is_err()
        );
    }

    #[test]
    fn refuses_the_sharing_switch_without_a_colleagues_server() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let body = json!({ "request": { "sharing": false } });
        let error = invoke(&window, "set_analysis_sharing", body).unwrap_err();
        assert_eq!(error["code"], "invalidRequest");
        let wrong = json!({ "request": { "sharing": "no" } });
        assert!(invoke(&window, "set_analysis_sharing", wrong).is_err());
    }

    #[test]
    fn lists_no_community_library_without_a_colleagues_server() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        assert_eq!(
            invoke(&window, "list_community_dances", json!({ "request": {} })),
            Ok(json!({ "type": "notConnected" }))
        );
        let searched = json!({ "request": { "page": 2, "search": "kids", "retry": true } });
        assert_eq!(
            invoke(&window, "list_community_dances", searched),
            Ok(json!({ "type": "notConnected" }))
        );
    }

    #[test]
    fn refuses_a_community_page_that_makes_no_sense() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        let zero = json!({ "request": { "page": 0 } });
        let error = invoke(&window, "list_community_dances", zero).unwrap_err();
        assert_eq!(error["code"], "invalidRequest");
        let unknown = json!({ "request": { "perPage": 48 } });
        assert!(invoke(&window, "list_community_dances", unknown).is_err());
    }

    #[test]
    fn refuses_a_community_thumbnail_of_no_youtube_video_without_the_network() {
        let root = TempFolder::new();
        let (_app, window) = app(&root);
        for id in ["url:https://example.com/v.mp4", "C:/Windows", "youtube:x"] {
            let body = json!({ "request": { "videoSourceId": id } });
            let error = invoke(&window, "load_community_thumbnail", body).unwrap_err();
            assert_eq!(error["code"], "invalidRequest", "{id}");
        }
        assert!(
            invoke(
                &window,
                "load_community_thumbnail",
                json!({ "request": {} })
            )
            .is_err()
        );
        assert!(
            root.files().is_empty(),
            "nothing is written: {:?}",
            root.files()
        );
    }

    #[test]
    fn loads_a_published_picture_into_memory_and_writes_nothing() {
        use crate::test_support::{Route, TestServer};
        let jpeg = {
            let mut bytes = vec![
                0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x00, 0xB4, 0x01, 0x40,
            ];
            bytes.extend([0x03, 0x01, 0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01]);
            bytes.extend([0xFF, 0xDA, 0x00, 0x02, 0x00, 0xFF, 0xD9]);
            bytes
        };
        let server = TestServer::start(vec![Route {
            path: "/vi/cK-nxKOJUY8/mqdefault.jpg".into(),
            status: 200,
            body: jpeg,
        }]);
        let root = TempFolder::new();
        let base = server.url("/vi");
        let (_app, window) = app_with(&root, |ports| ports.with_published_thumbnails(&base));
        let before = root.files();
        let body = json!({ "request": { "videoSourceId": "youtube:cK-nxKOJUY8" } });
        let loaded = invoke(&window, "load_community_thumbnail", body).unwrap();
        assert!(
            loaded["dataUrl"]
                .as_str()
                .is_some_and(|url| url.starts_with("data:image/jpeg;base64,")),
            "{loaded}"
        );
        assert_eq!(root.files(), before, "the picture is never written to disk");
        let missing = json!({ "request": { "videoSourceId": "youtube:aEOgKkd-4mM" } });
        assert_eq!(
            invoke(&window, "load_community_thumbnail", missing),
            Ok(json!({ "dataUrl": null }))
        );
        assert_eq!(root.files(), before);
    }

    #[test]
    fn runs_blocking_work_and_returns_its_result() {
        use tauri::async_runtime::block_on;
        assert_eq!(block_on(blocking(|| Ok(7))), Ok(7));
        let error = block_on(blocking(|| Err::<(), _>(IpcError::busy()))).unwrap_err();
        assert_eq!(error, IpcError::busy());
    }

    #[test]
    fn reports_blocking_work_that_panicked_as_internal() {
        let result = tauri::async_runtime::block_on(blocking(|| -> Result<(), IpcError> {
            panic!("a bug")
        }));
        assert_eq!(result.unwrap_err().code, crate::ipc::ErrorCode::Internal);
    }
}
