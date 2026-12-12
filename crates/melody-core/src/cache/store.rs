//! The offline cache's rows: what is kept, what is pinned and what to fetch.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::Database;
use crate::error::Result;
use crate::model::{CacheRef, CacheScopeKind};
use crate::time::now_ms;

#[derive(Debug, Clone)]
pub(super) struct Kept {
    pub key: String,
    pub path: String,
}

fn kind_name(kind: CacheScopeKind) -> &'static str {
    match kind {
        CacheScopeKind::Track => "track",
        CacheScopeKind::Album => "album",
        CacheScopeKind::Playlist => "playlist",
    }
}

pub(super) fn add_pins(db: &Database, refs: &[CacheRef]) -> Result<()> {
    let refs = refs.to_vec();
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for found in &refs {
            transaction.execute(
                "INSERT INTO offline_pins (kind, id) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                params![kind_name(found.kind), found.id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })
}

pub(super) fn remove_pins(db: &Database, refs: &[CacheRef]) -> Result<()> {
    let refs = refs.to_vec();
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for found in &refs {
            transaction.execute(
                "DELETE FROM offline_pins WHERE kind = ?1 AND id = ?2",
                params![kind_name(found.kind), found.id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })
}

pub(super) fn pins(connection: &Connection) -> Result<Vec<CacheRef>> {
    let mut statement =
        connection.prepare("SELECT kind, id FROM offline_pins ORDER BY kind, id")?;
    let rows = statement.query_map([], |row| {
        let kind = match row.get::<_, String>(0)?.as_str() {
            "album" => CacheScopeKind::Album,
            "playlist" => CacheScopeKind::Playlist,
            _ => CacheScopeKind::Track,
        };
        Ok(CacheRef {
            kind,
            id: row.get(1)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every source track the pinned tracks, albums and playlists stand for, with
/// its source.
fn pinned_tracks(connection: &Connection) -> Result<HashMap<String, String>> {
    let mut tracks = HashMap::new();
    let mut add = |sql: &str, id: &str| -> Result<()> {
        let mut statement = connection.prepare_cached(sql)?;
        let rows = statement.query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?;
        for row in rows {
            let (track, source): (String, String) = row?;
            tracks.insert(track, source);
        }
        Ok(())
    };
    for found in pins(connection)? {
        match found.kind {
            CacheScopeKind::Track => add(
                "SELECT id, source_id FROM tracks WHERE id = ?1 AND source_id IS NOT NULL",
                &found.id,
            )?,
            CacheScopeKind::Album => add(
                "SELECT id, source_id FROM tracks WHERE album_id = ?1 AND source_id IS NOT NULL",
                &found.id,
            )?,
            CacheScopeKind::Playlist => {
                // A playlist that was deleted pins nothing.
                let Ok(items) = crate::playlists::items(connection, &found.id) else {
                    continue;
                };
                for item in items {
                    add(
                        "SELECT id, source_id FROM tracks
                         WHERE id = ?1 AND source_id IS NOT NULL",
                        &item.track.id,
                    )?;
                }
            }
        }
    }
    Ok(tracks)
}

/// Brings the rows' pinned marks in step with the pinned items, adding a row
/// for each track still to be fetched. `path` names a track's file.
pub(super) fn sync_pins(db: &Database, path: impl Fn(&str) -> String) -> Result<bool> {
    let wanted = db.read(pinned_tracks)?;
    let new: Vec<(String, String, String)> = wanted
        .iter()
        .map(|(track, source)| (track.clone(), source.clone(), path(track)))
        .collect();
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        let mut changed = 0;
        for (track, source, path) in &new {
            changed += transaction
                .prepare_cached(
                    "INSERT INTO offline_cache (ref_key, source_id, path, pinned)
                     VALUES (?1, ?2, ?3, 1)
                     ON CONFLICT (ref_key) DO UPDATE SET pinned = 1 WHERE pinned = 0",
                )?
                .execute(params![track, source, path])?;
        }
        let keys: Vec<&String> = new.iter().map(|(track, ..)| track).collect();
        let keys = serde_json::json!(keys).to_string();
        changed += transaction.execute(
            "UPDATE offline_cache SET pinned = 0
             WHERE pinned = 1 AND ref_key NOT IN (SELECT value FROM json_each(?1))",
            [&keys],
        )?;
        // Nothing to keep: not fetched, and no longer asked for.
        transaction.execute(
            "DELETE FROM offline_cache WHERE pinned = 0 AND complete = 0",
            [],
        )?;
        transaction.commit()?;
        Ok(changed > 0)
    })
}

/// The pinned tracks still to be fetched.
pub(super) fn waiting(db: &Database) -> Result<Vec<(Kept, String)>> {
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT c.ref_key, c.path, c.source_id FROM offline_cache c
                 JOIN source_tracks st ON st.track_id = c.ref_key
             WHERE c.pinned = 1 AND c.complete = 0 AND st.missing = 0
             ORDER BY c.ref_key",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                Kept {
                    key: row.get(0)?,
                    path: row.get(1)?,
                },
                row.get(2)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })
}

/// Where a track's complete copy is.
pub(super) fn complete_path(db: &Database, key: &str) -> Result<Option<String>> {
    db.read(|connection| {
        Ok(connection
            .query_row(
                "SELECT path FROM offline_cache WHERE ref_key = ?1 AND complete = 1",
                [key],
                |row| row.get(0),
            )
            .optional()?)
    })
}

pub(super) fn touch(db: &Database, key: &str) -> Result<()> {
    let key = key.to_owned();
    db.write(move |connection| {
        connection.execute(
            "UPDATE offline_cache SET last_played_at = ?2 WHERE ref_key = ?1",
            params![key, now_ms()],
        )?;
        Ok(())
    })
}

pub(super) fn finished(
    db: &Database,
    key: &str,
    source_id: &str,
    path: &str,
    size: u64,
) -> Result<()> {
    let (key, source_id, path) = (key.to_owned(), source_id.to_owned(), path.to_owned());
    db.write(move |connection| {
        connection.execute(
            "INSERT INTO offline_cache (ref_key, source_id, path, size, complete, last_played_at)
             VALUES (?1, ?2, ?3, ?4, 1, ?5)
             ON CONFLICT (ref_key) DO UPDATE SET path = ?3, size = ?4, complete = 1",
            params![key, source_id, path, size, now_ms()],
        )?;
        Ok(())
    })
}

/// Bytes held, and how many of them are pinned.
pub(super) fn usage(connection: &Connection) -> Result<(u64, u64)> {
    Ok(connection.query_row(
        "SELECT coalesce(sum(size), 0), coalesce(sum(size) FILTER (WHERE pinned), 0)
         FROM offline_cache WHERE complete = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?)
}

/// The unpinned copies, least recently played first, with their sizes.
pub(super) fn evictable(db: &Database) -> Result<Vec<(Kept, u64)>> {
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT ref_key, path, size FROM offline_cache
             WHERE complete = 1 AND pinned = 0 ORDER BY last_played_at, ref_key",
        )?;
        let rows = statement.query_map([], |row| {
            Ok((
                Kept {
                    key: row.get(0)?,
                    path: row.get(1)?,
                },
                row.get(2)?,
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })
}

pub(super) fn all(db: &Database, source_id: Option<&str>) -> Result<Vec<Kept>> {
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT ref_key, path FROM offline_cache WHERE ?1 IS NULL OR source_id = ?1",
        )?;
        let rows = statement.query_map([source_id], |row| {
            Ok(Kept {
                key: row.get(0)?,
                path: row.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })
}

/// Forgets copies, and with them the tracks kept only for their copy.
pub(super) fn remove(db: &Database, keys: Vec<String>) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for key in &keys {
            transaction.execute("DELETE FROM offline_cache WHERE ref_key = ?1", [key])?;
            transaction.execute(
                "DELETE FROM tracks WHERE id = ?1
                     AND EXISTS (SELECT 1 FROM source_tracks WHERE track_id = ?1 AND missing)",
                [key],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })
}

pub(super) fn clear_pins(db: &Database) -> Result<()> {
    db.write(|connection| {
        connection.execute("DELETE FROM offline_pins", [])?;
        Ok(())
    })
}

pub(super) fn set_path(db: &Database, key: &str, path: &str) -> Result<()> {
    let (key, path) = (key.to_owned(), path.to_owned());
    db.write(move |connection| {
        connection.execute(
            "UPDATE offline_cache SET path = ?2 WHERE ref_key = ?1",
            params![key, path],
        )?;
        Ok(())
    })
}
