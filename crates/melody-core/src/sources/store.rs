//! Sources in SQLite, and the mirroring of their tracks into the index.

use rusqlite::{Connection, OptionalExtension, Row, params};

use super::remote::{Listing, RemoteTrack};
use crate::db::Database;
use crate::error::{AppError, Result};
use crate::identity;
use crate::library::UNKNOWN_ALBUM;
use crate::model::{Source, SourceKind, SourceStatus};
use crate::time::now_ms;

const BATCH: usize = 500;

/// A source as stored.
#[derive(Debug, Clone)]
pub(crate) struct Stored {
    pub id: String,
    pub kind: SourceKind,
    pub url: String,
    /// Whether the name follows the source's own.
    pub auto_name: bool,
    pub sync_token: Option<String>,
    pub track_count: u32,
    /// A preset's public settings, as the backend holds them.
    pub config: serde_json::Value,
}

pub(crate) fn not_found() -> AppError {
    AppError::new("SRC_NOT_FOUND", "That source no longer exists.")
}

fn name<T: serde::Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

fn kind(row: &Row, index: usize) -> rusqlite::Result<SourceKind> {
    let text: String = row.get(index)?;
    Ok(serde_json::from_value(text.into()).unwrap_or(SourceKind::Manifest))
}

const COLUMNS: &str = "s.id, s.kind, s.name, s.url, s.is_preset, s.enabled, s.status, s.message,
    s.last_refreshed_at,
    (SELECT count(*) FROM tracks t WHERE t.source_id = s.id)";

fn source(row: &Row) -> rusqlite::Result<Source> {
    let status: String = row.get(6)?;
    Ok(Source {
        id: row.get(0)?,
        kind: kind(row, 1)?,
        name: row.get(2)?,
        url: row.get(3)?,
        is_preset: row.get(4)?,
        enabled: row.get(5)?,
        status: serde_json::from_value(status.into()).unwrap_or(SourceStatus::Unreachable),
        message: row.get(7)?,
        track_count: row.get(9)?,
        last_refreshed_at: row.get(8)?,
    })
}

/// The sources the user added.
pub(crate) fn list(connection: &Connection) -> Result<Vec<Source>> {
    let mut statement = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM sources s WHERE NOT s.is_preset
         ORDER BY s.name COLLATE NOCASE, s.id"
    ))?;
    let rows = statement.query_map([], source)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn get(connection: &Connection, id: &str) -> Result<Source> {
    connection
        .query_row(
            &format!("SELECT {COLUMNS} FROM sources s WHERE s.id = ?1"),
            [id],
            source,
        )
        .optional()?
        .ok_or_else(not_found)
}

pub(crate) fn stored(connection: &Connection, id: &str) -> Result<Stored> {
    connection
        .query_row(
            "SELECT id, kind, url, config_json, sync_token,
                    (SELECT count(*) FROM tracks t WHERE t.source_id = s.id)
             FROM sources s WHERE id = ?1",
            [id],
            |row| {
                let config: String = row.get(3)?;
                let config: serde_json::Value = serde_json::from_str(&config).unwrap_or_default();
                Ok(Stored {
                    id: row.get(0)?,
                    kind: kind(row, 1)?,
                    url: row.get(2)?,
                    auto_name: config["autoName"] == true,
                    sync_token: row.get(4)?,
                    track_count: row.get(5)?,
                    config,
                })
            },
        )
        .optional()?
        .ok_or_else(not_found)
}

pub(crate) fn insert(
    db: &Database,
    id: &str,
    kind: SourceKind,
    display: &str,
    url: &str,
    auto_name: bool,
) -> Result<()> {
    let (id, kind, display, url) = (
        id.to_owned(),
        name(kind),
        display.to_owned(),
        url.to_owned(),
    );
    let config = serde_json::json!({ "autoName": auto_name }).to_string();
    db.write(move |connection| {
        connection.execute(
            "INSERT INTO sources (id, kind, name, url, config_json) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, kind, display, url, config],
        )?;
        Ok(())
    })
}

/// Changes the name or address. A change of address or sign-in starts the next
/// refresh afresh.
pub(crate) fn update(
    db: &Database,
    id: &str,
    display: Option<String>,
    url: Option<String>,
    reset: bool,
) -> Result<()> {
    let id = id.to_owned();
    db.write(move |connection| {
        connection.execute(
            "UPDATE sources SET name = coalesce(?2, name), url = coalesce(?3, url),
                 config_json = CASE WHEN ?2 IS NULL THEN config_json ELSE '{}' END,
                 sync_token = CASE WHEN ?4 THEN NULL ELSE sync_token END
             WHERE id = ?1",
            params![id, display, url, reset],
        )?;
        Ok(())
    })
}

pub(crate) fn delete(db: &Database, id: &str) -> Result<()> {
    let id = id.to_owned();
    db.write(move |connection| {
        connection.execute("DELETE FROM sources WHERE id = ?1", [&id])?;
        connection.execute(
            "DELETE FROM artwork WHERE NOT EXISTS
                 (SELECT 1 FROM tracks WHERE tracks.artwork_id = artwork.id)",
            [],
        )?;
        Ok(())
    })
}

/// Records how reaching the source went. `true` when that changed its status.
pub(crate) fn set_status(
    db: &Database,
    id: &str,
    status: SourceStatus,
    message: Option<String>,
) -> Result<bool> {
    let (id, status) = (id.to_owned(), name(status));
    db.write(move |connection| {
        let changed = connection.execute(
            "UPDATE sources SET status = ?2, message = ?3 WHERE id = ?1 AND status <> ?2",
            params![id, status, message],
        )? > 0;
        connection.execute(
            "UPDATE sources SET message = ?2 WHERE id = ?1",
            params![id, message],
        )?;
        Ok(changed)
    })
}

/// Adds or updates a track of a source, and returns its id. `origin` is
/// `catalog` or `preset`.
pub(super) fn upsert(
    connection: &Connection,
    source_id: &str,
    origin: &str,
    track: &RemoteTrack,
    stamp: i64,
) -> Result<String> {
    let id = identity::source_track_id(source_id, &track.item_id);
    let album = track.album.as_deref().unwrap_or(UNKNOWN_ALBUM);
    // The Artists view and album identity follow the album artist.
    let listed = track
        .album_artist
        .as_deref()
        .unwrap_or_else(|| identity::primary_artist(&track.artist));
    connection
        .prepare_cached(
            "INSERT INTO tracks (id, origin, source_id, item_id, title, artist, album,
                 album_artist, listed_artist, album_id, artist_id, title_fold, artist_fold,
                 album_fold, track_no, disc_no, year, genres_json, genre, duration_ms, mbid,
                 track_key, codec, bitrate_kbps)
             VALUES (?1, ?23, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                 ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?24, ?25)
             ON CONFLICT (id) DO UPDATE SET
                 title = ?4, artist = ?5, album = ?6, album_artist = ?7, listed_artist = ?8,
                 album_id = ?9, artist_id = ?10, title_fold = ?11, artist_fold = ?12,
                 album_fold = ?13, track_no = ?14, disc_no = ?15, year = ?16,
                 genres_json = ?17, genre = ?18, duration_ms = ?19, mbid = ?20,
                 track_key = ?21, codec = ?24, bitrate_kbps = ?25,
                 -- A new cover is fetched again.
                 artwork_id = CASE WHEN
                     (SELECT artwork_url FROM source_tracks WHERE track_id = ?1) IS ?22
                     THEN artwork_id END",
        )?
        .execute(params![
            id,
            source_id,
            track.item_id,
            track.title,
            track.artist,
            album,
            track.album_artist,
            listed,
            identity::album_id(listed, album),
            identity::artist_id(listed),
            identity::fold(&track.title),
            identity::fold(&track.artist),
            identity::fold(album),
            track.track_no,
            track.disc_no,
            track.year,
            serde_json::Value::from(track.genres.clone()).to_string(),
            track.genres.join(" "),
            track.duration_ms,
            track.mbid,
            identity::track_key(&track.artist, &track.title),
            track.artwork_url,
            origin,
            track.extension.as_deref().and_then(super::remote::codec),
            track.bitrate_kbps,
        ])?;
    connection
        .prepare_cached(
            "INSERT INTO source_tracks (track_id, source_id, item_id, first_seen_at,
                 last_seen_at, stream_url, artwork_url, lyrics_url, extension)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (track_id) DO UPDATE SET last_seen_at = ?4, missing = 0,
                 stream_url = ?5, artwork_url = ?6, lyrics_url = ?7, extension = ?8",
        )?
        .execute(params![
            id,
            source_id,
            track.item_id,
            stamp,
            track.stream_url,
            track.artwork_url,
            track.lyrics_url,
            track.extension,
        ])?;
    Ok(id)
}

/// Mirrors what a refresh found into the index.
pub(crate) fn apply(db: &Database, source: &Stored, listing: Listing) -> Result<()> {
    let stamp = now_ms();
    let complete = listing.complete;
    let message = listing.problems.summary();
    let token = listing.token;
    let display = listing.name.filter(|_| source.auto_name);
    let id = source.id.clone();

    let mut tracks = listing.tracks;
    // In batches, so other writes are not kept waiting.
    while !tracks.is_empty() {
        let rest = tracks.split_off(tracks.len().min(BATCH));
        let (batch, source_id) = (std::mem::replace(&mut tracks, rest), id.clone());
        db.write(move |connection| {
            let transaction = connection.transaction()?;
            // Removed while the refresh ran.
            if get(&transaction, &source_id).is_ok() {
                for track in &batch {
                    upsert(&transaction, &source_id, "catalog", track, stamp)?;
                }
            }
            transaction.commit()?;
            Ok(())
        })?;
    }

    db.write(move |connection| {
        let transaction = connection.transaction()?;
        if complete {
            // What is no longer listed goes, unless a copy of it is cached.
            transaction.execute(
                "UPDATE source_tracks SET missing = 1
                 WHERE source_id = ?1 AND last_seen_at <> ?2",
                params![id, stamp],
            )?;
            transaction.execute(
                "DELETE FROM tracks WHERE id IN (
                     SELECT track_id FROM source_tracks WHERE source_id = ?1 AND missing)
                 AND NOT EXISTS (SELECT 1 FROM offline_cache c
                                 WHERE c.ref_key = tracks.id AND c.complete)",
                [&id],
            )?;
        }
        transaction.execute(
            "UPDATE sources SET status = 'online', message = ?2,
                 sync_token = coalesce(?3, sync_token), last_refreshed_at = ?4,
                 name = coalesce(?5, name)
             WHERE id = ?1",
            params![id, message, token, stamp, display],
        )?;
        transaction.commit()?;
        Ok(())
    })
}

/// Records a refresh that found nothing new.
pub(crate) fn unchanged(db: &Database, id: &str, token: Option<String>) -> Result<()> {
    let id = id.to_owned();
    db.write(move |connection| {
        connection.execute(
            "UPDATE sources SET status = 'online', last_refreshed_at = ?2,
                 sync_token = coalesce(?3, sync_token)
             WHERE id = ?1",
            params![id, now_ms(), token],
        )?;
        Ok(())
    })
}

/// One cover to fetch for the tracks of each album that has none yet, among
/// `only` when given.
pub(crate) fn missing_artwork(
    db: &Database,
    source_id: &str,
    only: Option<&[String]>,
) -> Result<Vec<(String, String)>> {
    let only = only.map(|ids| serde_json::json!(ids).to_string());
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT t.album_id, min(st.artwork_url) FROM tracks t
                 JOIN source_tracks st ON st.track_id = t.id
             WHERE t.source_id = ?1 AND t.artwork_id IS NULL AND st.artwork_url IS NOT NULL
                 AND (?2 IS NULL OR t.id IN (SELECT value FROM json_each(?2)))
             GROUP BY t.album_id",
        )?;
        let rows = statement.query_map(params![source_id, only], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })
}
