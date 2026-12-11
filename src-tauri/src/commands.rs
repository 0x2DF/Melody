//! IPC commands. Each one is a thin wrapper over the core, and must also be
//! listed in `build.rs` and the capability file.

use melody_core::Result;
use melody_core::settings::Settings;
use serde_json::{Map, Value};
use tauri::State;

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
