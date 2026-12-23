//! The IPC commands the UI invokes. See `docs/ipc.md` for the contract.
//!
//! The engine side is not wired yet (#51): every command rejects with `notImplemented`. The
//! signatures are the contract and must not change without updating `docs/ipc.md`, the
//! TypeScript types in `apps/desktop/src/ipc/contract.ts` and the fixtures.
//!
//! The long commands (`prepare_choreography`, `start_round`, `list_cameras`, `stop_round`) are
//! `async`, so that Tauri runs them off the main thread. The quick ones run on the main thread.
//! Separate invokes may be handled out of order, so the UI client sends playback reports one at
//! a time.

use tauri::ipc::Channel;

use crate::ipc::{
    CameraInfo, IpcError, PlaybackReport, PreparationProgress, PrepareChoreographyRequest,
    PreparedChoreography, RoundEventDto, RoundStarted, StartRoundRequest,
};

/// Downloads the reference video at the request's URL, obtains its choreography (from the
/// choreography store, or by extraction) and detects its dance segments. Progress goes to
/// `on_progress`. Any choreography prepared before is discarded first.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; with `notImplemented` until
/// the engine is wired (#51).
#[tauri::command]
pub async fn prepare_choreography(
    request: PrepareChoreographyRequest,
    on_progress: Channel<PreparationProgress>,
) -> Result<PreparedChoreography, IpcError> {
    let _ = (request, on_progress);
    Err(IpcError::not_implemented("prepare_choreography"))
}

/// Cancels the preparation in progress, if any. Its `prepare_choreography` rejects with
/// `cancelled`.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; with `notImplemented` until
/// the engine is wired (#51).
#[tauri::command]
pub fn cancel_preparation() -> Result<(), IpcError> {
    Err(IpcError::not_implemented("cancel_preparation"))
}

/// Forgets the prepared choreography and deletes the local copy of its reference video.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; with `notImplemented` until
/// the engine is wired (#51).
#[tauri::command]
pub fn discard_choreography() -> Result<(), IpcError> {
    Err(IpcError::not_implemented("discard_choreography"))
}

/// The cameras the players can be filmed with.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; with `notImplemented` until
/// the engine is wired (#51).
#[tauri::command]
pub async fn list_cameras() -> Result<Vec<CameraInfo>, IpcError> {
    Err(IpcError::not_implemented("list_cameras"))
}

/// Opens the camera, starts the live pose pipeline and the round of the prepared
/// choreography, which starts counting down. Round events go to `on_event`.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; with `notImplemented` until
/// the engine is wired (#51).
#[tauri::command]
pub async fn start_round(
    request: StartRoundRequest,
    on_event: Channel<RoundEventDto>,
) -> Result<RoundStarted, IpcError> {
    let _ = (request, on_event);
    Err(IpcError::not_implemented("start_round"))
}

/// Tells the engine what the `<video>` element just did. Ignored when no round is running.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; with `notImplemented` until
/// the engine is wired (#51).
#[tauri::command]
pub fn report_playback(report: PlaybackReport) -> Result<(), IpcError> {
    let _ = report;
    Err(IpcError::not_implemented("report_playback"))
}

/// Stops the round, if any: its channel receives `stopped`, and the camera is released.
///
/// # Errors
///
/// Rejects with the error codes listed for it in `docs/ipc.md`; with `notImplemented` until
/// the engine is wired (#51).
#[tauri::command]
pub async fn stop_round() -> Result<(), IpcError> {
    Err(IpcError::not_implemented("stop_round"))
}

#[cfg(test)]
mod tests {
    use tauri::async_runtime::block_on;

    use super::*;
    use crate::ipc::{ErrorCode, StartRoundRequest};

    fn assert_not_implemented<T: core::fmt::Debug>(result: Result<T, IpcError>, command: &str) {
        let error = result.unwrap_err();
        assert_eq!(error.code, ErrorCode::NotImplemented);
        assert!(error.message.contains(command), "{error}");
    }

    #[test]
    fn every_stub_rejects_as_not_implemented() {
        let request = PrepareChoreographyRequest {
            url: "https://youtu.be/abc".into(),
        };
        assert_not_implemented(
            block_on(prepare_choreography(request, Channel::new(|_| Ok(())))),
            "prepare_choreography",
        );
        assert_not_implemented(cancel_preparation(), "cancel_preparation");
        assert_not_implemented(discard_choreography(), "discard_choreography");
        assert_not_implemented(block_on(list_cameras()), "list_cameras");
        assert_not_implemented(
            block_on(start_round(
                StartRoundRequest::default(),
                Channel::new(|_| Ok(())),
            )),
            "start_round",
        );
        assert_not_implemented(
            report_playback(PlaybackReport::Playing { position_secs: 0.0 }),
            "report_playback",
        );
        assert_not_implemented(block_on(stop_round()), "stop_round");
    }
}
