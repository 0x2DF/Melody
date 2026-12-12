mod artwork;
#[cfg(test)]
mod bench;
mod commands;
mod platform;
#[cfg(test)]
mod watch_tests;

use std::sync::Arc;

use melody_audio::{DeviceBackend, Engine};
use melody_core::db::Database;
use melody_core::events::EventBus;
use melody_core::library::Library;
use melody_core::lyrics::LyricsReader;
use melody_core::platform::{Platform, PlaybackEngine};
use melody_core::player::Player;
use melody_core::playlists::Playlists;
use melody_core::settings::Settings;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tokio::sync::broadcast::error::RecvError;

pub fn run() {
    tauri::Builder::default()
        // Must be first, so a second instance exits before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .register_uri_scheme_protocol(artwork::SCHEME, artwork::serve)
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            melody_core::logging::init(&data_dir.join("logs"))?;
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "Melody starting");

            let db = Database::open(&data_dir.join("melody.db")).inspect_err(|error| {
                tracing::error!(%error, "could not open the database");
            })?;
            let events = EventBus::new();
            forward_events(app.handle().clone(), &events);
            let platform = platform::desktop(app.handle().clone());
            let library = Library::new(
                db.clone(),
                events.clone(),
                platform.library_fs.clone(),
                data_dir.join("artwork"),
            );
            library.start()?;
            let settings = Settings::new(db.clone(), events.clone());
            app.manage(Playlists::new(db.clone(), events.clone()));
            app.manage(LyricsReader::new(db.clone(), platform.library_fs.clone()));
            app.manage(start_player(&platform, db, events, settings.clone())?);
            app.manage(settings);
            app.manage(library);
            app.manage(platform);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings_get,
            commands::settings_set,
            commands::settings_reset,
            commands::folders_list,
            commands::folders_add,
            commands::folders_remove,
            commands::scan_start,
            commands::scan_report,
            commands::library_tracks,
            commands::library_albums,
            commands::library_artists,
            commands::library_recent_albums,
            commands::history_recent,
            commands::library_folder,
            commands::track_get,
            commands::search,
            commands::player_get,
            commands::play,
            commands::pause,
            commands::toggle,
            commands::next,
            commands::previous,
            commands::seek,
            commands::set_volume,
            commands::set_muted,
            commands::set_repeat,
            commands::set_shuffle,
            commands::queue_get,
            commands::queue_play,
            commands::queue_add,
            commands::queue_play_next,
            commands::queue_play_entry,
            commands::queue_move,
            commands::queue_remove,
            commands::queue_clear,
            commands::queue_save_as_playlist,
            commands::playlists_list,
            commands::playlist_get,
            commands::playlist_create,
            commands::playlist_update,
            commands::playlist_delete,
            commands::playlist_add,
            commands::playlist_remove,
            commands::playlist_move,
            commands::playlist_export,
            commands::playlist_import,
            commands::favorite_toggle,
            commands::lyrics_get
        ])
        .build(tauri::generate_context!())
        .expect("error while running Melody")
        .run(|app, event| {
            if let RunEvent::Exit = event
                && let Some(player) = app.try_state::<Player>()
            {
                player.shutdown();
            }
        });
}

/// Connects the audio engine, the player and the OS media controls.
fn start_player(
    platform: &Platform,
    db: Database,
    events: EventBus,
    settings: Settings,
) -> Result<Player, Box<dyn std::error::Error>> {
    let (report, engine_events) = std::sync::mpsc::channel();
    let engine: Arc<dyn PlaybackEngine> = Arc::new(Engine::new(
        DeviceBackend,
        Box::new(move |event| {
            let _ = report.send(event);
        }),
    )?);
    platform.playback_host.start(engine.clone());
    let player = Player::new(
        db,
        events,
        platform.library_fs.clone(),
        engine,
        platform.media_controls.clone(),
        settings,
    )?;
    player.listen(engine_events)?;
    let controlled = player.clone();
    platform
        .media_controls
        .on_command(Box::new(move |command| controlled.command(command)));
    Ok(player)
}

/// Re-emits core events to the UI.
fn forward_events(app: AppHandle, events: &EventBus) {
    let mut receiver = events.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    if let Err(error) = app.emit(event.name(), event.payload()) {
                        tracing::warn!(%error, event = event.name(), "could not emit event");
                    }
                }
                Err(RecvError::Lagged(missed)) => tracing::warn!(missed, "events dropped"),
                Err(RecvError::Closed) => break,
            }
        }
    });
}
