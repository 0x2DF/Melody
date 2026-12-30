//! The `discoveries`, `discovery_changes` and `discovery_sync` tables.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Map, Value, json};

use super::key_of;
use crate::accounts::DiscoveryRow;
use crate::db::Database;
use crate::error::{AppError, Result};
use crate::identity::fold;
use crate::model::Discovery;

const COLUMNS: &str = "id, title, artist, album, genre, reference_url, note, video_id, status,
                       favorite, added_via, created_at";

/// Something the backend has to be told.
pub struct Pending {
    pub id: String,
    pub is_new: bool,
    pub fields: Map<String, Value>,
    pub version: i64,
}

/// Enumerations are stored by the names IPC and the backend use.
fn name<T: serde::Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(name)) => name,
        _ => String::new(),
    }
}

fn parse<T: serde::de::DeserializeOwned>(row: &Row, index: usize) -> rusqlite::Result<T> {
    let text: String = row.get(index)?;
    serde_json::from_value(Value::String(text)).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, error.into())
    })
}

fn discovery(row: &Row) -> rusqlite::Result<Discovery> {
    Ok(Discovery {
        id: row.get(0)?,
        title: row.get(1)?,
        artist: row.get(2)?,
        album: row.get(3)?,
        genre: row.get(4)?,
        reference_url: row.get(5)?,
        note: row.get(6)?,
        video_id: row.get(7)?,
        status: parse(row, 8)?,
        favorite: row.get(9)?,
        added_via: parse(row, 10)?,
        created_at: row.get(11)?,
    })
}

pub fn list(db: &Database, user: &str) -> Result<Vec<Discovery>> {
    db.read(|connection| {
        let mut statement = connection.prepare(&format!(
            "SELECT {COLUMNS} FROM discoveries WHERE user_id = ?1 ORDER BY created_at DESC, id"
        ))?;
        let rows = statement.query_map([user], discovery)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })
}

pub fn get(connection: &Connection, user: &str, id: &str) -> Result<Discovery> {
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM discoveries WHERE id = ?1 AND user_id = ?2"),
            [id, user],
            discovery,
        )
        .optional()?
        .ok_or_else(|| {
            AppError::new(
                "DISCOVERY_NOT_FOUND",
                "That song is no longer in your list.",
            )
        })
}

pub fn count(connection: &Connection, user: &str) -> Result<usize> {
    let count: i64 = connection.query_row(
        "SELECT count(*) FROM discoveries WHERE user_id = ?1",
        [user],
        |row| row.get(0),
    )?;
    Ok(count as usize)
}

/// Another discovery of the same song.
pub fn same_song(
    connection: &Connection,
    user: &str,
    song: &Discovery,
) -> Result<Option<Discovery>> {
    let Some(key) = key_of(song) else {
        return Ok(None);
    };
    Ok(connection
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM discoveries
                 WHERE user_id = ?1 AND track_key = ?2 AND id <> ?3"
            ),
            [user, &key, &song.id],
            discovery,
        )
        .optional()?)
}

/// Whether a song that lacks a name is listed under the same one, so importing
/// a list again does not repeat it.
pub fn same_names(connection: &Connection, user: &str, song: &Discovery) -> Result<bool> {
    if key_of(song).is_some() {
        return Ok(false);
    }
    let mut statement = connection.prepare_cached(
        "SELECT title, artist FROM discoveries WHERE user_id = ?1 AND track_key IS NULL",
    )?;
    let rows = statement.query_map([user], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let wanted = (fold(&song.title), fold(&song.artist));
    for row in rows {
        let (title, artist) = row?;
        if (fold(&title), fold(&artist)) == wanted {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn insert(connection: &Connection, user: &str, song: &Discovery) -> Result<()> {
    connection.execute(
        &format!(
            "INSERT OR REPLACE INTO discoveries ({COLUMNS}, user_id, track_key)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"
        ),
        params![
            song.id,
            song.title,
            song.artist,
            song.album,
            song.genre,
            song.reference_url,
            song.note,
            song.video_id,
            name(song.status),
            song.favorite,
            name(song.added_via),
            song.created_at,
            user,
            key_of(song),
        ],
    )?;
    Ok(())
}

/// Writes back a discovery that is there already.
pub fn save(connection: &Connection, song: &Discovery) -> Result<()> {
    connection.execute(
        "UPDATE discoveries SET title = ?2, artist = ?3, album = ?4, genre = ?5,
             reference_url = ?6, note = ?7, video_id = ?8, status = ?9, favorite = ?10,
             track_key = ?11
         WHERE id = ?1",
        params![
            song.id,
            song.title,
            song.artist,
            song.album,
            song.genre,
            song.reference_url,
            song.note,
            song.video_id,
            name(song.status),
            song.favorite,
            key_of(song),
        ],
    )?;
    Ok(())
}

pub fn remove(connection: &Connection, id: &str) -> Result<()> {
    connection.execute("DELETE FROM discoveries WHERE id = ?1", [id])?;
    Ok(())
}

/// A discovery's fields by their backend names.
fn fields(song: &Discovery) -> Map<String, Value> {
    let value = json!({
        "title": song.title,
        "artist": song.artist,
        "album": song.album,
        "genre": song.genre,
        "reference_url": song.reference_url,
        "note": song.note,
        "video_id": song.video_id,
        "status": song.status,
        "favorite": song.favorite,
        "track_key": key_of(song),
    });
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

fn change_of(connection: &Connection, id: &str) -> Result<Option<Pending>> {
    let row: Option<(bool, String, i64)> = connection
        .query_row(
            "SELECT is_new, fields_json, version FROM discovery_changes WHERE discovery_id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    Ok(row.map(|(is_new, fields, version)| Pending {
        id: id.to_owned(),
        is_new,
        fields: serde_json::from_str(&fields).unwrap_or_default(),
        version,
    }))
}

fn put_change(
    connection: &Connection,
    user: &str,
    id: &str,
    is_new: bool,
    fields: &Map<String, Value>,
    version: i64,
) -> Result<()> {
    connection.execute(
        "INSERT OR REPLACE INTO discovery_changes VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, user, is_new, json!(fields).to_string(), version],
    )?;
    Ok(())
}

pub fn note_new(connection: &Connection, user: &str, song: &Discovery) -> Result<()> {
    let mut all = fields(song);
    all.insert("id".into(), json!(song.id));
    all.insert("added_via".into(), json!(song.added_via));
    all.insert(
        "created_at".into(),
        json!(iso(connection, song.created_at)?),
    );
    put_change(connection, user, &song.id, true, &all, 1)
}

/// Adds what differs between two states of a discovery to what is to be sent.
pub fn note_change(
    connection: &Connection,
    user: &str,
    before: &Discovery,
    after: &Discovery,
) -> Result<()> {
    let old = fields(before);
    let changed: Map<String, Value> = fields(after)
        .into_iter()
        .filter(|(key, value)| old.get(key) != Some(value))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let (is_new, mut all, version) = match change_of(connection, &after.id)? {
        Some(pending) => (pending.is_new, pending.fields, pending.version),
        None => (false, Map::new(), 0),
    };
    all.extend(changed);
    put_change(connection, user, &after.id, is_new, &all, version + 1)
}

/// Whatever else was to be sent no longer matters. If the backend never heard
/// of the discovery, being told that it is deleted does nothing.
pub fn note_deletion(connection: &Connection, user: &str, id: &str, now: i64) -> Result<()> {
    let version = change_of(connection, id)?.map_or(0, |pending| pending.version);
    let mut fields = Map::new();
    fields.insert("deleted_at".into(), json!(iso(connection, now)?));
    put_change(connection, user, id, false, &fields, version + 1)
}

/// What is to be sent, oldest additions first.
pub fn pending(db: &Database, user: &str) -> Result<Vec<Pending>> {
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT discovery_id, is_new, fields_json, version FROM discovery_changes
             WHERE user_id = ?1 ORDER BY rowid",
        )?;
        let rows = statement.query_map([user], |row| {
            let fields: String = row.get(2)?;
            Ok(Pending {
                id: row.get(0)?,
                is_new: row.get(1)?,
                fields: serde_json::from_str(&fields).unwrap_or_default(),
                version: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })
}

pub fn unsent(db: &Database, user: &str) -> Result<u32> {
    db.read(|connection| {
        Ok(connection.query_row(
            "SELECT count(*) FROM discovery_changes WHERE user_id = ?1",
            [user],
            |row| row.get(0),
        )?)
    })
}

/// Notes that changes arrived. One made again meanwhile is still to be sent,
/// but no longer as an addition.
pub fn sent(db: &Database, changes: Vec<(String, i64)>) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for (id, version) in changes {
            transaction.execute(
                "DELETE FROM discovery_changes WHERE discovery_id = ?1 AND version = ?2",
                params![id, version],
            )?;
            transaction.execute(
                "UPDATE discovery_changes SET is_new = 0 WHERE discovery_id = ?1",
                [id],
            )?;
        }
        Ok(transaction.commit()?)
    })
}

/// Gives up a change the backend refuses. What the backend has is fetched in
/// full next, which puts the copy right.
pub fn refused(db: &Database, user: &str, id: String) -> Result<()> {
    let user = user.to_owned();
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        let pending = change_of(&transaction, &id)?;
        transaction.execute(
            "DELETE FROM discovery_changes WHERE discovery_id = ?1",
            [&id],
        )?;
        if pending.is_some_and(|pending| pending.is_new) {
            remove(&transaction, &id)?;
        }
        transaction.execute("DELETE FROM discovery_sync WHERE user_id = ?1", [user])?;
        Ok(transaction.commit()?)
    })
}

/// Where the last pull got to, less `overlap` minutes, unless it was before
/// `oldest`.
pub fn since(db: &Database, user: &str, overlap: u32, oldest: i64) -> Result<Option<String>> {
    db.read(|connection| {
        Ok(connection
            .query_row(
                "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', newest, ?2) FROM discovery_sync
                 WHERE user_id = ?1 AND newest IS NOT NULL AND pulled_at > ?3",
                params![user, format!("-{overlap} minutes"), oldest],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    })
}

/// Takes in what the backend answered; `full` when that is the whole list.
/// Returns whether anything here changed. Nothing is written if `user` is no
/// longer the one signed in.
pub fn take(
    db: &Database,
    user: &str,
    rows: Vec<DiscoveryRow>,
    full: bool,
    now: i64,
) -> Result<bool> {
    let user = user.to_owned();
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        let current: Option<String> = transaction
            .query_row("SELECT user_id FROM account_cache", [], |row| row.get(0))
            .optional()?;
        if current.as_deref() != Some(user.as_str()) {
            return Ok(false);
        }
        let mut changed = false;
        if full {
            let known: std::collections::HashSet<&str> =
                rows.iter().map(|row| row.id.as_str()).collect();
            let mut statement = transaction.prepare(
                "SELECT id FROM discoveries WHERE user_id = ?1 AND id NOT IN
                     (SELECT discovery_id FROM discovery_changes WHERE is_new)",
            )?;
            let ids = statement
                .query_map([&user], |row| row.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for id in ids.iter().filter(|id| !known.contains(id.as_str())) {
                remove(&transaction, id)?;
                transaction.execute(
                    "DELETE FROM discovery_changes WHERE discovery_id = ?1",
                    [id],
                )?;
                changed = true;
            }
        }
        let newest = rows.last().map(|row| row.updated_at.clone());
        for row in rows {
            changed |= take_row(&transaction, &user, row)?;
        }
        transaction.execute(
            "INSERT INTO discovery_sync VALUES (?1, ?2, ?3) ON CONFLICT (user_id) DO UPDATE
             SET newest = coalesce(excluded.newest, newest), pulled_at = excluded.pulled_at",
            params![user, newest, now],
        )?;
        transaction.commit()?;
        Ok(changed)
    })
}

fn take_row(connection: &Connection, user: &str, row: DiscoveryRow) -> Result<bool> {
    let held = get(connection, user, &row.id).ok();
    if row.deleted_at.is_some() {
        connection.execute(
            "DELETE FROM discovery_changes WHERE discovery_id = ?1",
            [&row.id],
        )?;
        remove(connection, &row.id)?;
        return Ok(held.is_some());
    }
    let mut song = Discovery {
        created_at: millis(connection, &row.created_at)?,
        id: row.id,
        title: row.title,
        artist: row.artist,
        album: row.album,
        genre: row.genre,
        reference_url: row.reference_url,
        note: row.note,
        video_id: row.video_id,
        status: row.status,
        favorite: row.favorite,
        added_via: row.added_via,
    };
    if let Some(pending) = change_of(connection, &song.id)? {
        if pending.fields.contains_key("deleted_at") {
            return Ok(false);
        }
        // What was changed here and not sent yet stands.
        overlay(&mut song, &pending.fields);
    }
    if held.as_ref() == Some(&song) {
        return Ok(false);
    }
    insert(connection, user, &song)?;
    Ok(true)
}

fn overlay(song: &mut Discovery, changes: &Map<String, Value>) {
    fn set<T: serde::de::DeserializeOwned>(field: &mut T, value: Option<&Value>) {
        if let Some(value) = value.and_then(|value| serde_json::from_value(value.clone()).ok()) {
            *field = value;
        }
    }
    set(&mut song.title, changes.get("title"));
    set(&mut song.artist, changes.get("artist"));
    set(&mut song.album, changes.get("album"));
    set(&mut song.genre, changes.get("genre"));
    set(&mut song.reference_url, changes.get("reference_url"));
    set(&mut song.note, changes.get("note"));
    set(&mut song.video_id, changes.get("video_id"));
    set(&mut song.status, changes.get("status"));
    set(&mut song.favorite, changes.get("favorite"));
}

fn iso(connection: &Connection, ms: i64) -> Result<String> {
    Ok(connection.query_row(
        "SELECT strftime('%Y-%m-%dT%H:%M:%fZ', ?1 / 1000.0, 'unixepoch')",
        [ms],
        |row| row.get(0),
    )?)
}

fn millis(connection: &Connection, iso: &str) -> Result<i64> {
    let ms: Option<i64> = connection.query_row(
        "SELECT CAST(round(unixepoch(?1, 'subsec') * 1000) AS INTEGER)",
        [iso],
        |row| row.get(0),
    )?;
    Ok(ms.unwrap_or(0))
}

fn clear_where(db: &Database, condition: &'static str, user: String) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for table in ["discoveries", "discovery_changes", "discovery_sync"] {
            transaction.execute(&format!("DELETE FROM {table} WHERE {condition}"), [&user])?;
        }
        Ok(transaction.commit()?)
    })
}

/// Removes every user's copy from this device.
pub fn clear(db: &Database) -> Result<()> {
    clear_where(db, "?1 = ?1", String::new())
}

/// Removes the copies of everyone but `user`.
pub fn clear_others(db: &Database, user: &str) -> Result<()> {
    clear_where(db, "user_id <> ?1", user.to_owned())
}
