//! IPC commands. Each one is a thin wrapper over the core, and must also be
//! listed in `build.rs` and the capability file.

use melody_core::library::Library;
use melody_core::model::{
    Album, AlbumQuery, Artist, FolderListing, ScanFolder, ScanReportEntry, SearchResults,
    SearchScope, Track, TrackPage, TrackQuery,
};
use melody_core::platform::Platform;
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
