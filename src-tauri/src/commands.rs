//! IPC commands. Each one is a thin wrapper over the core, and must also be
//! listed in `build.rs` and the capability file.

use std::sync::Arc;

use melody_core::accounts::{Accounts, MAX_AVATAR_FILE};
use melody_core::cache::{self, Cache};
use melody_core::discoveries::{self, Discoveries};
use melody_core::library::Library;
use melody_core::lyrics::LyricsReader;
use melody_core::model::{
    Album, AlbumQuery, Artist, AuthState, CacheRef, CacheStatus, DataLocation, Discovery,
    DiscoveryChange, DiscoveryImport, DiscoveryPage, DiscoveryVideo, ExploreTracks, Feature,
    FolderListing, Lyrics, ManifestSummary, NewSource, PlayScope, PlayerState, Playlist,
    PlaylistDetail, PlaylistExport, PlaylistFormat, PlaylistImport, PlaylistMatches, QueueState,
    Repeat, ScanFolder, ScanReportEntry, SearchResults, SearchScope, SignUpOutcome, Source,
    SourceChange, Track, TrackPage, TrackQuery,
};
use melody_core::platform::{FileFilter, Platform};
use melody_core::player::Player;
use melody_core::playlists::Playlists;
use melody_core::settings::Settings;
use melody_core::sources::{ManifestGenerator, ManifestRequest, Sources};
use melody_core::{AppError, Result};
use serde_json::{Map, Value};
use tauri::ipc::Response;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::spectrogram::Analyses;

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
    cache: State<'_, Cache>,
    key: String,
    value: Value,
) -> Result<Map<String, Value>> {
    // A folder is chosen in the system picker (`cache_set_location`), never
    // named by the UI.
    if key == cache::LOCATION {
        return Err(AppError::new(
            "SETTING_INVALID",
            "Choose that folder in the picker.",
        ));
    }
    let values = settings.set(&key, value)?;
    if key.starts_with("cache.") {
        with_cache(cache, Cache::apply_settings).await?;
    }
    Ok(values)
}

#[tauri::command]
pub async fn settings_reset(
    settings: State<'_, Settings>,
    cache: State<'_, Cache>,
) -> Result<Map<String, Value>> {
    let values = settings.reset()?;
    with_cache(cache, Cache::apply_settings).await?;
    Ok(values)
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
pub async fn library_recent_albums(library: State<'_, Library>) -> Result<Vec<Album>> {
    with_library(library, Library::recent_albums).await
}

#[tauri::command]
pub async fn history_recent(player: State<'_, Player>) -> Result<Vec<Track>> {
    with_player(player, Player::recently_played).await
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

/// Shows the file that holds a track. The UI names the track, never a path.
#[tauri::command]
pub async fn track_reveal(
    platform: State<'_, Platform>,
    player: State<'_, Player>,
    id: String,
) -> Result<()> {
    let (files, player) = (platform.file_manager.clone(), player.inner().clone());
    blocking(move || files.reveal(&player.track_file(&id)?)).await
}

/// The spectrogram of a track's file, as bytes (see [`Analyses`]).
#[tauri::command]
pub async fn spectrogram_get(
    analyses: State<'_, Arc<Analyses>>,
    player: State<'_, Player>,
    id: String,
    request: u32,
) -> Result<Response> {
    let (analyses, player) = (analyses.inner().clone(), player.inner().clone());
    let cancel = analyses.begin(request);
    blocking(move || analyses.run(&player, &id, &cancel))
        .await
        .map(Response::new)
}

#[tauri::command]
pub async fn spectrogram_cancel(analyses: State<'_, Arc<Analyses>>, request: u32) -> Result<()> {
    analyses.cancel(request);
    Ok(())
}

#[tauri::command]
pub async fn search(
    library: State<'_, Library>,
    sources: State<'_, Sources>,
    query: String,
    scopes: Vec<SearchScope>,
) -> Result<SearchResults> {
    let (library, sources) = (library.inner().clone(), sources.inner().clone());
    let asked = sources.clone();
    let words = query.clone();
    let results = blocking(move || {
        let mut results = library.search(&words, &scopes)?;
        if !words.trim().is_empty() {
            results.remote = asked.remote_sources(&scopes)?;
        }
        Ok(results)
    })
    .await?;
    // Their answers follow as `search:remote_results`.
    if !results.remote.is_empty() {
        let targets = results.remote.clone();
        tauri::async_runtime::spawn(async move { sources.search_remote(&query, targets).await });
    }
    Ok(results)
}

async fn with_sources<T: Send + 'static>(
    sources: State<'_, Sources>,
    job: impl FnOnce(&Sources) -> Result<T> + Send + 'static,
) -> Result<T> {
    let sources = sources.inner().clone();
    blocking(move || job(&sources)).await
}

#[tauri::command]
pub async fn presets_list(sources: State<'_, Sources>) -> Result<Vec<Source>> {
    with_sources(sources, Sources::presets).await
}

#[tauri::command]
pub async fn preset_toggle(sources: State<'_, Sources>, id: String, enabled: bool) -> Result<()> {
    with_sources(sources, move |sources| {
        sources.set_preset_enabled(&id, enabled)
    })
    .await
}

#[tauri::command]
pub async fn explore_new(
    sources: State<'_, Sources>,
    source_id: Option<String>,
) -> Result<Vec<Track>> {
    with_sources(sources, move |sources| {
        sources.new_tracks(source_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn explore_popular(
    sources: State<'_, Sources>,
    source_id: String,
) -> Result<ExploreTracks> {
    sources.popular(&source_id).await
}

#[tauri::command]
pub async fn explore_genres(
    sources: State<'_, Sources>,
    source_id: Option<String>,
) -> Result<Vec<String>> {
    with_sources(sources, move |sources| sources.genres(source_id.as_deref())).await
}

#[tauri::command]
pub async fn explore_genre(
    sources: State<'_, Sources>,
    genre: String,
    source_id: Option<String>,
) -> Result<ExploreTracks> {
    sources.genre(&genre, source_id.as_deref()).await
}

#[tauri::command]
pub async fn sources_recent_albums(sources: State<'_, Sources>) -> Result<Vec<Album>> {
    with_sources(sources, Sources::recent_albums).await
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

#[tauri::command]
pub async fn queue_save_as_playlist(
    player: State<'_, Player>,
    playlists: State<'_, Playlists>,
    name: String,
) -> Result<Playlist> {
    let (player, playlists) = (player.inner().clone(), playlists.inner().clone());
    blocking(move || playlists.create_from_queue(&player, &name)).await
}

async fn with_playlists<T: Send + 'static>(
    playlists: State<'_, Playlists>,
    job: impl FnOnce(&Playlists) -> Result<T> + Send + 'static,
) -> Result<T> {
    let playlists = playlists.inner().clone();
    blocking(move || job(&playlists)).await
}

#[tauri::command]
pub async fn playlists_list(playlists: State<'_, Playlists>) -> Result<Vec<Playlist>> {
    with_playlists(playlists, Playlists::list).await
}

#[tauri::command]
pub async fn playlist_get(playlists: State<'_, Playlists>, id: String) -> Result<PlaylistDetail> {
    with_playlists(playlists, move |playlists| playlists.get(&id)).await
}

#[tauri::command]
pub async fn playlist_create(
    playlists: State<'_, Playlists>,
    name: String,
    description: Option<String>,
) -> Result<Playlist> {
    with_playlists(playlists, move |playlists| {
        playlists.create(&name, description.as_deref())
    })
    .await
}

/// An empty description removes it.
#[tauri::command]
pub async fn playlist_update(
    playlists: State<'_, Playlists>,
    id: String,
    name: Option<String>,
    description: Option<String>,
) -> Result<Playlist> {
    with_playlists(playlists, move |playlists| {
        playlists.update(&id, name.as_deref(), description.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn playlist_delete(playlists: State<'_, Playlists>, id: String) -> Result<()> {
    with_playlists(playlists, move |playlists| playlists.delete(&id)).await
}

/// Returns how many tracks were added.
#[tauri::command]
pub async fn playlist_add(
    playlists: State<'_, Playlists>,
    id: String,
    scope: PlayScope,
    skip_held: bool,
) -> Result<u32> {
    with_playlists(playlists, move |playlists| {
        playlists.add(&id, &scope, skip_held)
    })
    .await
}

#[tauri::command]
pub async fn playlist_matches(
    playlists: State<'_, Playlists>,
    scope: PlayScope,
) -> Result<PlaylistMatches> {
    with_playlists(playlists, move |playlists| playlists.matches(&scope)).await
}

#[tauri::command]
pub async fn playlist_remove(
    playlists: State<'_, Playlists>,
    id: String,
    entry_ids: Vec<String>,
) -> Result<()> {
    with_playlists(playlists, move |playlists| {
        playlists.remove(&id, &entry_ids)
    })
    .await
}

#[tauri::command]
pub async fn playlist_move(
    playlists: State<'_, Playlists>,
    id: String,
    entry_id: String,
    to_index: usize,
) -> Result<()> {
    with_playlists(playlists, move |playlists| {
        playlists.move_entry(&id, &entry_id, to_index)
    })
    .await
}

/// The place to save is chosen in the system dialog, so the UI never supplies
/// a path. `None` when the user cancels.
#[tauri::command]
pub async fn playlist_export(
    platform: State<'_, Platform>,
    playlists: State<'_, Playlists>,
    id: String,
    format: PlaylistFormat,
) -> Result<Option<PlaylistExport>> {
    let exported =
        with_playlists(playlists, move |playlists| playlists.export(&id, format)).await?;
    let filter = match format {
        PlaylistFormat::M3u8 => FileFilter {
            label: "M3U8 playlist",
            extensions: &["m3u8"],
        },
        PlaylistFormat::Json => FileFilter {
            label: "Melody playlist",
            extensions: &["json"],
        },
    };
    let Some(name) = platform
        .file_dialogs
        .save_file(&exported.file_name, filter, exported.bytes)
        .await?
    else {
        return Ok(None);
    };
    Ok(Some(PlaylistExport {
        name,
        saved: exported.saved,
        skipped: exported.skipped,
    }))
}

/// A playlist file is far smaller than this.
const MAX_PLAYLIST_FILE: u64 = 10 * 1024 * 1024;

/// The file is chosen in the system dialog. `None` when the user cancels.
#[tauri::command]
pub async fn playlist_import(
    platform: State<'_, Platform>,
    playlists: State<'_, Playlists>,
) -> Result<Option<PlaylistImport>> {
    let filter = FileFilter {
        label: "Playlist",
        extensions: &["m3u8", "m3u", "json"],
    };
    let Some(file) = platform
        .file_dialogs
        .open_file(filter, MAX_PLAYLIST_FILE)
        .await?
    else {
        return Ok(None);
    };
    with_playlists(playlists, move |playlists| playlists.import(file))
        .await
        .map(Some)
}

/// Returns whether the track is a favorite now.
#[tauri::command]
pub async fn favorite_toggle(playlists: State<'_, Playlists>, track_id: String) -> Result<bool> {
    with_playlists(playlists, move |playlists| {
        playlists.favorite_toggle(&track_id)
    })
    .await
}

#[tauri::command]
pub async fn lyrics_get(lyrics: State<'_, LyricsReader>, track_id: String) -> Result<Lyrics> {
    let lyrics = lyrics.inner().clone();
    blocking(move || lyrics.get(&track_id)).await
}

#[tauri::command]
pub async fn auth_state(accounts: State<'_, Accounts>) -> Result<AuthState> {
    accounts.state()
}

/// A password passes straight to the core and is not kept.
#[tauri::command]
pub async fn auth_sign_up(
    accounts: State<'_, Accounts>,
    email: String,
    password: String,
) -> Result<SignUpOutcome> {
    accounts.sign_up(&email, &password).await
}

#[tauri::command]
pub async fn auth_sign_in_password(
    accounts: State<'_, Accounts>,
    email: String,
    password: String,
) -> Result<()> {
    accounts.sign_in_password(&email, &password).await
}

#[tauri::command]
pub async fn auth_sign_in_magic_link(accounts: State<'_, Accounts>, email: String) -> Result<()> {
    accounts.send_magic_link(&email).await
}

/// Opens the browser; the sign-in finishes through a `melody://` link.
#[tauri::command]
pub async fn auth_sign_in_google(app: AppHandle, accounts: State<'_, Accounts>) -> Result<()> {
    open_in_browser(&app, accounts.google_url().await?)
}

fn open_in_browser(app: &AppHandle, url: String) -> Result<()> {
    app.opener().open_url(url, None::<&str>).map_err(|error| {
        tracing::error!(%error, "could not open the browser");
        AppError::new("BROWSER_FAILED", "The browser could not be opened.")
    })
}

#[tauri::command]
pub async fn auth_sign_out(accounts: State<'_, Accounts>) -> Result<()> {
    accounts.sign_out().await
}

#[tauri::command]
pub async fn account_update(accounts: State<'_, Accounts>, display_name: String) -> Result<()> {
    accounts.set_display_name(&display_name).await
}

/// The picture is chosen in the system dialog, so the UI never supplies a path.
#[tauri::command]
pub async fn account_set_avatar(
    platform: State<'_, Platform>,
    accounts: State<'_, Accounts>,
) -> Result<()> {
    let filter = FileFilter {
        label: "Picture",
        extensions: &["png", "jpg", "jpeg"],
    };
    let Some(file) = platform
        .file_dialogs
        .open_file(filter, MAX_AVATAR_FILE)
        .await?
    else {
        return Ok(());
    };
    accounts.set_avatar(&file.bytes).await
}

#[tauri::command]
pub async fn account_delete(accounts: State<'_, Accounts>) -> Result<()> {
    accounts.delete_account().await
}

#[tauri::command]
pub async fn sources_list(sources: State<'_, Sources>) -> Result<Vec<Source>> {
    let sources = sources.inner().clone();
    blocking(move || sources.list()).await
}

/// Reads a source's catalog without holding up the command. A failure shows in
/// the source's status.
fn refresh_later(sources: &Sources, id: String) {
    let sources = sources.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = sources.refresh(&id, true).await {
            tracing::warn!(code = %error.code, "a source could not be read");
        }
    });
}

#[tauri::command]
pub async fn source_add(sources: State<'_, Sources>, source: NewSource) -> Result<Source> {
    let added = sources.add(source).await?;
    refresh_later(&sources, added.id.clone());
    Ok(added)
}

#[tauri::command]
pub async fn source_update(
    sources: State<'_, Sources>,
    id: String,
    change: SourceChange,
) -> Result<Source> {
    let updated = sources.update(&id, change).await?;
    refresh_later(&sources, id);
    Ok(updated)
}

#[tauri::command]
pub async fn source_remove(
    sources: State<'_, Sources>,
    cache: State<'_, Cache>,
    id: String,
) -> Result<()> {
    let (sources, cache) = (sources.inner().clone(), cache.inner().clone());
    blocking(move || {
        sources.remove(&id)?;
        cache.forget_source(&id)
    })
    .await
}

#[tauri::command]
pub async fn source_refresh(sources: State<'_, Sources>, id: String) -> Result<()> {
    sources.refresh(&id, true).await
}

/// Writes a manifest for a folder of the library into a folder chosen in the
/// system picker. `None` when the user cancels.
#[tauri::command]
pub async fn manifest_generate(
    platform: State<'_, Platform>,
    accounts: State<'_, Accounts>,
    generator: State<'_, ManifestGenerator>,
    folder_id: String,
    path: String,
    base_url: Option<String>,
    artwork: bool,
) -> Result<Option<ManifestSummary>> {
    if !accounts.can_use(Feature::ManifestGeneration)? {
        return Err(AppError::new("GATE_DENIED", "Sign in to make manifests."));
    }
    let Some(out_dir) = platform.folder_picker.pick_folder().await? else {
        return Ok(None);
    };
    let generator = generator.inner().clone();
    let request = ManifestRequest {
        folder_id,
        path,
        out_dir,
        base_url,
        artwork,
    };
    blocking(move || generator.generate(&request).map(Some)).await
}

async fn with_cache<T: Send + 'static>(
    cache: State<'_, Cache>,
    job: impl FnOnce(&Cache) -> Result<T> + Send + 'static,
) -> Result<T> {
    let cache = cache.inner().clone();
    blocking(move || job(&cache)).await
}

#[tauri::command]
pub async fn cache_status(cache: State<'_, Cache>) -> Result<CacheStatus> {
    with_cache(cache, Cache::status).await
}

#[tauri::command]
pub async fn cache_pin(cache: State<'_, Cache>, refs: Vec<CacheRef>) -> Result<()> {
    with_cache(cache, move |cache| cache.pin(&refs)).await
}

#[tauri::command]
pub async fn cache_unpin(cache: State<'_, Cache>, refs: Vec<CacheRef>) -> Result<()> {
    with_cache(cache, move |cache| cache.unpin(&refs)).await
}

#[tauri::command]
pub async fn cache_clear(cache: State<'_, Cache>) -> Result<()> {
    with_cache(cache, Cache::clear).await
}

/// Moves the cache to a folder chosen in the system picker, or back to the
/// default one. Nothing changes when the user cancels.
#[tauri::command]
pub async fn cache_set_location(
    platform: State<'_, Platform>,
    settings: State<'_, Settings>,
    cache: State<'_, Cache>,
    reset: bool,
) -> Result<CacheStatus> {
    let location = if reset {
        Some(String::new())
    } else {
        platform
            .folder_picker
            .pick_folder()
            .await?
            .map(|folder| folder.0)
    };
    if let Some(location) = location {
        settings.set(cache::LOCATION, Value::String(location))?;
    }
    with_cache(cache, |cache| {
        cache.apply_settings()?;
        cache.status()
    })
    .await
}

/// Where the data is, and why when it is not beside the app.
#[tauri::command]
pub async fn data_location_get(location: State<'_, DataLocation>) -> Result<DataLocation> {
    Ok(location.inner().clone())
}

/// Shows the mini player and puts the main window away.
#[tauri::command]
pub async fn mini_player_open(app: AppHandle) -> Result<()> {
    crate::window::open_mini(&app).map_err(window_error)
}

/// Closes the mini player and brings the main window back.
#[tauri::command]
pub async fn mini_player_close(app: AppHandle) -> Result<()> {
    crate::window::close_mini(&app).map_err(window_error)
}

fn window_error(error: tauri::Error) -> AppError {
    tracing::error!(%error, "could not change the mini player");
    AppError::new("WINDOW", "Could not change the mini player.")
}

async fn with_discoveries<T: Send + 'static>(
    discoveries: State<'_, Discoveries>,
    job: impl FnOnce(&Discoveries) -> Result<T> + Send + 'static,
) -> Result<T> {
    let discoveries = discoveries.inner().clone();
    blocking(move || job(&discoveries)).await
}

#[tauri::command]
pub async fn discoveries_list(discoveries: State<'_, Discoveries>) -> Result<Vec<Discovery>> {
    with_discoveries(discoveries, Discoveries::list).await
}

#[tauri::command]
pub async fn discovery_add(
    discoveries: State<'_, Discoveries>,
    song: DiscoveryChange,
) -> Result<Discovery> {
    with_discoveries(discoveries, move |list| list.add(song)).await
}

#[tauri::command]
pub async fn discovery_update(
    discoveries: State<'_, Discoveries>,
    id: String,
    change: DiscoveryChange,
) -> Result<Discovery> {
    with_discoveries(discoveries, move |list| list.update(&id, change)).await
}

#[tauri::command]
pub async fn discovery_delete(discoveries: State<'_, Discoveries>, id: String) -> Result<()> {
    with_discoveries(discoveries, move |list| list.delete(&id)).await
}

#[tauri::command]
pub async fn discovery_videos(
    discoveries: State<'_, Discoveries>,
    id: String,
) -> Result<Vec<DiscoveryVideo>> {
    discoveries.videos(&id).await
}

/// Opens a page about a discovery. The core makes the address, so the UI never
/// supplies one.
#[tauri::command]
pub async fn discovery_open(
    app: AppHandle,
    discoveries: State<'_, Discoveries>,
    id: String,
    page: DiscoveryPage,
) -> Result<()> {
    let url = with_discoveries(discoveries, move |list| list.page(&id, page)).await?;
    open_in_browser(&app, url)
}

#[tauri::command]
pub async fn discoveries_sync(discoveries: State<'_, Discoveries>) -> Result<()> {
    discoveries.sync().await
}

/// How many discoveries have changes that signing out would lose.
#[tauri::command]
pub async fn discoveries_unsent(discoveries: State<'_, Discoveries>) -> Result<u32> {
    with_discoveries(discoveries, Discoveries::unsent).await
}

const DISCOVERIES_FILE: FileFilter = FileFilter {
    label: "List of songs",
    extensions: &["json"],
};

/// `None` when the user cancels.
#[tauri::command]
pub async fn discoveries_import(
    platform: State<'_, Platform>,
    discoveries: State<'_, Discoveries>,
) -> Result<Option<DiscoveryImport>> {
    let dialogs = &platform.file_dialogs;
    let Some(file) = dialogs
        .open_file(DISCOVERIES_FILE, discoveries::MAX_FILE)
        .await?
    else {
        return Ok(None);
    };
    let companion =
        dialogs.open_beside(&file, discoveries::COMPANION_FILE, discoveries::MAX_FILE)?;
    with_discoveries(discoveries, move |list| {
        list.import(&file.bytes, companion.as_deref())
    })
    .await
    .map(Some)
}

/// Returns the file's name, or `None` when the user cancels.
#[tauri::command]
pub async fn discoveries_export(
    platform: State<'_, Platform>,
    discoveries: State<'_, Discoveries>,
) -> Result<Option<String>> {
    let bytes = with_discoveries(discoveries, Discoveries::export).await?;
    platform
        .file_dialogs
        .save_file("Discoveries.json", DISCOVERIES_FILE, bytes)
        .await
}
