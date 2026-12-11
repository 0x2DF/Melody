//! Turning scopes into tracks, and references back into files (SDS §6.2).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use super::queue::{Entry, MediaRef};
use crate::error::Result;
use crate::identity::durations_match;
use crate::library::queries::{self, TRACK_COLUMNS};
use crate::model::{Availability, PlayScope, Track, TrackQuery, TrackSort};
use crate::platform::FolderRef;

/// A track in the library and where its audio is.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub track: Track,
    pub folder: FolderRef,
    pub rel_path: String,
    pub replaygain_json: Option<String>,
}

/// The ids of the tracks in a scope, in the order they are shown.
pub(crate) fn expand(connection: &Connection, scope: &PlayScope) -> Result<Vec<String>> {
    let list = |query: TrackQuery| queries::track_ids(connection, &query);
    match scope {
        PlayScope::Library { query } => list(query.clone()),
        PlayScope::Album { id } => list(TrackQuery {
            album_id: Some(id.clone()),
            sort: TrackSort::Album,
            ..TrackQuery::default()
        }),
        PlayScope::Artist { id } => list(TrackQuery {
            artist_id: Some(id.clone()),
            sort: TrackSort::Album,
            ..TrackQuery::default()
        }),
        PlayScope::Folder { folder_id, path } => {
            let root: Option<String> = connection
                .query_row(
                    "SELECT canonical_path FROM scan_folders WHERE id = ?1",
                    [folder_id],
                    |row| row.get(0),
                )
                .optional()?;
            let Some(root) = root else {
                return Ok(Vec::new());
            };
            let path = path.trim_matches('/');
            let directory = if path.is_empty() {
                root
            } else {
                format!("{root}/{path}")
            };
            let (low, high) = queries::below(&directory);
            let mut statement = connection.prepare(
                "SELECT t.id FROM files f JOIN tracks t ON t.file_id = f.id
                 WHERE f.canonical_path >= ?1 AND f.canonical_path < ?2
                 ORDER BY f.canonical_path",
            )?;
            let ids = statement.query_map(params![low, high], |row| row.get(0))?;
            Ok(ids.collect::<rusqlite::Result<_>>()?)
        }
        PlayScope::Tracks { ids } => Ok(ids.clone()),
    }
}

/// The tracks with these ids that the library still holds.
pub(crate) fn by_ids<'a>(
    connection: &Connection,
    ids: impl IntoIterator<Item = &'a str>,
) -> Result<HashMap<String, Found>> {
    let ids: Vec<&str> = ids.into_iter().collect();
    let mut statement = connection.prepare(&format!(
        "SELECT {TRACK_COLUMNS}, s.folder_ref, f.rel_path, t.replaygain_json
         FROM (SELECT DISTINCT value FROM json_each(?1)) wanted
             CROSS JOIN tracks t ON t.id = wanted.value
             CROSS JOIN files f ON f.id = t.file_id
             CROSS JOIN scan_folders s ON s.id = f.folder_id"
    ))?;
    let found = statement.query_map([serde_json::json!(ids).to_string()], |row| {
        let track = queries::track(row)?;
        let after = row.as_ref().column_count() - 3;
        Ok((
            track.id.clone(),
            Found {
                track,
                folder: FolderRef(row.get(after)?),
                rel_path: row.get(after + 1)?,
                replaygain_json: row.get(after + 2)?,
            },
        ))
    })?;
    Ok(found.collect::<rusqlite::Result<_>>()?)
}

/// Another copy of a file that is gone: the same recording, then the same
/// artist and title with about the same length.
fn another(connection: &Connection, media: &MediaRef) -> Result<Option<Found>> {
    let MediaRef::Library {
        track_key,
        mbid,
        duration_ms,
        ..
    } = media;
    let candidates = |column: &str, value: &str| -> Result<Vec<(String, Option<u64>)>> {
        let mut statement = connection.prepare(&format!(
            "SELECT t.id, t.duration_ms FROM tracks t JOIN files f ON f.id = t.file_id
             WHERE t.{column} = ?1 AND f.status = 'present' ORDER BY t.pk"
        ))?;
        let rows = statement.query_map([value], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    };
    let mut id = None;
    if let Some(mbid) = mbid {
        id = candidates("mbid", mbid)?.into_iter().next().map(|c| c.0);
    }
    if id.is_none() {
        id = candidates("track_key", track_key)?
            .into_iter()
            .find(|(_, duration)| durations_match(*duration, *duration_ms))
            .map(|c| c.0);
    }
    match id {
        Some(id) => Ok(by_ids(connection, [id.as_str()])?.remove(&id)),
        None => Ok(None),
    }
}

/// Where each entry's audio is now, in the entries' order.
pub(crate) fn resolve(connection: &Connection, entries: &[Entry]) -> Result<Vec<Option<Found>>> {
    let file_id = |entry: &Entry| {
        let MediaRef::Library { file_id, .. } = &entry.media;
        file_id.clone()
    };
    let ids: Vec<String> = entries.iter().map(file_id).collect();
    let exact = by_ids(connection, ids.iter().map(String::as_str))?;
    entries
        .iter()
        .zip(&ids)
        .map(|(entry, id)| match exact.get(id) {
            Some(found) => Ok(Some(found.clone())),
            None => another(connection, &entry.media),
        })
        .collect()
}

/// The entry's track as it is now, or as it was, marked unavailable.
pub(crate) fn current_track(entry: &Entry, found: Option<Found>) -> Track {
    match found {
        Some(found) => found.track,
        None => Track {
            availability: Availability::Unavailable,
            ..entry.track.clone()
        },
    }
}
