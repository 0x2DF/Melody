//! Key/value JSON settings with a defaults table (SDS §6.16).

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::params;
use serde_json::{Map, Value, json};

use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};

/// Every setting and its default. A new value must have the default's JSON type.
fn defaults() -> Map<String, Value> {
    [
        ("playback.queueBehaviour", json!("replace")),
        ("playback.gapless", json!(true)),
        ("playback.replayGain", json!(false)),
        ("recommendations.enabled", json!(true)),
        ("ui.sidebarCollapsed", json!(false)),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect()
}

fn is_valid(key: &str, default: &Value, value: &Value) -> bool {
    match key {
        "playback.queueBehaviour" => matches!(value.as_str(), Some("replace" | "add")),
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
        let connection = self.db.lock();
        let mut statement = connection.prepare("SELECT key, value_json FROM settings")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (key, text) = row?;
            let (Some(default), Ok(value)) =
                (defaults.get(&key), serde_json::from_str::<Value>(&text))
            else {
                continue;
            };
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
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as i64);
        // A single statement is its own transaction.
        self.db.lock().execute(
            "INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value_json = ?2, updated_at = ?3",
            params![key, value.to_string(), now],
        )?;
        self.changed()
    }

    pub fn reset(&self) -> Result<Map<String, Value>> {
        self.db.lock().execute("DELETE FROM settings", [])?;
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

    fn settings() -> (Settings, EventBus, Database) {
        let db = Database::open_in_memory().unwrap();
        let events = EventBus::new();
        (Settings::new(db.clone(), events.clone()), events, db)
    }

    #[test]
    fn returns_defaults_when_unset() {
        let (settings, _, _) = settings();
        assert_eq!(settings.get_all().unwrap(), defaults());
    }

    #[test]
    fn set_round_trips_and_announces() {
        let (settings, events, _) = settings();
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
        let (settings, _, _) = settings();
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
    fn ignores_a_corrupt_stored_value() {
        let (settings, _, db) = settings();
        db.lock()
            .execute(
                "INSERT INTO settings VALUES ('playback.gapless', '{oops', 0)",
                [],
            )
            .unwrap();
        assert_eq!(settings.get_all().unwrap(), defaults());
    }

    #[test]
    fn reset_restores_defaults() {
        let (settings, _, _) = settings();
        settings.set("ui.sidebarCollapsed", json!(true)).unwrap();
        assert_eq!(settings.reset().unwrap(), defaults());
    }
}
