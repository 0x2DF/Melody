//! The windows' own look: the main window's title bar and how much of the
//! desktop shows through either window (SDS §4.1), both following the settings
//! while Melody runs; and the mini player, a small window beside the main one
//! (SDS §4.8).

use melody_core::events::{CoreEvent, EventBus};
use melody_core::settings::{MINI_PLAYER_POSITION, Settings, TITLE_BAR, TRANSPARENCY};
use serde_json::{Map, Value, json};
use tauri::utils::config::WindowEffectsConfig;
use tauri::window::{Effect, EffectsBuilder};
use tauri::{
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};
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

/// The label of the main window, as in `tauri.conf.json`.
const MAIN: &str = "main";

/// The label of the mini player window.
const MINI: &str = "mini";

/// The mini player's size, in logical pixels. It is not resizable.
const MINI_SIZE: (f64, f64) = (400.0, 220.0);

fn apply(app: &AppHandle, values: &Map<String, Value>) {
    let text = |key: &str| values.get(key).and_then(Value::as_str).unwrap_or_default();
    if let Some(window) = app.get_webview_window(MAIN) {
        // The window starts without a frame, so only the system bar gives it one.
        if let Err(error) = window.set_decorations(text(TITLE_BAR) == "system") {
            tracing::warn!(%error, "could not change the title bar");
        }
    }
    // The mini player draws its own strip, so only the material is shared.
    for label in [MAIN, MINI] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if let Err(error) = window.set_effects(effects(text(TRANSPARENCY))) {
            tracing::warn!(%error, label, "could not change the window material");
        }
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

/// A saved `x,y`, if it reads as one.
fn parse_position(text: &str) -> Option<(i32, i32)> {
    let (x, y) = text.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

/// Whether a point is on one of the screens, each given as `(x, y, width, height)`.
fn on_screen((x, y): (i32, i32), screens: &[(i32, i32, u32, u32)]) -> bool {
    screens.iter().any(|&(left, top, width, height)| {
        let (right, bottom) = (
            i64::from(left) + i64::from(width),
            i64::from(top) + i64::from(height),
        );
        (i64::from(left)..right).contains(&i64::from(x))
            && (i64::from(top)..bottom).contains(&i64::from(y))
    })
}

/// Puts the window where it was left, or in the middle of the screen when that
/// place is gone (a screen was unplugged, say).
fn place(app: &AppHandle, window: &WebviewWindow) {
    let saved = app
        .try_state::<Settings>()
        .and_then(|settings| settings.get_all().ok())
        .and_then(|values| parse_position(values.get(MINI_PLAYER_POSITION)?.as_str()?));
    let screens: Vec<_> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|monitor| {
            let (position, size) = (monitor.position(), monitor.size());
            (position.x, position.y, size.width, size.height)
        })
        .collect();
    match saved.filter(|&point| on_screen(point, &screens)) {
        Some((x, y)) => {
            if let Err(error) = window.set_position(PhysicalPosition::new(x, y)) {
                tracing::warn!(%error, "could not place the mini player");
            }
        }
        None => {
            let _ = window.center();
        }
    }
}

fn remember_position(app: &AppHandle, position: Result<PhysicalPosition<i32>, tauri::Error>) {
    let (Ok(position), Some(settings)) = (position, app.try_state::<Settings>()) else {
        return;
    };
    let text = format!("{},{}", position.x, position.y);
    if let Err(error) = settings.set(MINI_PLAYER_POSITION, json!(text)) {
        tracing::warn!(%error, "could not keep the mini player's place");
    }
}

/// Shows the mini player, small and always on top, and gets the main window out
/// of the way. Opened again, it only comes to the front.
pub fn open_mini(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(MINI) {
        window.show()?;
        return window.set_focus();
    }
    let window = WebviewWindowBuilder::new(app, MINI, WebviewUrl::App(MINI.into()))
        .title("Melody")
        .inner_size(MINI_SIZE.0, MINI_SIZE.1)
        .resizable(false)
        .maximizable(false)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .build()?;
    place(app, &window);
    if let Some(values) = app
        .try_state::<Settings>()
        .and_then(|settings| settings.get_all().ok())
    {
        apply(app, &values);
    }
    if let Some(main) = app.get_webview_window(MAIN) {
        main.minimize()?;
    }
    Ok(())
}

/// Closes the mini player; the main window comes back as it goes.
pub fn close_mini(app: &AppHandle) -> tauri::Result<()> {
    match app.get_webview_window(MINI) {
        Some(window) => window.close(),
        None => Ok(()),
    }
}

/// Keeps the two windows together: the mini player remembers its place and
/// brings the main window back when it closes, and closing the main window
/// closes the mini player with it.
pub fn on_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    match (window.label(), event) {
        (MINI, WindowEvent::CloseRequested { .. }) => {
            remember_position(app, window.outer_position())
        }
        (MINI, WindowEvent::Destroyed) => {
            if let Some(main) = app.get_webview_window(MAIN) {
                let _ = main.unminimize();
                let _ = main.show();
                let _ = main.set_focus();
            }
        }
        (MAIN, WindowEvent::Destroyed) => {
            if let Some(mini) = app.get_webview_window(MINI) {
                remember_position(app, mini.outer_position());
                let _ = mini.destroy();
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_saved_position() {
        assert_eq!(parse_position("120,-40"), Some((120, -40)));
        assert_eq!(parse_position(" 1 , 2 "), Some((1, 2)));
        for text in ["", "12", "a,b", "1,2,3", "1.5,2"] {
            assert_eq!(parse_position(text), None, "{text:?}");
        }
    }

    #[test]
    fn a_position_must_be_on_a_screen() {
        let screens = [(0, 0, 1920, 1080), (-1280, 0, 1280, 1024)];
        assert!(on_screen((10, 10), &screens));
        assert!(on_screen((-1000, 500), &screens));
        assert!(!on_screen((1920, 10), &screens));
        assert!(!on_screen((10, 1080), &screens));
        assert!(!on_screen((10, 10), &[]));
    }

    #[test]
    fn only_the_system_materials_have_effects() {
        assert!(effects("mica").is_some());
        assert!(effects("acrylic").is_some());
        for level in ["off", "glass", "clear", ""] {
            assert!(effects(level).is_none());
        }
    }
}
