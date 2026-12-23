//! Generates the Tauri context and the permissions of the app's own commands.

// The command names are shared with the crate, so that every IPC command gets a permission.
include!("src/ipc/command_names.rs");

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&COMMAND_NAMES);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to generate the Tauri context");
}
