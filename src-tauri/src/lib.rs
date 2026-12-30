mod artwork;
#[cfg(test)]
mod bench;
mod commands;
mod platform;
mod spectrogram;
#[cfg(test)]
mod watch_tests;
mod window;

use std::sync::Arc;

use melody_audio::{DeviceBackend, Engine};
use melody_core::accounts::{Accounts, Config};
use melody_core::cache::{self, Cache};
use melody_core::data_dir;
use melody_core::db::Database;
use melody_core::discoveries::Discoveries;
use melody_core::events::{CoreEvent, EventBus};
use melody_core::library::Library;
use melody_core::lyrics::LyricsReader;
use melody_core::model::DataLocation;
use melody_core::platform::{AppIcon, Platform, PlaybackEngine};
use melody_core::player::Player;
use melody_core::playlists::Playlists;
use melody_core::settings::Settings;
use melody_core::sources::{ManifestGenerator, Sources};
use spectrogram::Analyses;
use tauri::{AppHandle, Emitter, Manager, RunEvent};
use tauri_plugin_deep_link::DeepLinkExt;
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
        .on_window_event(window::on_event)
        .setup(|app| {
            let located = locate_data(&app.path().app_data_dir()?)
                .unwrap_or_else(|error| platform::fatal(&error.message));
            let data_dir = located.dir;
            melody_core::logging::init(&data_dir.join("logs"))?;
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "Melody starting");
            if let Some(problem) = &located.problem {
                tracing::error!(%problem, "could not move or record the data folder");
            }

            let db = Database::open(&data_dir.join(data_dir::DATABASE)).unwrap_or_else(|error| {
                tracing::error!(%error, "could not open the database");
                platform::fatal(&format!(
                    "{}\n\nThe library is in\n{}",
                    error.message,
                    data_dir.display()
                ))
            });
            app.manage(DataLocation {
                path: data_dir.to_string_lossy().into_owned(),
                notice: located.notice,
            });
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
            follow_skin(platform.app_icon.clone(), &settings, &events)?;
            window::follow_settings(app.handle().clone(), &settings, &events)?;
            app.manage(Playlists::new(db.clone(), events.clone()));
            app.manage(LyricsReader::new(db.clone(), platform.library_fs.clone()));
            let accounts = Accounts::new(
                backend(),
                db.clone(),
                events.clone(),
                platform.secrets.clone(),
                data_dir.join("avatars"),
            )?;
            let sources = Sources::new(
                db.clone(),
                events.clone(),
                platform.secrets.clone(),
                data_dir.join("artwork"),
            );
            let cache = Cache::new(
                db.clone(),
                events.clone(),
                sources.clone(),
                settings.clone(),
                data_dir.join("cache"),
            );
            app.manage(ManifestGenerator::new(
                db.clone(),
                events.clone(),
                platform.library_fs.clone(),
                data_dir.join("artwork"),
            ));
            let player = start_player(&platform, db.clone(), events.clone(), settings.clone())?;
            player.set_cache(cache.clone());
            app.manage(player);
            app.manage(Arc::new(Analyses::new(events.clone())));
            cache::spawn_services(sources.clone(), cache.clone());
            app.manage(sources);
            app.manage(cache);
            let discoveries = Discoveries::new(accounts.clone(), db, events.clone())?;
            tauri::async_runtime::spawn(discoveries.clone().run());
            app.manage(discoveries);
            start_accounts(app, accounts, events);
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
            commands::track_reveal,
            commands::spectrogram_get,
            commands::spectrogram_cancel,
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
            commands::playlist_matches,
            commands::playlist_remove,
            commands::playlist_move,
            commands::playlist_export,
            commands::playlist_import,
            commands::favorite_toggle,
            commands::lyrics_get,
            commands::auth_state,
            commands::auth_sign_up,
            commands::auth_sign_in_password,
            commands::auth_sign_in_magic_link,
            commands::auth_sign_in_google,
            commands::auth_sign_out,
            commands::account_update,
            commands::account_set_avatar,
            commands::account_delete,
            commands::sources_list,
            commands::source_add,
            commands::source_update,
            commands::source_remove,
            commands::source_refresh,
            commands::presets_list,
            commands::preset_toggle,
            commands::explore_new,
            commands::explore_popular,
            commands::explore_genres,
            commands::explore_genre,
            commands::sources_recent_albums,
            commands::manifest_generate,
            commands::discoveries_list,
            commands::discovery_add,
            commands::discovery_update,
            commands::discovery_delete,
            commands::discovery_videos,
            commands::discovery_open,
            commands::discoveries_sync,
            commands::discoveries_unsent,
            commands::discoveries_import,
            commands::discoveries_export,
            commands::cache_status,
            commands::cache_pin,
            commands::cache_unpin,
            commands::cache_clear,
            commands::cache_set_location,
            commands::data_location_get,
            commands::mini_player_open,
            commands::mini_player_close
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

/// The folder holding the data. A development build leaves it in the app data
/// folder, as its install folder is the build output.
fn locate_data(home: &std::path::Path) -> melody_core::Result<data_dir::Located> {
    let install = platform::install_dir().filter(|_| !cfg!(debug_assertions));
    data_dir::locate(&data_dir::Places {
        home,
        install: install.as_deref(),
        protected: &platform::protected_dirs(),
    })
}

/// The backend this build signs in to. A build made without it works fully
/// offline and offers no accounts.
fn backend() -> Option<Config> {
    Config::new(
        option_env!("MELODY_SUPABASE_URL"),
        option_env!("MELODY_SUPABASE_KEY"),
    )
}

/// Keeps the session current and hands sign-in links to the core.
fn start_accounts(app: &mut tauri::App, accounts: Accounts, events: EventBus) {
    let open = move |accounts: Accounts, urls: Vec<tauri::Url>| {
        let events = events.clone();
        tauri::async_runtime::spawn(async move {
            for url in urls {
                if let Err(error) = accounts.open_link(url.as_str()).await {
                    events.emit(CoreEvent::AuthError(error));
                }
            }
        });
    };
    // Installers register the scheme; a development build does it itself.
    #[cfg(debug_assertions)]
    if let Err(error) = app.deep_link().register_all() {
        tracing::warn!(%error, "could not register the melody:// scheme");
    }
    // The link that started the app, then the ones forwarded while it runs.
    if let Ok(Some(urls)) = app.deep_link().get_current() {
        open(accounts.clone(), urls);
    }
    let linked = accounts.clone();
    app.deep_link()
        .on_open_url(move |event| open(linked.clone(), event.urls()));
    tauri::async_runtime::spawn(accounts.clone().run());
    app.manage(accounts);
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

/// Keeps the app icon that of the chosen skin.
fn follow_skin(
    icon: Arc<dyn AppIcon>,
    settings: &Settings,
    events: &EventBus,
) -> melody_core::error::Result<()> {
    let show = move |values: &serde_json::Map<String, serde_json::Value>| {
        let skin = values.get(melody_core::settings::SKIN);
        if let Some(Err(error)) = skin
            .and_then(|value| value.as_str())
            .map(|skin| icon.show(skin))
        {
            tracing::warn!(%error, "could not show the skin's icon");
        }
    };
    let mut receiver = events.subscribe();
    show(&settings.get_all()?);
    tauri::async_runtime::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(CoreEvent::SettingsChanged(values)) => show(&values),
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
    Ok(())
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
