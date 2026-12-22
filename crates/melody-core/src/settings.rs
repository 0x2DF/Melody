//! Key/value JSON settings with a defaults table (SDS §6.16).

use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ts_rs::TS;

use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};

#[derive(Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum QueueBehaviour {
    Replace,
    Add,
}

/// The shape of the settings snapshot, from which the UI's type is generated.
#[derive(Debug, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "Settings")]
pub struct SettingsValues {
    #[serde(rename = "playback.queueBehaviour")]
    pub queue_behaviour: QueueBehaviour,
    #[serde(rename = "playback.gapless")]
    pub gapless: bool,
    #[serde(rename = "playback.replayGain")]
    pub replay_gain: bool,
    #[serde(rename = "recommendations.enabled")]
    pub recommendations: bool,
    #[serde(rename = "ui.sidebarCollapsed")]
    pub sidebar_collapsed: bool,
    /// Whether track lists have a Quality column.
    #[serde(rename = "ui.showQuality")]
    pub show_quality: bool,
    /// Where the offline cache goes; empty for the app's own folder.
    #[serde(rename = "cache.location")]
    pub cache_location: String,
    /// Zero means no limit.
    #[serde(rename = "cache.limitBytes")]
    #[ts(type = "number")]
    pub cache_limit_bytes: u64,
    #[serde(rename = "cache.whileStreaming")]
    pub cache_while_streaming: bool,
    /// One of [`SKINS`].
    #[serde(rename = "ui.skin")]
    pub skin: String,
    /// One of [`TITLE_BARS`].
    #[serde(rename = "ui.titleBar")]
    pub title_bar: String,
    /// One of [`TRANSPARENCIES`].
    #[serde(rename = "ui.transparency")]
    pub transparency: String,
    /// Where the mini player was last left, as `x,y` in screen pixels; empty
    /// until it has been moved.
    #[serde(rename = "ui.miniPlayerPosition")]
    pub mini_player_position: String,
}

/// The setting holding the chosen skin.
pub const SKIN: &str = "ui.skin";

/// The skins the UI can wear, the first being the default. The UI holds their
/// looks and the app crate their icons.
pub const SKINS: [&str; 7] = [
    "evergreen",
    "liner",
    "phosphor",
    "tidepool",
    "blueprint",
    "aurora",
    "deco",
];

/// The setting holding the title bar style.
pub const TITLE_BAR: &str = "ui.titleBar";

/// The title bars the window can have, the first being the default. `system` is
/// the operating system's own; the others are drawn by the UI.
pub const TITLE_BARS: [&str; 4] = ["slim", "glass", "bold", "system"];

/// The setting holding the window transparency.
pub const TRANSPARENCY: &str = "ui.transparency";

/// The setting holding where the mini player window was left.
pub const MINI_PLAYER_POSITION: &str = "ui.miniPlayerPosition";

/// How much of the desktop shows through, the first being the default and each
/// showing more than the one before. All but `off` make the window's own colours
/// see-through; `blurred` also blurs what is behind them.
pub const TRANSPARENCIES: [&str; 4] = ["off", "blurred", "glass", "clear"];

/// Levels that were once offered, both now kept as `blurred`.
const BLURRED_BEFORE: [&str; 2] = ["mica", "acrylic"];

const GIB: u64 = 1024 * 1024 * 1024;

/// Every setting and its default. A new value must have the default's JSON type.
fn defaults() -> Map<String, Value> {
    [
        ("playback.queueBehaviour", json!("replace")),
        ("playback.gapless", json!(true)),
        ("playback.replayGain", json!(false)),
        ("recommendations.enabled", json!(true)),
        ("ui.sidebarCollapsed", json!(false)),
        ("ui.showQuality", json!(true)),
        ("cache.location", json!("")),
        ("cache.limitBytes", json!(5 * GIB)),
        ("cache.whileStreaming", json!(true)),
        (SKIN, json!(SKINS[0])),
        (TITLE_BAR, json!(TITLE_BARS[0])),
        (TRANSPARENCY, json!(TRANSPARENCIES[0])),
        (MINI_PLAYER_POSITION, json!("")),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect()
}

fn is_valid(key: &str, default: &Value, value: &Value) -> bool {
    match key {
        "playback.queueBehaviour" => matches!(value.as_str(), Some("replace" | "add")),
        "cache.limitBytes" => value.as_u64().is_some(),
        SKIN => value.as_str().is_some_and(|skin| SKINS.contains(&skin)),
        TITLE_BAR => value.as_str().is_some_and(|bar| TITLE_BARS.contains(&bar)),
        TRANSPARENCY => value
            .as_str()
            .is_some_and(|level| TRANSPARENCIES.contains(&level)),
        _ => std::mem::discriminant(default) == std::mem::discriminant(value),
    }
}

#[derive(Clone)]
pub struct Settings {
    db: Database,
    events: EventBus,
}

impl Settings {
    pub fn new(db: Database, events: EventBus) -> Self {
        Self { db, events }
    }

    /// All settings, with defaults for anything unset or no longer valid.
    pub fn get_all(&self) -> Result<Map<String, Value>> {
        let defaults = defaults();
        let mut settings = defaults.clone();
        let rows: Vec<(String, String)> = self.db.read(|connection| {
            let mut statement = connection.prepare("SELECT key, value_json FROM settings")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })?;
        for (key, text) in rows {
            let (Some(default), Ok(mut value)) =
                (defaults.get(&key), serde_json::from_str::<Value>(&text))
            else {
                continue;
            };
            if key == TRANSPARENCY && value.as_str().is_some_and(|v| BLURRED_BEFORE.contains(&v)) {
                value = json!("blurred");
            }
            if is_valid(&key, default, &value) {
                settings.insert(key, value);
            }
        }
        Ok(settings)
    }

    pub fn set(&self, key: &str, value: Value) -> Result<Map<String, Value>> {
        let defaults = defaults();
        let default = defaults.get(key).ok_or_else(|| {
            AppError::new("SETTINGS_UNKNOWN_KEY", "That setting does not exist.").with_details(key)
        })?;
        if !is_valid(key, default, &value) {
            return Err(AppError::new(
                "SETTINGS_INVALID_VALUE",
                "That value is not allowed for this setting.",
            )
            .with_details(key));
        }
        let now = crate::time::now_ms();
        // A single statement is its own transaction.
        let (key, text) = (key.to_owned(), value.to_string());
        self.db.write(move |connection| {
            Ok(connection.execute(
                "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (key) DO UPDATE SET value_json = ?2, updated_at = ?3",
                params![key, text, now],
            )?)
        })?;
        self.changed()
    }

    pub fn reset(&self) -> Result<Map<String, Value>> {
        self.db
            .write(|connection| Ok(connection.execute("DELETE FROM settings", [])?))?;
        self.changed()
    }

    fn changed(&self) -> Result<Map<String, Value>> {
        let settings = self.get_all()?;
        self.events
            .emit(CoreEvent::SettingsChanged(settings.clone()));
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> (Settings, EventBus, Database, tempfile::TempDir) {
        let (dir, db) = crate::db::temporary();
        let events = EventBus::new();
        (Settings::new(db.clone(), events.clone()), events, db, dir)
    }

    #[test]
    fn typed_view_covers_every_setting() {
        serde_json::from_value::<SettingsValues>(Value::Object(defaults())).unwrap();
    }

    #[test]
    fn returns_defaults_when_unset() {
        let (settings, _, _, _dir) = settings();
        assert_eq!(settings.get_all().unwrap(), defaults());
    }

    #[test]
    fn set_round_trips_and_announces() {
        let (settings, events, _, _dir) = settings();
        let mut receiver = events.subscribe();
        settings
            .set("playback.queueBehaviour", json!("add"))
            .unwrap();
        let all = settings.get_all().unwrap();
        assert_eq!(all["playback.queueBehaviour"], json!("add"));
        assert_eq!(
            receiver.try_recv().unwrap(),
            CoreEvent::SettingsChanged(all)
        );
    }

    #[test]
    fn rejects_unknown_keys_and_bad_values() {
        let (settings, _, _, _dir) = settings();
        let code = |key, value| settings.set(key, value).unwrap_err().code;
        assert_eq!(code("nope", json!(1)), "SETTINGS_UNKNOWN_KEY");
        assert_eq!(
            code("playback.gapless", json!("yes")),
            "SETTINGS_INVALID_VALUE"
        );
        assert_eq!(
            code("playback.queueBehaviour", json!("shuffle")),
            "SETTINGS_INVALID_VALUE"
        );
    }

    #[test]
    fn accepts_only_known_skins() {
        let (settings, _, _, _dir) = settings();
        for skin in SKINS {
            assert_eq!(settings.set(SKIN, json!(skin)).unwrap()[SKIN], json!(skin));
        }
        let error = settings.set(SKIN, json!("plaid")).unwrap_err();
        assert_eq!(error.code, "SETTINGS_INVALID_VALUE");
    }

    #[test]
    fn accepts_only_known_window_looks() {
        let (settings, _, _, _dir) = settings();
        for bar in TITLE_BARS {
            settings.set(TITLE_BAR, json!(bar)).unwrap();
        }
        for level in TRANSPARENCIES {
            settings.set(TRANSPARENCY, json!(level)).unwrap();
        }
        for key in [TITLE_BAR, TRANSPARENCY] {
            let error = settings.set(key, json!("plaid")).unwrap_err();
            assert_eq!(error.code, "SETTINGS_INVALID_VALUE");
        }
    }

    #[test]
    fn keeps_a_former_material_as_blurred() {
        let (settings, _, db, _dir) = settings();
        for level in BLURRED_BEFORE {
            db.write(move |connection| {
                Ok(connection.execute(
                    "INSERT OR REPLACE INTO settings VALUES (?1, ?2, 0)",
                    params![TRANSPARENCY, json!(level).to_string()],
                )?)
            })
            .unwrap();
            assert_eq!(settings.get_all().unwrap()[TRANSPARENCY], json!("blurred"));
        }
    }

    #[test]
    fn ignores_a_corrupt_stored_value() {
        let (settings, _, db, _dir) = settings();
        db.write(|connection| {
            Ok(connection.execute(
                "INSERT INTO settings VALUES ('playback.gapless', '{oops', 0)",
                [],
            )?)
        })
        .unwrap();
        assert_eq!(settings.get_all().unwrap(), defaults());
    }

    #[test]
    fn reset_restores_defaults() {
        let (settings, _, _, _dir) = settings();
        settings.set("ui.sidebarCollapsed", json!(true)).unwrap();
        assert_eq!(settings.reset().unwrap(), defaults());
    }
}
