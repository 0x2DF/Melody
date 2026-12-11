/// Listing the commands makes each one require an explicit capability grant.
const COMMANDS: &[&str] = &[
    "settings_get",
    "settings_set",
    "settings_reset",
    "folders_list",
    "folders_add",
    "folders_remove",
    "scan_start",
    "scan_report",
    "library_tracks",
    "library_albums",
    "library_artists",
    "library_folder",
    "track_get",
    "search",
    "player_get",
    "play",
    "pause",
    "toggle",
    "next",
    "previous",
    "seek",
    "set_volume",
    "set_muted",
    "set_repeat",
    "set_shuffle",
    "queue_get",
    "queue_play",
    "queue_add",
    "queue_play_next",
    "queue_play_entry",
    "queue_move",
    "queue_remove",
    "queue_clear",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to run the Tauri build script");
}
