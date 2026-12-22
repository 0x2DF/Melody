//! Playlists in SQLite (SDS §6.7): the rows, their order and how entries are
//! turned back into tracks.

use std::collections::HashSet;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::identity::durations_match;
use crate::model::{
    AddedBy, Availability, Origin, Playlist, PlaylistDetail, PlaylistItem, PlaylistKind, Track,
};
use crate::player::queue::MediaRef;
use crate::player::resolve::resolve_refs;
use crate::time::now_ms;

/// The most entries a playlist holds.
pub const MAX_ENTRIES: usize = 2_048;
pub const FAVORITES: &str = "favorites";
pub const MOST_PLAYED: &str = "most_played";
const MOST_PLAYED_SIZE: usize = 100;
/// Plays are counted for files that may be gone, so more are read than shown.
const MOST_PLAYED_CANDIDATES: usize = 500;
/// Positions closer than this are renumbered before another is squeezed in.
const MIN_GAP: f64 = 1e-9;

pub(crate) fn not_found() -> AppError {
    AppError::new("PLAYLIST_NOT_FOUND", "That playlist no longer exists.")
}

pub(crate) fn read_only() -> AppError {
    AppError::new("PLAYLIST_READ_ONLY", "This playlist cannot be changed.")
}

pub(crate) fn full() -> AppError {
    AppError::new(
        "PLAYLIST_FULL",
        format!("A playlist holds up to {MAX_ENTRIES} tracks."),
    )
}

/// What an entry remembers of its track, for when the track cannot be found.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    pub title: String,
    pub artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

impl Snapshot {
    pub fn of(track: &Track) -> Self {
        Self {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration_ms: track.duration_ms,
        }
    }
}

/// An entry to be added.
pub(crate) struct NewEntry {
    pub media: MediaRef,
    pub snapshot: Snapshot,
    pub added_by: AddedBy,
}

impl NewEntry {
    /// An entry naming `track` as it is now.
    pub fn from_track(track: &Track, added_by: AddedBy) -> Self {
        Self {
            media: MediaRef::of(track),
            snapshot: Snapshot::of(track),
            added_by,
        }
    }
}

const FILE_REF: &str = "CASE WHEN json_valid(ref_json) THEN json_extract(ref_json, '$.fileId') END";
const ITEM_REF: &str = "CASE WHEN json_valid(ref_json) THEN json_extract(ref_json, '$.itemId') END";

/// The user's playlists that already hold the track of `entry`: the very file
/// or source item, or a track of the same artist and title and about the same
/// length.
pub(crate) fn holding(connection: &Connection, entry: &NewEntry) -> Result<HashSet<String>> {
    let (track_key, duration_ms, named, source_id) = match &entry.media {
        MediaRef::Library {
            file_id,
            track_key,
            duration_ms,
            ..
        } => (track_key, *duration_ms, (FILE_REF, file_id), None),
        MediaRef::Catalog {
            source_id,
            item_id,
            track_key,
            duration_ms,
            ..
        }
        | MediaRef::Preset {
            source_id,
            item_id,
            track_key,
            duration_ms,
            ..
        } => (
            track_key,
            *duration_ms,
            (ITEM_REF, item_id),
            Some(source_id),
        ),
    };
    let mut found = HashSet::new();
    let mut same_key = connection.prepare_cached(
        "SELECT e.playlist_id, e.duration_ms FROM playlist_entries e
         JOIN playlists p ON p.id = e.playlist_id
         WHERE e.track_key = ?1 AND p.kind = 'user'",
    )?;
    let rows = same_key.query_map([track_key], |row| Ok((row.get(0)?, row.get(1)?)))?;
    for row in rows {
        let (playlist, held): (String, Option<u64>) = row?;
        if durations_match(held, duration_ms) {
            found.insert(playlist);
        }
    }
    let (expression, id) = named;
    let mut same_ref = connection.prepare_cached(&format!(
        "SELECT e.playlist_id FROM playlist_entries e
         JOIN playlists p ON p.id = e.playlist_id
         WHERE {expression} = ?1 AND p.kind = 'user'
             AND (?2 IS NULL OR json_extract(ref_json, '$.sourceId') = ?2)"
    ))?;
    let rows = same_ref.query_map(params![id, source_id], |row| row.get(0))?;
    for row in rows {
        found.insert(row?);
    }
    Ok(found)
}

/// The track an entry stands for when the index holds nothing like it.
pub(crate) fn remembered(media: &MediaRef, snapshot: &Snapshot) -> Track {
    let (origin, source_id, item_id, track_key, mbid, duration_ms) = match media {
        MediaRef::Library {
            track_key,
            mbid,
            duration_ms,
            ..
        } => (Origin::Library, None, None, track_key, mbid, duration_ms),
        MediaRef::Catalog {
            source_id,
            item_id,
            track_key,
            mbid,
            duration_ms,
        }
        | MediaRef::Preset {
            source_id,
            item_id,
            track_key,
            mbid,
            duration_ms,
        } => (
            if matches!(media, MediaRef::Preset { .. }) {
                Origin::Preset
            } else {
                Origin::Catalog
            },
            Some(source_id.clone()),
            Some(item_id.clone()),
            track_key,
            mbid,
            duration_ms,
        ),
    };
    Track {
        id: media.track_id(),
        origin,
        source_id,
        item_id,
        title: snapshot.title.clone(),
        artist: snapshot.artist.clone(),
        album: snapshot.album.clone(),
        album_artist: None,
        album_id: String::new(),
        artist_id: String::new(),
        track_no: None,
        disc_no: None,
        year: None,
        genres: Vec::new(),
        duration_ms: snapshot.duration_ms.or(*duration_ms),
        mbid: mbid.clone(),
        track_key: track_key.clone(),
        artwork_id: None,
        availability: Availability::Unavailable,
        codec: None,
        bitrate_kbps: None,
    }
}

fn name<T: Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

fn playlist(row: &Row) -> rusqlite::Result<Playlist> {
    let kind: String = row.get(1)?;
    Ok(Playlist {
        id: row.get(0)?,
        kind: if kind == FAVORITES {
            PlaylistKind::Favorites
        } else {
            PlaylistKind::User
        },
        name: row.get(2)?,
        description: row.get(3)?,
        entry_count: row.get(4)?,
        duration_ms: row.get(5)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

const COLUMNS: &str =
    "id, kind, name, description, entry_count, duration_ms, created_at, updated_at";

pub(crate) fn kind_of(connection: &Connection, id: &str) -> Result<PlaylistKind> {
    if id == MOST_PLAYED {
        return Ok(PlaylistKind::MostPlayed);
    }
    Ok(row_of(connection, id)?.kind)
}

/// The stored playlist, which Most Played is not.
pub(crate) fn row_of(connection: &Connection, id: &str) -> Result<Playlist> {
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM playlists WHERE id = ?1"),
            [id],
            playlist,
        )
        .optional()?
        .ok_or_else(not_found)
}

/// Every playlist: Favorites, Most Played, then the user's by name.
pub(crate) fn list(connection: &Connection) -> Result<Vec<Playlist>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM playlists
         ORDER BY kind = 'favorites' DESC, name COLLATE NOCASE, created_at, id"
    ))?;
    let mut playlists: Vec<Playlist> = statement
        .query_map([], playlist)?
        .collect::<rusqlite::Result<_>>()?;
    let most_played = most_played_playlist(&most_played_items(connection)?);
    let after_favorites = playlists
        .iter()
        .take_while(|found| found.kind == PlaylistKind::Favorites)
        .count();
    playlists.insert(after_favorites, most_played);
    Ok(playlists)
}

fn most_played_playlist(items: &[PlaylistItem]) -> Playlist {
    Playlist {
        id: MOST_PLAYED.into(),
        kind: PlaylistKind::MostPlayed,
        name: "100 Most Played".into(),
        description: None,
        entry_count: items.len() as u32,
        duration_ms: items
            .iter()
            .map(|item| item.track.duration_ms.unwrap_or(0))
            .sum(),
        created_at: 0,
        updated_at: 0,
    }
}

/// One stored entry, before its track is found.
struct Stored {
    id: String,
    ref_json: String,
    snapshot_json: String,
    added_by: String,
    added_at: i64,
}

fn items_of(connection: &Connection, stored: Vec<Stored>) -> Result<Vec<PlaylistItem>> {
    // An entry this version cannot read is left out rather than fatal.
    let readable: Vec<(Stored, MediaRef, Snapshot)> = stored
        .into_iter()
        .filter_map(|stored| {
            let media = serde_json::from_str(&stored.ref_json).ok()?;
            let snapshot = serde_json::from_str(&stored.snapshot_json).ok()?;
            Some((stored, media, snapshot))
        })
        .collect();
    let refs: Vec<&MediaRef> = readable.iter().map(|(_, media, _)| media).collect();
    let found = resolve_refs(connection, &refs)?;
    Ok(readable
        .into_iter()
        .zip(found)
        .map(|((stored, media, snapshot), found)| PlaylistItem {
            id: stored.id,
            track: found.map_or_else(|| remembered(&media, &snapshot), |found| found.track),
            added_by: serde_json::from_value(stored.added_by.into()).unwrap_or(AddedBy::User),
            added_at: stored.added_at,
            plays: None,
        })
        .collect())
}

/// The entries in order, with their tracks as they are now.
pub(crate) fn items(connection: &Connection, id: &str) -> Result<Vec<PlaylistItem>> {
    if id == MOST_PLAYED {
        return most_played_items(connection);
    }
    kind_of(connection, id)?;
    let mut statement = connection.prepare(
        "SELECT id, ref_json, snapshot_json, added_by, added_at FROM playlist_entries
         WHERE playlist_id = ?1 ORDER BY position, id",
    )?;
    let stored = statement
        .query_map([id], |row| {
            Ok(Stored {
                id: row.get(0)?,
                ref_json: row.get(1)?,
                snapshot_json: row.get(2)?,
                added_by: row.get(3)?,
                added_at: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    items_of(connection, stored)
}

/// The tracks played most, by the number of recorded plays and then how
/// recently. Tracks the library no longer holds are left out.
fn most_played_items(connection: &Connection) -> Result<Vec<PlaylistItem>> {
    let mut statement = connection.prepare(&format!(
        "SELECT g.track_key, h.ref_json, h.played_at, g.plays FROM (
             SELECT track_key, count(*) AS plays, max(played_at) AS last, max(id) AS last_id
             FROM play_history GROUP BY track_key
             ORDER BY plays DESC, last DESC LIMIT {MOST_PLAYED_CANDIDATES}
         ) g JOIN play_history h ON h.id = g.last_id
         ORDER BY g.plays DESC, g.last DESC"
    ))?;
    let rows: Vec<(String, MediaRef, i64, u32)> = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
                row.get(3)?,
            ))
        })?
        .filter_map(|row| {
            let (key, json, played_at, plays) = row.ok()?;
            Some((key, serde_json::from_str(&json).ok()?, played_at, plays))
        })
        .collect();
    let refs: Vec<&MediaRef> = rows.iter().map(|(_, media, ..)| media).collect();
    let found = resolve_refs(connection, &refs)?;
    Ok(rows
        .into_iter()
        .zip(found)
        .filter_map(|((key, _, played_at, plays), found)| {
            Some(PlaylistItem {
                id: format!("{MOST_PLAYED}:{key}"),
                track: found?.track,
                added_by: AddedBy::User,
                added_at: played_at,
                plays: Some(plays),
            })
        })
        .take(MOST_PLAYED_SIZE)
        .collect())
}

pub(crate) fn detail(connection: &Connection, id: &str) -> Result<PlaylistDetail> {
    let items = items(connection, id)?;
    let playlist = if id == MOST_PLAYED {
        most_played_playlist(&items)
    } else {
        row_of(connection, id)?
    };
    let artwork_id = items.iter().find_map(|item| item.track.artwork_id.clone());
    let color = match &artwork_id {
        Some(artwork) => connection
            .query_row(
                "SELECT dominant_color FROM artwork WHERE id = ?1",
                [artwork],
                |row| row.get(0),
            )
            .optional()?
            .flatten(),
        None => None,
    };
    Ok(PlaylistDetail {
        playlist,
        items,
        artwork_id,
        color,
    })
}

/// Fails unless entries can be added to or taken from the playlist.
pub(crate) fn require_editable(connection: &Connection, id: &str) -> Result<PlaylistKind> {
    match kind_of(connection, id)? {
        PlaylistKind::MostPlayed => Err(read_only()),
        kind => Ok(kind),
    }
}

pub(crate) fn insert(
    transaction: &Transaction,
    name: &str,
    description: Option<&str>,
) -> Result<Playlist> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = now_ms();
    transaction.execute(
        "INSERT INTO playlists (id, kind, name, description, created_at, updated_at)
         VALUES (?1, 'user', ?2, ?3, ?4, ?4)",
        params![id, name, description, now],
    )?;
    row_of(transaction, &id)
}

/// Keeps the playlist's count and length in step with its entries.
fn refresh_totals(transaction: &Transaction, id: &str) -> Result<()> {
    transaction.execute(
        "UPDATE playlists SET
             entry_count = (SELECT count(*) FROM playlist_entries WHERE playlist_id = ?1),
             duration_ms = (SELECT coalesce(sum(duration_ms), 0) FROM playlist_entries
                            WHERE playlist_id = ?1),
             updated_at = ?2
         WHERE id = ?1",
        params![id, now_ms()],
    )?;
    Ok(())
}

/// Adds entries at the end, or none if they would not all fit.
pub(crate) fn append(transaction: &Transaction, id: &str, entries: &[NewEntry]) -> Result<()> {
    let (count, last): (usize, f64) = transaction.query_row(
        "SELECT count(*), coalesce(max(position), 0) FROM playlist_entries WHERE playlist_id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    if count + entries.len() > MAX_ENTRIES {
        return Err(full());
    }
    let now = now_ms();
    let mut insert = transaction.prepare(
        "INSERT INTO playlist_entries (id, playlist_id, ref_json, track_key, mbid, position,
             origin, added_by, added_at, duration_ms, snapshot_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for (index, entry) in entries.iter().enumerate() {
        let (origin, track_key, mbid) = match &entry.media {
            MediaRef::Library {
                track_key, mbid, ..
            } => ("library", track_key, mbid),
            MediaRef::Catalog {
                track_key, mbid, ..
            } => ("catalog", track_key, mbid),
            MediaRef::Preset {
                track_key, mbid, ..
            } => ("preset", track_key, mbid),
        };
        insert.execute(params![
            uuid::Uuid::new_v4().to_string(),
            id,
            serde_json::json!(entry.media).to_string(),
            track_key,
            mbid,
            last + 1.0 + index as f64,
            origin,
            name(entry.added_by),
            now,
            entry.snapshot.duration_ms,
            serde_json::json!(entry.snapshot).to_string(),
        ])?;
    }
    drop(insert);
    refresh_totals(transaction, id)
}

fn entry_not_found() -> AppError {
    AppError::new(
        "PLAYLIST_ENTRY_NOT_FOUND",
        "That track is no longer in the playlist.",
    )
}

/// Removes the entries, or none if one of them is not in the playlist.
pub(crate) fn remove(transaction: &Transaction, id: &str, entry_ids: &[String]) -> Result<()> {
    for entry_id in entry_ids {
        let removed = transaction.execute(
            "DELETE FROM playlist_entries WHERE id = ?1 AND playlist_id = ?2",
            params![entry_id, id],
        )?;
        if removed == 0 {
            return Err(entry_not_found());
        }
    }
    refresh_totals(transaction, id)
}

/// Where an entry going to index `to` of `others` (the entries without it)
/// belongs, renumbering first if the neighbours are too close to part.
fn place(
    transaction: &Transaction,
    id: &str,
    others: &mut [(String, f64)],
    to: usize,
) -> Result<f64> {
    let gap = |others: &[(String, f64)]| match (to.checked_sub(1), others.get(to)) {
        (Some(before), Some(after)) => Some(after.1 - others[before].1),
        _ => None,
    };
    if gap(others).is_some_and(|gap| gap < MIN_GAP) {
        for (index, (entry, position)) in others.iter_mut().enumerate() {
            *position = index as f64 + 1.0;
            transaction.execute(
                "UPDATE playlist_entries SET position = ?1 WHERE id = ?2 AND playlist_id = ?3",
                params![*position, &*entry, id],
            )?;
        }
    }
    let before = to.checked_sub(1).map(|index| others[index].1);
    let after = others.get(to).map(|other| other.1);
    Ok(match (before, after) {
        (None, None) => 1.0,
        (None, Some(after)) => after - 1.0,
        (Some(before), None) => before + 1.0,
        (Some(before), Some(after)) => (before + after) / 2.0,
    })
}

/// Moves an entry to index `to` of the order it will have afterwards.
pub(crate) fn move_to(
    transaction: &Transaction,
    id: &str,
    entry_id: &str,
    to: usize,
) -> Result<()> {
    let mut statement = transaction.prepare(
        "SELECT id, position FROM playlist_entries WHERE playlist_id = ?1 ORDER BY position, id",
    )?;
    let mut others: Vec<(String, f64)> = statement
        .query_map([id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    drop(statement);
    let from = others
        .iter()
        .position(|(entry, _)| entry == entry_id)
        .ok_or_else(entry_not_found)?;
    others.remove(from);
    let to = to.min(others.len());
    let position = place(transaction, id, &mut others, to)?;
    transaction.execute(
        "UPDATE playlist_entries SET position = ?1 WHERE id = ?2 AND playlist_id = ?3",
        params![position, entry_id, id],
    )?;
    transaction.execute(
        "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
        params![id, now_ms()],
    )?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn positions(connection: &Connection, id: &str) -> Vec<(String, f64)> {
    let mut statement = connection
        .prepare("SELECT id, position FROM playlist_entries WHERE playlist_id = ?1 ORDER BY position, id")
        .unwrap();
    statement
        .query_map([id], |row| Ok((row.get(0).unwrap(), row.get(1).unwrap())))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}
