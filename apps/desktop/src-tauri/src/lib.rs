//! Desktop shell of Ballaconme.
//!
//! The Tauri app is the composition root: it wires the engine (the core crates and the
//! adapters) to the UI through the IPC contract of [`ipc`]. The UI plays the reference video
//! and draws the overlays; only poses, judgements and scores cross the boundary, never a
//! camera image.

pub mod commands;
pub mod ipc;

/// Opens the main window and serves the IPC commands until the window closes.
///
/// # Panics
///
/// Panics when the window cannot be created, for example when `WebView2` is missing.
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::prepare_choreography,
            commands::cancel_preparation,
            commands::discard_choreography,
            commands::list_cameras,
            commands::start_round,
            commands::report_playback,
            commands::stop_round,
        ])
        .run(tauri::generate_context!())
        .expect("the app could not start");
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
}
