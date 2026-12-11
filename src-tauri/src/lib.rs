mod artwork;
#[cfg(test)]
mod bench;
mod commands;
mod platform;
#[cfg(test)]
mod watch_tests;

use melody_core::db::Database;
use melody_core::events::EventBus;
use melody_core::library::Library;
use melody_core::settings::Settings;
use tauri::{AppHandle, Emitter, Manager};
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
            app.manage(Settings::new(db, events));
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
            commands::library_folder,
            commands::track_get,
            commands::search
        ])
        .run(tauri::generate_context!())
        .expect("error while running Melody");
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
