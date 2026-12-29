//! Desktop shell of Ballaconme.
//!
//! The Tauri app is the composition root: it wires the engine (the core crates and the
//! adapters) to the UI through the IPC contract of [`ipc`]. The UI plays the reference video
//! and draws the overlays; only poses, judgements and scores cross the boundary, never a
//! camera image.

pub mod commands;
pub mod engine;
pub mod ipc;
pub mod system;
#[cfg(test)]
mod test_support;
pub mod tools;
pub mod updates;

use std::sync::Arc;

use media::SystemMonotonicClock;
use tauri::{App, Manager, RunEvent, Wry};

use crate::commands::AppEngine;
use crate::engine::{Engine, EngineSettings};
use crate::system::{AppFolders, SystemPorts};
use crate::tools::ToolSearch;
use crate::updates::{AppUpdates, endpoint_from_environment, plugin_installer};

/// The folder of the app's resources where the installer puts the pose models.
pub const SHIPPED_MODELS_FOLDER: &str = "models";

/// Builds the engine in the app's folders and manages it, with the pose models the installer
/// ships in its resource folder. The partial downloads left behind by a run that did not end
/// cleanly are deleted first, and the playback cache is cleaned up. The analyses waiting to be
/// shared are offered to the colleagues' server in the background.
fn set_up(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let paths = app.path();
    let folders = AppFolders::new(&paths.app_cache_dir()?, &paths.app_local_data_dir()?);
    let mut ports = SystemPorts::new(&folders, ToolSearch::of_this_process());
    if let Ok(resources) = paths.resource_dir() {
        ports = ports.with_shipped_models(&resources.join(SHIPPED_MODELS_FOLDER));
    }
    if let Err(error) = ports.purge_videos() {
        // Not fatal: the cache is cleaned up again after each preparation, at exit and at the
        // next start.
        eprintln!("cannot clean the playback cache up: {error}");
    }
    let engine: AppEngine = Arc::new(Engine::new(
        ports,
        EngineSettings::new(media::confidence_threshold()),
        Arc::new(SystemMonotonicClock::new()),
    ));
    engine.send_sharing_queue();
    app.manage(engine);
    // The app's own updates (ADR 0031): the configured manifest, or a development build's.
    app.manage(AppUpdates::<Wry>::new(
        endpoint_from_environment(),
        plugin_installer(),
    ));
    Ok(())
}

/// Stops everything when the app exits: the preparation, the round and the camera, and cleans
/// the playback cache up, which keeps the videos its policy keeps.
fn shut_down(engine: &AppEngine) {
    engine.shut_down();
    if let Err(error) = engine.ports().purge_videos() {
        eprintln!("cannot clean the playback cache up: {error}");
    }
}

/// Opens the main window and serves the IPC commands until the window closes.
///
/// # Panics
///
/// Panics when the window cannot be created, for example when `WebView2` is missing.
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(set_up)
        .invoke_handler(tauri::generate_handler![
            commands::prepare_choreography,
            commands::reanalyse_choreography,
            commands::cancel_preparation,
            commands::select_reference_dancer,
            commands::select_reference_mirroring,
            commands::join_candidates,
            commands::separate_candidate,
            commands::discard_choreography,
            commands::list_choreographies,
            commands::load_video_thumbnail,
            commands::load_candidate_snapshot,
            commands::delete_choreography,
            commands::empty_playback_cache,
            commands::list_cameras,
            commands::start_round,
            commands::report_playback,
            commands::stop_round,
            commands::check_for_update,
            commands::install_update,
            commands::cancel_update,
            commands::get_colleagues_server,
            commands::connect_colleagues_server,
            commands::disconnect_colleagues_server,
            commands::set_analysis_sharing,
            commands::list_community_dances,
            commands::load_community_thumbnail,
        ])
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(engine) = app.try_state::<AppEngine>()
        {
            shut_down(&engine);
        }
    });
}

#[cfg(test)]
mod tests {
    use crate::ipc::COMMAND_NAMES;

    /// The commands registered in [`super::run`], read from this file's source.
    fn registered_commands() -> Vec<String> {
        let source = include_str!("lib.rs");
        let start = source.find("generate_handler![").unwrap() + "generate_handler![".len();
        let end = start + source[start..].find(']').unwrap();
        source[start..end]
            .split(',')
            .map(|name| name.trim().trim_start_matches("commands::").to_owned())
            .filter(|name| !name.is_empty())
            .collect()
    }

    #[test]
    fn registers_exactly_the_commands_of_the_contract() {
        assert_eq!(registered_commands(), COMMAND_NAMES);
    }

    #[test]
    fn grants_exactly_the_commands_of_the_contract_to_the_main_window() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(capability["windows"], serde_json::json!(["main"]));
        let granted: Vec<&str> = capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(serde_json::Value::as_str)
            .filter_map(|permission| permission.strip_prefix("allow-"))
            .collect();
        let expected: Vec<String> = COMMAND_NAMES
            .iter()
            .map(|name| name.replace('_', "-"))
            .collect();
        assert_eq!(granted, expected);
    }

    #[test]
    fn lets_the_window_only_switch_full_screen_close_itself_and_read_the_version() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        let window: Vec<&str> = capability["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(serde_json::Value::as_str)
            .filter(|permission| permission.starts_with("core:"))
            .collect();
        assert_eq!(
            window,
            [
                "core:window:allow-set-fullscreen",
                "core:window:allow-is-fullscreen",
                "core:window:allow-close",
                "core:app:allow-version",
            ]
        );
    }

    #[test]
    fn takes_the_app_version_from_the_workspace() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config.get("version"), None);
        assert_eq!(
            config["bundle"]["active"], false,
            "plain builds bundle nothing"
        );
    }

    #[test]
    fn bundles_a_per_user_installer_with_the_fetched_tools_and_models() {
        let bundle: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.bundle.conf.json")).unwrap();
        assert_eq!(bundle["mainBinaryName"], "Ballaconme");
        let bundle = &bundle["bundle"];
        assert_eq!(bundle["active"], true);
        assert_eq!(bundle["targets"], serde_json::json!(["nsis"]));
        assert_eq!(bundle["resources"], serde_json::json!({ "bundled/": "" }));
        let windows = &bundle["windows"];
        assert_eq!(windows["nsis"]["installMode"], "currentUser");
        assert_eq!(windows["bundleVCRuntime"], true);
        assert_eq!(windows["webviewInstallMode"]["type"], "embedBootstrapper");
        assert_eq!(
            bundle.get("createUpdaterArtifacts"),
            None,
            "updater artifacts only when the release workflow has the signing key"
        );
    }

    #[test]
    fn updates_only_from_installers_signed_by_the_projects_key_on_github_releases() {
        use base64::Engine as _;
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let updater = &config["plugins"]["updater"];
        assert_eq!(
            updater["endpoints"],
            serde_json::json!([
                "https://github.com/physio/ballaconme/releases/latest/download/latest.json"
            ])
        );
        assert_eq!(updater["requireSignedVersion"], true);
        assert_eq!(updater["windows"]["installMode"], "passive");
        let key = base64::engine::general_purpose::STANDARD
            .decode(updater["pubkey"].as_str().unwrap())
            .unwrap();
        let key = String::from_utf8(key).unwrap();
        assert!(
            key.starts_with("untrusted comment: minisign public key: 7842F8272D0E115A\n"),
            "the product owner's key (docs/releasing.md), never a test key: {key}"
        );
    }

    #[test]
    fn puts_the_shipped_models_where_the_bundle_installs_them() {
        // `bundled/` is installed into the resource folder as it is laid out.
        assert_eq!(super::SHIPPED_MODELS_FOLDER, "models");
        assert_eq!(crate::tools::SHIPPED_TOOLS_FOLDER, "tools");
    }

    #[test]
    fn starts_the_main_window_full_screen_with_a_window_size_to_fall_back_to() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = config["app"]["windows"].as_array().unwrap();
        assert_eq!(windows.len(), 1);
        let main = &windows[0];
        assert_eq!(main["label"], "main");
        assert_eq!(main["fullscreen"], true);
        assert_eq!(
            (main["width"].as_u64(), main["height"].as_u64()),
            (Some(1280), Some(720))
        );
        assert_eq!(main["center"], true);
    }
}
