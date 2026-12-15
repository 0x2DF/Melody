//! The window's own look: its title bar and how much of the desktop shows
//! through it (SDS §4.1). Both follow the settings while Melody runs.

use melody_core::events::{CoreEvent, EventBus};
use melody_core::settings::{Settings, TITLE_BAR, TRANSPARENCY};
use serde_json::{Map, Value};
use tauri::utils::config::WindowEffectsConfig;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{AppHandle, Manager};
use tokio::sync::broadcast::error::RecvError;

/// The material behind the window for a transparency level, if it has one.
fn effects(level: &str) -> Option<WindowEffectsConfig> {
    let effect = match level {
        "mica" => Effect::Mica,
        "acrylic" => Effect::Acrylic,
        _ => return None,
    };
    Some(EffectsBuilder::new().effect(effect).build())
}

fn apply(app: &AppHandle, values: &Map<String, Value>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let text = |key: &str| values.get(key).and_then(Value::as_str).unwrap_or_default();
    // The window starts without a frame, so only the system bar gives it one.
    if let Err(error) = window.set_decorations(text(TITLE_BAR) == "system") {
        tracing::warn!(%error, "could not change the title bar");
    }
    if let Err(error) = window.set_effects(effects(text(TRANSPARENCY))) {
        tracing::warn!(%error, "could not change the window material");
    }
}

/// Shows the chosen title bar and transparency now and whenever they change.
pub fn follow_settings(
    app: AppHandle,
    settings: &Settings,
    events: &EventBus,
) -> melody_core::error::Result<()> {
    let mut receiver = events.subscribe();
    apply(&app, &settings.get_all()?);
    tauri::async_runtime::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(CoreEvent::SettingsChanged(values)) => apply(&app, &values),
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_system_materials_have_effects() {
        assert!(effects("mica").is_some());
        assert!(effects("acrylic").is_some());
        for level in ["off", "glass", "clear", ""] {
            assert!(effects(level).is_none());
        }
    }
}
