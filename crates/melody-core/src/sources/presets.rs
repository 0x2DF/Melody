//! Preset sources: their definitions from the backend, and the results of them
//! that are kept for display (SDS §6.3).

use rusqlite::params;
use serde::Deserialize;
use serde_json::Value;

use super::{archive, jamendo, source_name};
use crate::db::Database;
use crate::error::Result;
use crate::player::MediaRef;

/// Results not seen for this long are forgotten.
const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;
const MAX_CONFIG: usize = 4_096;

/// A row of the backend's `preset_sources`.
#[derive(Debug, Deserialize)]
pub(crate) struct PresetRow {
    pub id: String,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub config: Value,
    pub enabled: bool,
    #[serde(default)]
    pub sort: i64,
}

/// Jamendo's public client id, from the preset's settings.
pub(crate) fn client_id(config: &Value) -> Option<&str> {
    config["clientId"].as_str().filter(|id| !id.is_empty())
}

fn usable_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Takes on the backend's list. One it no longer lists is kept, unlisted, so
/// that playlists and offline copies still name their tracks.
pub(crate) fn save_presets(db: &Database, rows: Vec<PresetRow>) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        transaction.execute("UPDATE sources SET listed = 0 WHERE is_preset", [])?;
        for row in rows {
            // The address is Melody's own, whatever the settings say.
            let url = match row.kind.as_str() {
                "jamendo" => jamendo::BASE,
                "internet_archive" => archive::BASE,
                // A kind a later version knows.
                _ => continue,
            };
            let config = row.config.to_string();
            if !usable_id(&row.id) || config.len() > MAX_CONFIG {
                continue;
            }
            let ready = row.kind != "jamendo" || client_id(&row.config).is_some();
            let (status, message) = if ready {
                ("online", None)
            } else {
                ("invalid", Some("This source is not set up yet."))
            };
            transaction.execute(
                "INSERT INTO sources (id, kind, name, url, is_preset, config_json, status,
                     message, listed, sort)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (id) DO UPDATE SET name = ?3, url = ?4, config_json = ?5,
                     status = ?6, message = ?7, listed = ?8, sort = ?9
                 WHERE is_preset",
                params![
                    row.id,
                    row.kind,
                    source_name(&row.name),
                    url,
                    config,
                    status,
                    message,
                    row.enabled,
                    row.sort
                ],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })
}

/// The tracks that something the user made or heard still names.
fn referred(db: &Database) -> Result<Vec<String>> {
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT ref_json FROM queue_entries
             UNION ALL SELECT ref_json FROM playlist_entries
             UNION ALL SELECT ref_json FROM play_history",
        )?;
        let mut ids: Vec<String> = Vec::new();
        for text in statement.query_map([], |row| row.get::<_, String>(0))? {
            if let Ok(media) = serde_json::from_str::<MediaRef>(&text?) {
                ids.push(media.track_id());
            }
        }
        let mut statement = connection.prepare(
            "SELECT ref_key FROM offline_cache
             UNION ALL SELECT id FROM offline_pins WHERE kind = 'track'",
        )?;
        for id in statement.query_map([], |row| row.get(0))? {
            ids.push(id?);
        }
        Ok(ids)
    })
}

/// Forgets the preset results that nothing names and that have not been seen
/// for 30 days.
pub(crate) fn prune(db: &Database, now: i64) -> Result<()> {
    let keep = serde_json::json!(referred(db)?).to_string();
    let before = now - KEEP_MS;
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        transaction.execute(
            "DELETE FROM tracks WHERE origin = 'preset'
                 AND id IN (SELECT track_id FROM source_tracks WHERE last_seen_at < ?1)
                 AND id NOT IN (SELECT value FROM json_each(?2))",
            params![before, keep],
        )?;
        transaction.execute(
            "DELETE FROM preset_listings WHERE fetched_at < ?1",
            [before],
        )?;
        transaction.execute(
            "DELETE FROM artwork WHERE NOT EXISTS
                 (SELECT 1 FROM tracks WHERE tracks.artwork_id = artwork.id)",
            [],
        )?;
        transaction.commit()?;
        Ok(())
    })
}
