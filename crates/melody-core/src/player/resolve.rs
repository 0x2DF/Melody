//! Turning scopes into tracks, and references back into files (SDS §6.2).

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};

use super::queue::{Entry, MediaRef};
use crate::error::Result;
use crate::identity::durations_match;
use crate::library::queries::{self, TRACK_COLUMNS};
use crate::model::{Availability, PlayScope, Track, TrackQuery, TrackSort};
use crate::platform::FolderRef;

/// Where a track's audio is.
#[derive(Debug, Clone)]
pub(crate) enum Location {
    File {
        folder: FolderRef,
        rel_path: String,
    },
    Source {
        source_id: String,
        stream_url: String,
        extension: Option<String>,
    },
}

/// An indexed track and where its audio is.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub track: Track,
    pub location: Location,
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
        PlayScope::Playlist { id } => Ok(crate::playlists::items(connection, id)?
            .into_iter()
            .map(|item| item.id)
            .collect()),
        PlayScope::Tracks { ids } => Ok(ids.clone()),
    }
}

/// The tracks that the keys `expand` returned stand for, each with its key. A
/// track the library no longer holds is left out, except from a playlist,
/// which keeps it as an unavailable entry.
pub(crate) fn tracks_for(
    connection: &Connection,
    scope: &PlayScope,
    keys: &[String],
) -> Result<Vec<(String, Track)>> {
    if let PlayScope::Playlist { id } = scope {
        let mut items: HashMap<String, Track> = crate::playlists::items(connection, id)?
            .into_iter()
            .map(|item| (item.id, item.track))
            .collect();
        return Ok(keys
            .iter()
            .filter_map(|key| items.remove(key).map(|track| (key.clone(), track)))
            .collect());
    }
    let found = by_ids(connection, keys.iter().map(String::as_str))?;
    Ok(keys
        .iter()
        .filter_map(|key| {
            found
                .get(key)
                .map(|found| (key.clone(), found.track.clone()))
        })
        .collect())
}

/// The tracks with these ids that the library still holds.
pub(crate) fn by_ids<'a>(
    connection: &Connection,
    ids: impl IntoIterator<Item = &'a str>,
) -> Result<HashMap<String, Found>> {
    let ids: Vec<&str> = ids.into_iter().collect();
    let mut statement = connection.prepare(&format!(
        "SELECT {TRACK_COLUMNS}, s.folder_ref, f.rel_path, st.source_id, st.stream_url,
             st.extension, t.replaygain_json
         FROM (SELECT DISTINCT value FROM json_each(?1)) wanted
             CROSS JOIN tracks t ON t.id = wanted.value
             LEFT JOIN files f ON f.id = t.file_id
             LEFT JOIN scan_folders s ON s.id = f.folder_id
             LEFT JOIN source_tracks st ON st.track_id = t.id
         WHERE s.id IS NOT NULL OR st.track_id IS NOT NULL"
    ))?;
    let found = statement.query_map([serde_json::json!(ids).to_string()], |row| {
        let track = queries::track(row)?;
        let after = row.as_ref().column_count() - 6;
        let location = match row.get::<_, Option<String>>(after)? {
            Some(folder) => Location::File {
                folder: FolderRef(folder),
                rel_path: row.get(after + 1)?,
            },
            None => Location::Source {
                source_id: row.get(after + 2)?,
                stream_url: row.get(after + 3)?,
                extension: row.get(after + 4)?,
            },
        };
        Ok((
            track.id.clone(),
            Found {
                track,
                location,
                replaygain_json: row.get(after + 5)?,
            },
        ))
    })?;
    Ok(found.collect::<rusqlite::Result<_>>()?)
}

/// Another copy of a file that is gone: the same recording, then the same
/// artist and title with about the same length.
fn another(connection: &Connection, media: &MediaRef) -> Result<Option<Found>> {
    // Only a local file can stand in for another.
    let MediaRef::Library {
        track_key,
        mbid,
        duration_ms,
        ..
    } = media
    else {
        return Ok(None);
    };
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

/// Where each reference's audio is now, in the references' order.
pub(crate) fn resolve_refs(
    connection: &Connection,
    refs: &[&MediaRef],
) -> Result<Vec<Option<Found>>> {
    let ids: Vec<String> = refs.iter().map(|media| media.track_id()).collect();
    let exact = by_ids(connection, ids.iter().map(String::as_str))?;
    refs.iter()
        .zip(&ids)
        .map(|(media, id)| match exact.get(id) {
            Some(found) => Ok(Some(found.clone())),
            None => another(connection, media),
        })
        .collect()
}

/// Where each entry's audio is now, in the entries' order.
pub(crate) fn resolve(connection: &Connection, entries: &[Entry]) -> Result<Vec<Option<Found>>> {
    let refs: Vec<&MediaRef> = entries.iter().map(|entry| &entry.media).collect();
    resolve_refs(connection, &refs)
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
