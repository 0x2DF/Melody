//! IPC commands. Each one is a thin wrapper over the core, and must also be
//! listed in `build.rs` and the capability file.

use melody_core::library::Library;
use melody_core::model::{
    Album, AlbumQuery, Artist, FolderListing, PlayScope, PlayerState, QueueState, Repeat,
    ScanFolder, ScanReportEntry, SearchResults, SearchScope, Track, TrackPage, TrackQuery,
};
use melody_core::platform::Platform;
use melody_core::player::Player;
use melody_core::settings::Settings;
use melody_core::{AppError, Result};
use serde_json::{Map, Value};
use tauri::State;

/// Runs database and file work off the async runtime's threads.
async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|error| {
            tracing::error!(%error, "command failed");
            AppError::new("INTERNAL", "Something went wrong.")
        })?
}

async fn with_library<T: Send + 'static>(
    library: State<'_, Library>,
    job: impl FnOnce(&Library) -> Result<T> + Send + 'static,
) -> Result<T> {
    let library = library.inner().clone();
    blocking(move || job(&library)).await
}

#[tauri::command]
pub async fn settings_get(settings: State<'_, Settings>) -> Result<Map<String, Value>> {
    settings.get_all()
}

#[tauri::command]
pub async fn settings_set(
    settings: State<'_, Settings>,
    key: String,
    value: Value,
) -> Result<Map<String, Value>> {
    settings.set(&key, value)
}

#[tauri::command]
pub async fn settings_reset(settings: State<'_, Settings>) -> Result<Map<String, Value>> {
    settings.reset()
}

#[tauri::command]
pub async fn folders_list(library: State<'_, Library>) -> Result<Vec<ScanFolder>> {
    with_library(library, Library::folders).await
}

/// The folder is chosen in the system picker, so the UI never supplies a path.
/// `None` when the user cancels.
#[tauri::command]
pub async fn folders_add(
    platform: State<'_, Platform>,
    library: State<'_, Library>,
) -> Result<Option<ScanFolder>> {
    let Some(folder) = platform.folder_picker.pick_folder().await? else {
        return Ok(None);
    };
    with_library(library, move |library| {
        library.add_folder(&folder).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn folders_remove(library: State<'_, Library>, id: String) -> Result<()> {
    with_library(library, move |library| library.remove_folder(&id)).await
}

#[tauri::command]
pub async fn scan_start(library: State<'_, Library>) -> Result<()> {
    library.request_scan();
    Ok(())
}

#[tauri::command]
pub async fn scan_report(library: State<'_, Library>) -> Result<Vec<ScanReportEntry>> {
    with_library(library, Library::scan_report).await
}

#[tauri::command]
pub async fn library_tracks(library: State<'_, Library>, query: TrackQuery) -> Result<TrackPage> {
    with_library(library, move |library| library.tracks(&query)).await
}

#[tauri::command]
pub async fn library_albums(library: State<'_, Library>, query: AlbumQuery) -> Result<Vec<Album>> {
    with_library(library, move |library| library.albums(&query)).await
}

#[tauri::command]
pub async fn library_artists(library: State<'_, Library>) -> Result<Vec<Artist>> {
    with_library(library, Library::artists).await
}

#[tauri::command]
pub async fn library_folder(
    library: State<'_, Library>,
    folder_id: String,
    path: String,
) -> Result<FolderListing> {
    with_library(library, move |library| library.folder(&folder_id, &path)).await
}

#[tauri::command]
pub async fn track_get(library: State<'_, Library>, id: String) -> Result<Track> {
    with_library(library, move |library| library.track(&id)).await
}

#[tauri::command]
pub async fn search(
    library: State<'_, Library>,
    query: String,
    scopes: Vec<SearchScope>,
) -> Result<SearchResults> {
    with_library(library, move |library| library.search(&query, &scopes)).await
}

async fn with_player<T: Send + 'static>(
    player: State<'_, Player>,
    job: impl FnOnce(&Player) -> Result<T> + Send + 'static,
) -> Result<T> {
    let player = player.inner().clone();
    blocking(move || job(&player)).await
}

/// A command that cannot fail.
async fn control(
    player: State<'_, Player>,
    job: impl FnOnce(&Player) + Send + 'static,
) -> Result<()> {
    with_player(player, move |player| {
        job(player);
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn player_get(player: State<'_, Player>) -> Result<PlayerState> {
    with_player(player, |player| Ok(player.snapshot())).await
}

#[tauri::command]
pub async fn play(player: State<'_, Player>) -> Result<()> {
    control(player, Player::play).await
}

#[tauri::command]
pub async fn pause(player: State<'_, Player>) -> Result<()> {
    control(player, Player::pause).await
}

#[tauri::command]
pub async fn toggle(player: State<'_, Player>) -> Result<()> {
    control(player, Player::toggle).await
}

#[tauri::command]
pub async fn next(player: State<'_, Player>) -> Result<()> {
    control(player, Player::next).await
}

#[tauri::command]
pub async fn previous(player: State<'_, Player>) -> Result<()> {
    control(player, Player::previous).await
}

#[tauri::command]
pub async fn seek(player: State<'_, Player>, ms: u64) -> Result<()> {
    control(player, move |player| player.seek(ms)).await
}

#[tauri::command]
pub async fn set_volume(player: State<'_, Player>, volume: f32) -> Result<()> {
    control(player, move |player| player.set_volume(volume)).await
}

#[tauri::command]
pub async fn set_muted(player: State<'_, Player>, muted: bool) -> Result<()> {
    control(player, move |player| player.set_muted(muted)).await
}

#[tauri::command]
pub async fn set_repeat(player: State<'_, Player>, repeat: Repeat) -> Result<()> {
    control(player, move |player| player.set_repeat(repeat)).await
}

#[tauri::command]
pub async fn set_shuffle(player: State<'_, Player>, shuffle: bool) -> Result<()> {
    control(player, move |player| player.set_shuffle(shuffle)).await
}

#[tauri::command]
pub async fn queue_get(player: State<'_, Player>) -> Result<QueueState> {
    with_player(player, Player::queue_state).await
}

#[tauri::command]
pub async fn queue_play(
    player: State<'_, Player>,
    scope: PlayScope,
    start: Option<String>,
    shuffle: bool,
) -> Result<()> {
    with_player(player, move |player| {
        player.queue_play(&scope, start.as_deref(), shuffle)
    })
    .await
}

#[tauri::command]
pub async fn queue_add(player: State<'_, Player>, scope: PlayScope) -> Result<()> {
    with_player(player, move |player| player.queue_add(&scope)).await
}

#[tauri::command]
pub async fn queue_play_next(player: State<'_, Player>, scope: PlayScope) -> Result<()> {
    with_player(player, move |player| player.queue_play_next(&scope)).await
}

#[tauri::command]
pub async fn queue_play_entry(player: State<'_, Player>, entry_id: String) -> Result<()> {
    with_player(player, move |player| player.queue_play_entry(&entry_id)).await
}

#[tauri::command]
pub async fn queue_move(
    player: State<'_, Player>,
    entry_id: String,
    to_index: usize,
) -> Result<()> {
    with_player(player, move |player| player.queue_move(&entry_id, to_index)).await
}

#[tauri::command]
pub async fn queue_remove(player: State<'_, Player>, entry_id: String) -> Result<()> {
    with_player(player, move |player| player.queue_remove(&entry_id)).await
}

#[tauri::command]
pub async fn queue_clear(player: State<'_, Player>) -> Result<()> {
    control(player, Player::queue_clear).await
}
