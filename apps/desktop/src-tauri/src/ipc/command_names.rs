// The names of the IPC commands the UI may invoke.
//
// This file is also included by `build.rs`, which generates an `allow-<name>` permission for
// each command. It must stay free of `use` items and of anything but this constant.

/// The names of the IPC commands, as the UI invokes them. See `docs/ipc.md`.
pub const COMMAND_NAMES: [&str; 11] = [
    "prepare_choreography",
    "cancel_preparation",
    "select_reference_dancer",
    "select_reference_mirroring",
    "discard_choreography",
    "list_choreographies",
    "delete_choreography",
    "list_cameras",
    "start_round",
    "report_playback",
    "stop_round",
];
