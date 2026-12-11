mod commands;
mod platform;

use melody_core::db::Database;
use melody_core::events::EventBus;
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
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            melody_core::logging::init(&data_dir.join("logs"))?;
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "Melody starting");

            let db = Database::open(&data_dir.join("melody.db")).inspect_err(|error| {
                tracing::error!(%error, "could not open the database");
            })?;
            let events = EventBus::new();
            forward_events(app.handle().clone(), &events);
            app.manage(Settings::new(db, events));
            app.manage(platform::desktop(app.handle().clone()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::settings_get,
            commands::settings_set,
            commands::settings_reset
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
