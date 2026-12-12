//! The queue and player state in SQLite, and the play history.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, params};

use super::queue::{Entry, MediaRef, Queue};
use super::resolve;
use crate::db::Database;
use crate::error::Result;
use crate::model::{QueueMode, Repeat, Track};

const RECENT_PLAYS: usize = 10;
/// Read beyond what is shown, to make up for tracks that are gone.
const RECENT_CANDIDATES: usize = 100;

/// Player state besides the queue itself.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Levels {
    pub position_ms: u64,
    pub volume: f32,
    pub muted: bool,
}

fn name<T: serde::Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

fn named<T: serde::de::DeserializeOwned + Default>(name: String) -> T {
    serde_json::from_value(name.into()).unwrap_or_default()
}

fn write_state(connection: &Connection, queue: &Queue, levels: Levels) -> Result<()> {
    let order = queue.shuffle.then(|| {
        let ids: Vec<&str> = queue.entries.iter().map(|e| e.id.as_str()).collect();
        serde_json::json!(ids).to_string()
    });
    connection.execute(
        "INSERT INTO player_state (id, current_index, shuffle, shuffle_order_json, repeat,
             position_ms, mode, volume, muted)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT (id) DO UPDATE SET current_index = ?1, shuffle = ?2,
             shuffle_order_json = ?3, repeat = ?4, position_ms = ?5, mode = ?6,
             volume = ?7, muted = ?8",
        params![
            queue.current as u64,
            queue.shuffle,
            order,
            name(queue.repeat),
            levels.position_ms,
            name(queue.mode),
            f64::from(levels.volume),
            levels.muted,
        ],
    )?;
    Ok(())
}

/// Saves the position, volume and modes, leaving the entries as they are.
pub(crate) fn save_state(db: &Database, queue: &Queue, levels: Levels) -> Result<()> {
    // The shuffle order is already stored: it only changes with the entries.
    let queue = Queue {
        entries: Vec::new(),
        ..*queue
    };
    db.write(move |connection| {
        let order: Option<String> = connection
            .query_row(
                "SELECT shuffle_order_json FROM player_state WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        write_state(connection, &queue, levels)?;
        if queue.shuffle {
            connection.execute("UPDATE player_state SET shuffle_order_json = ?1", [order])?;
        }
        Ok(())
    })
}

/// Saves everything.
pub(crate) fn save(db: &Database, queue: &Queue, levels: Levels) -> Result<()> {
    let queue = queue.clone();
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM queue_entries", [])?;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO queue_entries (entry_id, ref_json, snapshot_json, idx, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for entry in &queue.entries {
                insert.execute(params![
                    entry.id,
                    serde_json::json!(entry.media).to_string(),
                    serde_json::json!(entry.track).to_string(),
                    entry.home,
                    entry.added_at,
                ])?;
            }
        }
        write_state(&transaction, &queue, levels)?;
        transaction.commit()?;
        Ok(())
    })
}

pub(crate) fn load(db: &Database) -> Result<(Queue, Levels)> {
    db.read(|connection| {
        let mut queue = Queue::default();
        let mut statement = connection.prepare(
            "SELECT entry_id, ref_json, snapshot_json, idx, added_at
             FROM queue_entries ORDER BY idx",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let media: String = row.get(1)?;
            let track: String = row.get(2)?;
            // An entry this version cannot read is dropped rather than fatal.
            let (Ok(media), Ok(track)) =
                (serde_json::from_str(&media), serde_json::from_str(&track))
            else {
                continue;
            };
            queue.entries.push(Entry {
                id: row.get(0)?,
                home: row.get(3)?,
                media,
                track,
                added_at: row.get(4)?,
            });
        }
        let mut levels = Levels {
            position_ms: 0,
            volume: 1.0,
            muted: false,
        };
        let state = connection
            .query_row(
                "SELECT current_index, shuffle, shuffle_order_json, repeat, position_ms,
                        mode, volume, muted
                 FROM player_state WHERE id = 1",
                [],
                |row| {
                    queue.current = row.get::<_, u64>(0)? as usize;
                    queue.shuffle = row.get(1)?;
                    queue.repeat = named::<Repeat>(row.get(3)?);
                    queue.mode = named::<QueueMode>(row.get(5)?);
                    levels.position_ms = row.get(4)?;
                    levels.volume = (row.get::<_, f64>(6)? as f32).clamp(0.0, 1.0);
                    levels.muted = row.get(7)?;
                    row.get::<_, Option<String>>(2)
                },
            )
            .optional()?
            .flatten();
        if let Some(order) = state.and_then(|json| serde_json::from_str::<Vec<String>>(&json).ok())
        {
            queue.order_by(&order);
        }
        queue.current = queue.current.min(queue.entries.len().saturating_sub(1));
        Ok((queue, levels))
    })
}

/// Sets the regular queue aside, to be brought back by `restore_snapshot`.
pub(crate) fn save_snapshot(db: &Database, queue: &Queue, position_ms: u64) -> Result<()> {
    let json = serde_json::json!({ "queue": queue, "positionMs": position_ms }).to_string();
    db.write(move |connection| {
        connection.execute(
            "INSERT INTO player_state (id, saved_queue_json) VALUES (1, ?1)
             ON CONFLICT (id) DO UPDATE SET saved_queue_json = ?1",
            [json],
        )?;
        Ok(())
    })
}

pub(crate) fn take_snapshot(db: &Database) -> Result<Option<(Queue, u64)>> {
    let json: Option<String> = db.write(|connection| {
        let json = connection
            .query_row(
                "SELECT saved_queue_json FROM player_state WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        connection.execute("UPDATE player_state SET saved_queue_json = NULL", [])?;
        Ok(json)
    })?;
    Ok(json.and_then(|json| {
        let mut value: serde_json::Value = serde_json::from_str(&json).ok()?;
        let position_ms = value["positionMs"].as_u64()?;
        let queue = serde_json::from_value(value["queue"].take()).ok()?;
        Some((queue, position_ms))
    }))
}

/// The tracks of the latest plays, newest first, each once. Tracks the library
/// no longer holds are left out.
pub(crate) fn recently_played(connection: &Connection) -> Result<Vec<Track>> {
    let mut statement = connection.prepare(&format!(
        "SELECT h.ref_json FROM (
             SELECT max(id) AS last_id, max(played_at) AS last FROM play_history
             GROUP BY track_key ORDER BY last DESC, last_id DESC LIMIT {RECENT_CANDIDATES}
         ) g JOIN play_history h ON h.id = g.last_id
         ORDER BY g.last DESC, g.last_id DESC"
    ))?;
    let refs: Vec<MediaRef> = statement
        .query_map([], |row| row.get::<_, String>(0))?
        .filter_map(|json| serde_json::from_str(&json.ok()?).ok())
        .collect();
    let mut seen = HashSet::new();
    Ok(
        resolve::resolve_refs(connection, &refs.iter().collect::<Vec<_>>())?
            .into_iter()
            .flatten()
            .map(|found| found.track)
            .filter(|track| seen.insert(track.id.clone()))
            .take(RECENT_PLAYS)
            .collect(),
    )
}

pub(crate) fn add_play(db: &Database, entry: &Entry, ms_played: u64) -> Result<i64> {
    let key = entry.track.track_key.clone();
    let media = serde_json::json!(entry.media).to_string();
    db.write(move |connection| {
        connection.execute(
            "INSERT INTO play_history (track_key, ref_json, played_at, ms_played)
             VALUES (?1, ?2, ?3, ?4)",
            params![key, media, crate::time::now_ms(), ms_played],
        )?;
        Ok(connection.last_insert_rowid())
    })
}

pub(crate) fn finish_play(db: &Database, row: i64, ms_played: u64, completed: bool) -> Result<()> {
    db.write(move |connection| {
        connection.execute(
            "UPDATE play_history SET ms_played = ?2, completed = ?3 WHERE id = ?1",
            params![row, ms_played, completed],
        )?;
        Ok(())
    })
}
