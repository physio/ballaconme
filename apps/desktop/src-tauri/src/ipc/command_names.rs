// The names of the IPC commands the UI may invoke.
//
// This file is also included by `build.rs`, which generates an `allow-<name>` permission for
// each command. It must stay free of `use` items and of anything but this constant.

/// The names of the IPC commands, as the UI invokes them. See `docs/ipc.md`.
pub const COMMAND_NAMES: [&str; 26] = [
    "prepare_choreography",
    "reanalyse_choreography",
    "cancel_preparation",
    "select_reference_dancer",
    "select_reference_mirroring",
    "join_candidates",
    "separate_candidate",
    "discard_choreography",
    "list_choreographies",
    "load_video_thumbnail",
    "load_candidate_snapshot",
    "delete_choreography",
    "empty_playback_cache",
    "list_cameras",
    "start_round",
    "report_playback",
    "stop_round",
    "check_for_update",
    "install_update",
    "cancel_update",
    "get_colleagues_server",
    "connect_colleagues_server",
    "disconnect_colleagues_server",
    "set_analysis_sharing",
    "list_community_dances",
    "load_community_thumbnail",
];
