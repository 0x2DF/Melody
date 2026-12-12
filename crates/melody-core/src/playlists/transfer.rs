//! Playlist files: M3U8 and Melody JSON, out and in (SDS §6.7). A file is
//! untrusted, so every value read from it is bounded and checked.

use std::collections::HashMap;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::store::{self, MAX_ENTRIES, NewEntry, Snapshot};
use crate::error::{AppError, Result};
use crate::identity::track_key;
use crate::library::UNKNOWN_ARTIST;
use crate::model::{AddedBy, PlaylistFormat, PlaylistImport, PlaylistItem};
use crate::platform::PickedFile;
use crate::player::queue::MediaRef;
use crate::player::resolve::resolve_refs;
use crate::time::now_ms;

const MAX_TEXT: usize = 1_000;
const MAX_LINES: usize = 200_000;
/// Tells a Melody playlist from any other JSON.
const JSON_VERSION: u64 = 1;

/// A playlist ready to be saved.
#[derive(Debug, Clone)]
pub struct Exported {
    pub file_name: String,
    pub bytes: Vec<u8>,
    pub saved: u32,
    pub skipped: u32,
}

fn invalid() -> AppError {
    AppError::new(
        "PLAYLIST_IMPORT_INVALID",
        "That file is not a playlist Melody can read.",
    )
}

fn clean(text: &str) -> String {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect();
    text.trim().to_owned()
}

fn file_name(name: &str, extension: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let safe = safe.trim().trim_matches('.');
    format!(
        "{}.{extension}",
        if safe.is_empty() { "playlist" } else { safe }
    )
}

// Out

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsonEntry {
    #[serde(rename = "ref")]
    reference: Value,
    title: String,
    artist: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
    #[serde(default)]
    added_by: Option<AddedBy>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct JsonPlaylist {
    melody_playlist: u64,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default)]
    exported_at: i64,
    entries: Vec<JsonEntry>,
}

/// The absolute path of each of these tracks' files.
fn paths(connection: &Connection, ids: &[&str]) -> Result<HashMap<String, String>> {
    let mut statement = connection.prepare(
        "SELECT t.id, f.canonical_path FROM json_each(?1) wanted
             JOIN tracks t ON t.id = wanted.value JOIN files f ON f.id = t.file_id",
    )?;
    let rows = statement.query_map([json!(ids).to_string()], |row| {
        Ok((row.get(0)?, row.get(1)?))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn m3u8(name: &str, items: &[PlaylistItem], paths: &HashMap<String, String>) -> (String, u32) {
    let mut text = format!("#EXTM3U\n#PLAYLIST:{}\n", clean(name));
    let mut saved = 0;
    for item in items {
        // Without a file there is nothing to name, so the entry cannot be kept.
        let Some(path) = paths.get(&item.track.id) else {
            continue;
        };
        let seconds = item.track.duration_ms.map_or(-1, |ms| (ms / 1000) as i64);
        text.push_str(&format!(
            "#EXTINF:{seconds},{} - {}\n{path}\n",
            clean(&item.track.artist),
            clean(&item.track.title)
        ));
        saved += 1;
    }
    (text, saved)
}

pub(crate) fn export(
    connection: &Connection,
    id: &str,
    format: PlaylistFormat,
) -> Result<Exported> {
    let detail = store::detail(connection, id)?;
    let name = detail.playlist.name.clone();
    let total = detail.items.len() as u32;
    match format {
        PlaylistFormat::M3u8 => {
            let ids: Vec<&str> = detail
                .items
                .iter()
                .map(|item| item.track.id.as_str())
                .collect();
            let paths = paths(connection, &ids)?;
            let (text, saved) = m3u8(&name, &detail.items, &paths);
            Ok(Exported {
                file_name: file_name(&name, "m3u8"),
                bytes: text.into_bytes(),
                saved,
                skipped: total - saved,
            })
        }
        PlaylistFormat::Json => {
            let entries = detail
                .items
                .iter()
                .map(|item| JsonEntry {
                    reference: json!(MediaRef::of(&item.track)),
                    title: item.track.title.clone(),
                    artist: item.track.artist.clone(),
                    album: item.track.album.clone(),
                    duration_ms: item.track.duration_ms,
                    added_by: Some(item.added_by),
                })
                .collect();
            let playlist = JsonPlaylist {
                melody_playlist: JSON_VERSION,
                name: name.clone(),
                description: detail.playlist.description.clone(),
                exported_at: now_ms(),
                entries,
            };
            let bytes = serde_json::to_vec_pretty(&playlist).map_err(|_| {
                AppError::new(
                    "PLAYLIST_EXPORT_FAILED",
                    "The playlist could not be written.",
                )
            })?;
            Ok(Exported {
                file_name: file_name(&name, "json"),
                bytes,
                saved: total,
                skipped: 0,
            })
        }
    }
}

// In

/// An entry read from a file, before it is matched with the library.
struct Candidate {
    title: String,
    artist: String,
    album: Option<String>,
    duration_ms: Option<u64>,
    /// A file named by path that the library holds.
    file_id: Option<String>,
    /// A source and the track's id within it.
    item: Option<(String, String)>,
    /// That source is a preset one.
    preset: bool,
    track_key: Option<String>,
    mbid: Option<String>,
    added_by: AddedBy,
}

struct Parsed {
    name: Option<String>,
    description: Option<String>,
    candidates: Vec<Candidate>,
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        if bytes[index] == b'%'
            && let (Some(high), Some(low)) = (
                bytes.get(index + 1).and_then(|b| hex(*b)),
                bytes.get(index + 2).and_then(|b| hex(*b)),
            )
        {
            out.push((high * 16 + low) as u8);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// A path as the library writes them: `/`-separated, with no `.` or `..`, and
/// an upper-case drive letter. Relative paths are read against `dir`. `None`
/// for a URL, or a relative path with nothing to read it against.
fn normalise_path(raw: &str, dir: Option<&str>) -> Option<String> {
    let raw = raw.trim();
    let decoded;
    let raw = if let Some(rest) = raw.strip_prefix("file://") {
        decoded = percent_decode(rest);
        // `file:///C:/x` is the path `C:/x`.
        let path = decoded.as_str();
        if path.starts_with('/') && is_drive(&path[1..]) {
            &path[1..]
        } else {
            path
        }
    } else if raw.contains("://") {
        return None;
    } else {
        raw
    };
    let mut path = raw.replace('\\', "/");
    if !(path.starts_with('/') || is_drive(&path)) {
        let dir = dir?.replace('\\', "/");
        path = format!("{}/{path}", dir.trim_end_matches('/'));
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let leading = if path.starts_with("//") {
        "//"
    } else if path.starts_with('/') {
        "/"
    } else {
        ""
    };
    let mut path = format!("{leading}{}", parts.join("/"));
    if is_drive(&path) {
        path[..1].make_ascii_uppercase();
    }
    Some(path)
}

fn stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    clean(&percent_decode(name))
}

fn text_of(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        // Plain `.m3u` files are often in a legacy code page: read bytes as Latin-1.
        Err(_) => bytes.iter().map(|byte| *byte as char).collect(),
    }
}

fn parse_m3u(text: &str, dir: Option<&str>, connection: &Connection) -> Result<Parsed> {
    let mut parsed = Parsed {
        name: None,
        description: None,
        candidates: Vec::new(),
    };
    // What the last `#EXTINF` said, for the line after it.
    let mut info: Option<(Option<u64>, String, String)> = None;
    for (index, line) in text.lines().enumerate() {
        if index >= MAX_LINES {
            return Err(invalid());
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(extinf) = line.strip_prefix("#EXTINF:") {
            let (length, label) = extinf.split_once(',').unwrap_or((extinf, ""));
            let seconds = length
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<i64>().ok());
            let duration = seconds.filter(|s| *s > 0).map(|s| s as u64 * 1000);
            let (artist, title) = label.split_once(" - ").unwrap_or(("", label));
            info = Some((duration, clean(artist), clean(title)));
        } else if let Some(name) = line.strip_prefix("#PLAYLIST:") {
            parsed.name = Some(clean(name)).filter(|name| !name.is_empty());
        } else if line.starts_with('#') {
            continue;
        } else {
            if parsed.candidates.len() >= MAX_ENTRIES {
                return Err(store::full());
            }
            let (duration_ms, artist, title) = info.take().unwrap_or_default();
            let file_id = normalise_path(line, dir)
                .map(|path| file_at(connection, &path))
                .transpose()?
                .flatten();
            let title = if title.is_empty() { stem(line) } else { title };
            let artist = if artist.is_empty() {
                UNKNOWN_ARTIST.to_owned()
            } else {
                artist
            };
            parsed.candidates.push(Candidate {
                item: None,
                preset: false,
                track_key: Some(track_key(&artist, &title)),
                title,
                artist,
                album: None,
                duration_ms,
                file_id,
                mbid: None,
                added_by: AddedBy::User,
            });
        }
    }
    Ok(parsed)
}

/// The track in the library whose file is at this path.
fn file_at(connection: &Connection, path: &str) -> Result<Option<String>> {
    Ok(connection
        .query_row(
            "SELECT t.id FROM files f JOIN tracks t ON t.file_id = f.id
             WHERE f.canonical_path = ?1",
            params![path],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            error => Err(error),
        })?)
}

fn text_field(value: &Value, key: &str) -> Option<String> {
    Some(clean(value.get(key)?.as_str()?)).filter(|text| !text.is_empty())
}

fn parse_json(text: &str) -> Result<Parsed> {
    let playlist: JsonPlaylist = serde_json::from_str(text).map_err(|_| invalid())?;
    if playlist.melody_playlist != JSON_VERSION {
        return Err(invalid());
    }
    if playlist.entries.len() > MAX_ENTRIES {
        return Err(store::full());
    }
    let candidates = playlist
        .entries
        .into_iter()
        .map(|entry| {
            let title = clean(&entry.title);
            let artist = Some(clean(&entry.artist))
                .filter(|artist| !artist.is_empty())
                .unwrap_or_else(|| UNKNOWN_ARTIST.to_owned());
            // An entry with no usable reference is found by what it is called.
            let origin = entry.reference.get("origin").and_then(Value::as_str);
            let library = origin == Some("library");
            let item = text_field(&entry.reference, "sourceId")
                .zip(text_field(&entry.reference, "itemId"))
                .filter(|_| matches!(origin, Some("catalog" | "preset")));
            let key = text_field(&entry.reference, "trackKey")
                .filter(|_| library || item.is_some())
                .unwrap_or_else(|| track_key(&artist, &title));
            Candidate {
                item,
                preset: origin == Some("preset"),
                file_id: text_field(&entry.reference, "fileId").filter(|_| library),
                track_key: Some(key),
                mbid: text_field(&entry.reference, "mbid").map(|mbid| mbid.to_lowercase()),
                album: entry
                    .album
                    .as_deref()
                    .map(clean)
                    .filter(|album| !album.is_empty()),
                duration_ms: entry.duration_ms,
                title,
                artist,
                added_by: entry.added_by.unwrap_or(AddedBy::User),
            }
        })
        .collect();
    Ok(Parsed {
        name: Some(clean(&playlist.name)).filter(|name| !name.is_empty()),
        description: playlist
            .description
            .as_deref()
            .map(clean)
            .filter(|text| !text.is_empty()),
        candidates,
    })
}

pub(crate) fn import(connection: &mut Connection, file: &PickedFile) -> Result<PlaylistImport> {
    let text = text_of(&file.bytes);
    let lower = file.name.to_lowercase();
    let is_json = lower.ends_with(".json") || text.trim_start().starts_with('{');
    let parsed = if is_json {
        parse_json(&text)?
    } else {
        parse_m3u(&text, file.dir.as_deref(), connection)?
    };
    if parsed.candidates.is_empty() {
        return Err(AppError::new(
            "PLAYLIST_IMPORT_EMPTY",
            "That file lists no tracks.",
        ));
    }

    // Where each entry's file is now, by the rules of SDS §6.2.
    let refs: Vec<MediaRef> = parsed
        .candidates
        .iter()
        .map(|candidate| {
            let track_key = candidate.track_key.clone().unwrap_or_default();
            let mbid = candidate.mbid.clone();
            let duration_ms = candidate.duration_ms;
            match candidate.item.clone() {
                Some((source_id, item_id)) if candidate.preset => MediaRef::Preset {
                    source_id,
                    item_id,
                    track_key,
                    mbid,
                    duration_ms,
                },
                Some((source_id, item_id)) => MediaRef::Catalog {
                    source_id,
                    item_id,
                    track_key,
                    mbid,
                    duration_ms,
                },
                None => MediaRef::Library {
                    file_id: candidate
                        .file_id
                        .clone()
                        .unwrap_or_else(|| format!("import:{}", uuid::Uuid::new_v4())),
                    track_key,
                    mbid,
                    duration_ms,
                },
            }
        })
        .collect();
    let found = resolve_refs(connection, &refs.iter().collect::<Vec<_>>())?;
    let mut unavailable = 0;
    let entries: Vec<NewEntry> = parsed
        .candidates
        .iter()
        .zip(refs)
        .zip(found)
        .map(|((candidate, media), found)| match found {
            Some(found) => NewEntry::from_track(&found.track, candidate.added_by),
            None => {
                unavailable += 1;
                NewEntry {
                    media,
                    snapshot: Snapshot {
                        title: candidate.title.clone(),
                        artist: candidate.artist.clone(),
                        album: candidate.album.clone(),
                        duration_ms: candidate.duration_ms,
                    },
                    added_by: candidate.added_by,
                }
            }
        })
        .collect();

    let name = parsed
        .name
        .or_else(|| Some(stem(&file.name)).filter(|name| !name.is_empty()))
        .unwrap_or_else(|| "Imported playlist".into());
    let transaction = connection.transaction()?;
    let playlist = store::insert(&transaction, &name, parsed.description.as_deref())?;
    store::append(&transaction, &playlist.id, &entries)?;
    transaction.commit()?;
    Ok(PlaylistImport {
        playlist: store::row_of(connection, &playlist.id)?,
        imported: entries.len() as u32,
        unavailable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::durations_match;

    #[test]
    fn paths_are_brought_to_the_librarys_form() {
        let n = |raw: &str, dir: Option<&str>| normalise_path(raw, dir);
        assert_eq!(
            n("c:\\Music\\a.mp3", None).as_deref(),
            Some("C:/Music/a.mp3")
        );
        assert_eq!(n("/home/me/a.mp3", None).as_deref(), Some("/home/me/a.mp3"));
        assert_eq!(
            n("file:///C:/My%20Music/a%23.mp3", None).as_deref(),
            Some("C:/My Music/a#.mp3")
        );
        assert_eq!(
            n("../b/./a.mp3", Some("C:\\Music\\x")).as_deref(),
            Some("C:/Music/b/a.mp3")
        );
        assert_eq!(n("a.mp3", None), None);
        assert_eq!(n("https://example.com/a.mp3", None), None);
        assert_eq!(
            n("//nas/share/a.mp3", None).as_deref(),
            Some("//nas/share/a.mp3")
        );
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("a/b:c", "m3u8"), "a_b_c.m3u8");
        assert_eq!(file_name("  ..  ", "json"), "playlist.json");
    }

    #[test]
    fn legacy_encodings_are_read_as_latin_1() {
        assert_eq!(text_of(b"caf\xe9"), "café");
        assert_eq!(text_of("\u{feff}ok".as_bytes()), "ok");
    }

    #[test]
    fn matching_durations_use_the_library_tolerance() {
        assert!(durations_match(Some(100_000), Some(102_000)));
        assert!(!durations_match(Some(100_000), Some(110_000)));
    }
}
