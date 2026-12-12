//! Writing a Melody manifest for a folder of the library (SDS §6.4). Audio is
//! never read, copied or moved: the manifest comes from the index.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use url::Url;

use super::manifest::VERSION;
use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::identity::sha1_hex;
use crate::library::artwork;
use crate::lyrics::sidecar_path;
use crate::model::{ManifestProgress, ManifestSummary};
use crate::platform::{FolderRef, LibraryFs};

pub(crate) const FILE_NAME: &str = "melody-manifest.json";
/// Above this many tracks the manifest is split into parts.
const PART_TRACKS: usize = 20_000;
const ARTWORK_DIR: &str = ".melody/art";
const PROGRESS_EVERY: usize = 500;
const ARTWORK_SIZE: u32 = artwork::SIZES[2];

/// What the user chose.
#[derive(Debug, Clone)]
pub struct ManifestRequest {
    /// The scan folder, and the folder inside it, separated by `/`; empty for
    /// all of it.
    pub folder_id: String,
    pub path: String,
    pub out_dir: FolderRef,
    /// Where `folder` will be served from. Without it, addresses are relative
    /// to the manifest.
    pub base_url: Option<String>,
    pub artwork: bool,
}

#[derive(Clone)]
pub struct ManifestGenerator {
    db: Database,
    events: EventBus,
    fs: Arc<dyn LibraryFs>,
    artwork_dir: PathBuf,
}

struct Indexed {
    canonical: String,
    size: u64,
    folder_ref: String,
    rel_path: String,
    title: String,
    artist: String,
    album: Option<String>,
    album_artist: Option<String>,
    track_no: Option<u32>,
    disc_no: Option<u32>,
    year: Option<u32>,
    genres: String,
    duration_ms: Option<u64>,
    mbid: Option<String>,
    artwork_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    url: String,
    title: String,
    artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    album: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    album_artist: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    track_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    disc_number: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    year: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    genres: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mbid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    artwork: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lyrics: Option<String>,
    size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    mime: Option<&'static str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Root<'a> {
    melody_manifest: u32,
    name: &'a str,
    generated_at: String,
    generator: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    parts: Vec<String>,
    tracks: &'a [Entry],
}

#[derive(Serialize)]
struct Part<'a> {
    tracks: &'a [Entry],
}

fn invalid(message: &str) -> AppError {
    AppError::new("SRC_MANIFEST_REQUEST", message)
}

fn write_failed(error: std::io::Error) -> AppError {
    tracing::warn!(error = %error, "could not write the manifest");
    AppError::new(
        "SRC_MANIFEST_WRITE",
        "The manifest could not be written there.",
    )
}

/// Percent-encodes each segment, so that `#`, `?`, `%` and `:` are names.
fn encode(path: &str) -> String {
    let mut encoded = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// The path from one folder to a file, both canonical. `None` when they share
/// no root, as on two drives or two network shares.
fn relative(from_dir: &str, to: &str) -> Option<String> {
    let from: Vec<&str> = from_dir.split('/').collect();
    let to: Vec<&str> = to.split('/').collect();
    let common = from
        .iter()
        .zip(&to)
        .take_while(|(from, to)| from == to)
        .count();
    let root = if from_dir.starts_with("//") { 4 } else { 1 };
    if common < root {
        return None;
    }
    let mut steps = vec![".."; from.len() - common];
    steps.extend(&to[common..]);
    Some(steps.join("/"))
}

fn base_url(text: &str) -> Result<Url> {
    let mut url = Url::parse(text.trim())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .filter(|url| url.username().is_empty() && url.password().is_none())
        .ok_or_else(|| invalid("The base address must be an http or https address."))?;
    url.set_query(None);
    url.set_fragment(None);
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Ok(url)
}

fn mime(rel_path: &str) -> Option<&'static str> {
    let extension = rel_path.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match extension.as_str() {
        "mp3" => "audio/mpeg",
        "flac" => "audio/flac",
        "m4a" | "mp4" | "aac" => "audio/mp4",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "wav" => "audio/wav",
        _ => return None,
    })
}

/// Written aside and renamed, so a server never hands out half a file.
fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let json = serde_json::to_vec(value)
        .map_err(|_| invalid("The manifest could not be put together."))?;
    let partial = path.with_extension("json.part");
    std::fs::write(&partial, json).map_err(write_failed)?;
    std::fs::rename(&partial, path).map_err(write_failed)
}

impl ManifestGenerator {
    pub fn new(
        db: Database,
        events: EventBus,
        fs: Arc<dyn LibraryFs>,
        artwork_dir: PathBuf,
    ) -> Self {
        Self {
            db,
            events,
            fs,
            artwork_dir,
        }
    }

    pub fn generate(&self, request: &ManifestRequest) -> Result<ManifestSummary> {
        self.split(request, PART_TRACKS)
    }

    pub(crate) fn split(
        &self,
        request: &ManifestRequest,
        part_tracks: usize,
    ) -> Result<ManifestSummary> {
        let base = request
            .base_url
            .as_deref()
            .filter(|text| !text.trim().is_empty())
            .map(base_url)
            .transpose()?;
        let folder = self.folder(&request.folder_id, &request.path)?;
        let out = self.fs.canonical(&request.out_dir)?;
        let tracks = self.indexed(&folder)?;
        if tracks.is_empty() {
            return Err(invalid("That folder has no tracks in your library."));
        }

        let out_dir = PathBuf::from(&out);
        let total = tracks.len();
        let mut entries = Vec::with_capacity(total);
        for (index, track) in tracks.into_iter().enumerate() {
            entries.push(self.entry(track, &folder, &out, base.as_ref(), request.artwork)?);
            let processed = index + 1;
            if processed % PROGRESS_EVERY == 0 || processed == total {
                self.events
                    .emit(CoreEvent::ManifestProgress(ManifestProgress {
                        processed: processed as u32,
                        total: total as u32,
                    }));
            }
        }

        let mut chunks = entries.chunks(part_tracks);
        let first = chunks.next().unwrap_or_default();
        let mut parts = Vec::new();
        for (index, tracks) in chunks.enumerate() {
            let name = format!("melody-manifest.part-{}.json", index + 2);
            write_json(&out_dir.join(&name), &Part { tracks })?;
            parts.push(name);
        }
        let summary = ManifestSummary {
            tracks: total as u32,
            parts: parts.len() as u32 + 1,
        };
        let name = match folder.rsplit('/').next() {
            Some(name) if !name.is_empty() => name,
            _ => "Music",
        };
        let generated_at =
            self.db.read(|connection| {
                Ok(connection.query_row(
                    "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now')",
                    [],
                    |row| row.get(0),
                )?)
            })?;
        // Last, so the parts it names are already there.
        write_json(
            &out_dir.join(FILE_NAME),
            &Root {
                melody_manifest: VERSION,
                name,
                generated_at,
                generator: concat!("Melody ", env!("CARGO_PKG_VERSION")),
                parts,
                tracks: first,
            },
        )?;
        Ok(summary)
    }

    /// The identity of a folder of the library.
    fn folder(&self, folder_id: &str, path: &str) -> Result<String> {
        let id = folder_id.to_owned();
        let root: Option<String> = self.db.read(move |connection| {
            Ok(connection
                .query_row(
                    "SELECT canonical_path FROM scan_folders WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .optional()?)
        })?;
        let root =
            root.ok_or_else(|| AppError::new("LIB_FOLDER_NOT_FOUND", "That folder was removed."))?;
        let path = path.trim_matches('/');
        if path.is_empty() {
            return Ok(root);
        }
        if path.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return Err(invalid("That is not a folder of your library."));
        }
        Ok(format!("{root}/{path}"))
    }

    /// The library's tracks under a canonical folder, in path order.
    fn indexed(&self, folder: &str) -> Result<Vec<Indexed>> {
        self.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT f.canonical_path, f.size, s.folder_ref, f.rel_path, t.title, t.artist,
                        t.album, t.album_artist, t.track_no, t.disc_no, t.year, t.genres_json,
                        t.duration_ms, t.mbid, t.artwork_id
                   FROM files f
                   JOIN tracks t ON t.file_id = f.id
                   JOIN scan_folders s ON s.id = f.folder_id
                  WHERE f.status = 'present'
                    AND f.canonical_path >= ?1 || '/' AND f.canonical_path < ?1 || '0'
                  ORDER BY f.canonical_path",
            )?;
            let rows = statement.query_map(params![folder], |row| {
                Ok(Indexed {
                    canonical: row.get(0)?,
                    size: row.get::<_, i64>(1)?.max(0) as u64,
                    folder_ref: row.get(2)?,
                    rel_path: row.get(3)?,
                    title: row.get(4)?,
                    artist: row.get(5)?,
                    album: row.get(6)?,
                    album_artist: row.get(7)?,
                    track_no: row.get(8)?,
                    disc_no: row.get(9)?,
                    year: row.get(10)?,
                    genres: row.get(11)?,
                    duration_ms: row.get::<_, Option<i64>>(12)?.map(|ms| ms.max(0) as u64),
                    mbid: row.get(13)?,
                    artwork_id: row.get(14)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
    }

    fn entry(
        &self,
        track: Indexed,
        folder: &str,
        out: &str,
        base: Option<&Url>,
        with_artwork: bool,
    ) -> Result<Entry> {
        // Relative to the chosen folder: what the id and a base address use.
        let within = &track.canonical[folder.len() + 1..];
        let address =
            |canonical: &str| -> Result<String> {
                match base {
                Some(base) => base
                    .join(&format!("./{}", encode(&canonical[folder.len() + 1..])))
                    .map(String::from)
                    .map_err(|_| invalid("The base address can't hold these file names.")),
                None => relative(out, canonical).map(|path| encode(&path)).ok_or_else(|| {
                    invalid(
                        "The manifest is on another drive than the music. Save it on the same \
                         drive, or give a base address.",
                    )
                }),
            }
            };
        let root = FolderRef(track.folder_ref);
        let sidecar = self.fs.file(&root, &sidecar_path(&track.rel_path));
        let lyrics = match self.fs.stat(&sidecar) {
            Ok(_) => Some(address(&sidecar_path(&track.canonical))?),
            Err(_) => None,
        };
        Ok(Entry {
            id: sha1_hex(within.as_bytes()),
            url: address(&track.canonical)?,
            mime: mime(&track.canonical),
            artwork: track
                .artwork_id
                .filter(|_| with_artwork)
                .and_then(|id| self.copy_artwork(&id, Path::new(out))),
            lyrics,
            title: track.title,
            artist: track.artist,
            album: track.album,
            album_artist: track.album_artist,
            track_number: track.track_no,
            disc_number: track.disc_no,
            year: track.year,
            genres: serde_json::from_str(&track.genres).unwrap_or_default(),
            duration_ms: track.duration_ms,
            mbid: track.mbid,
            size: track.size,
        })
    }

    /// Puts the cover beside the manifest; the entry goes without one if that
    /// fails.
    fn copy_artwork(&self, id: &str, out: &Path) -> Option<String> {
        let dir = out.join(ARTWORK_DIR);
        let target = dir.join(format!("{id}.jpg"));
        if !target.exists() {
            let source = self.artwork_dir.join(artwork::file_name(id, ARTWORK_SIZE));
            std::fs::create_dir_all(&dir).ok()?;
            std::fs::copy(source, &target).ok()?;
        }
        Some(format!("{ARTWORK_DIR}/{id}.jpg"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_relative_to_the_manifest_and_encoded() {
        assert_eq!(relative("C:/m", "C:/m/a/b.mp3").as_deref(), Some("a/b.mp3"));
        assert_eq!(
            relative("C:/m/out", "C:/m/a.mp3").as_deref(),
            Some("../a.mp3")
        );
        assert_eq!(relative("D:/out", "C:/m/a.mp3"), None);
        assert_eq!(relative("//nas/a", "//nas/b/x.mp3"), None);
        assert_eq!(relative("/srv", "/music/a").as_deref(), Some("../music/a"));
        assert_eq!(encode("a b/#1?%:é.mp3"), "a%20b/%231%3F%25%3A%C3%A9.mp3");
    }
}
