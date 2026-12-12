//! Lyrics for local tracks (SDS §6.11): synchronised lyrics embedded in the
//! file, a sidecar `.lrc`, then unsynchronised lyrics embedded in the file.
//! They are read from the file each time, so an edit to a tag or a sidecar
//! shows at once.

mod embedded;
mod lrc;

use std::io::Read;
use std::sync::Arc;

use crate::db::Database;
use crate::error::Result;
use crate::model::{Lyrics, LyricsSource};
use crate::platform::{FolderRef, LibraryFs};
use crate::player::resolve::{self, Location};

pub use lrc::Parsed;

/// A sidecar larger than this is not lyrics.
const MAX_SIDECAR: u64 = 1_024 * 1_024;

#[derive(Clone)]
pub struct LyricsReader {
    db: Database,
    fs: Arc<dyn LibraryFs>,
}

/// The path of the `.lrc` beside an audio file.
pub(crate) fn sidecar_path(rel_path: &str) -> String {
    let name_start = rel_path.rfind('/').map_or(0, |slash| slash + 1);
    match rel_path[name_start..].rfind('.') {
        Some(dot) => format!("{}.lrc", &rel_path[..name_start + dot]),
        None => format!("{rel_path}.lrc"),
    }
}

fn extension(rel_path: &str) -> String {
    rel_path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_lowercase())
        .unwrap_or_default()
}

fn from_parsed(parsed: Parsed, source: LyricsSource) -> Option<Lyrics> {
    match parsed {
        Parsed::Synced(lines) => Some(Lyrics::Synced { lines, source }),
        Parsed::Static(text) if !text.trim().is_empty() => Some(Lyrics::Static { text, source }),
        Parsed::Static(_) => None,
    }
}

impl LyricsReader {
    pub fn new(db: Database, fs: Arc<dyn LibraryFs>) -> Self {
        Self { db, fs }
    }

    fn sidecar(&self, folder: &FolderRef, rel_path: &str) -> Option<Lyrics> {
        let file = self.fs.file(folder, &sidecar_path(rel_path));
        let mut bytes = Vec::new();
        self.fs
            .open(&file)
            .ok()?
            .take(MAX_SIDECAR)
            .read_to_end(&mut bytes)
            .ok()?;
        let text = String::from_utf8_lossy(&bytes);
        from_parsed(lrc::parse(&text), LyricsSource::Sidecar)
    }

    /// The lyrics of a library track, or `Lyrics::None`.
    pub fn get(&self, track_id: &str) -> Result<Lyrics> {
        let found = self
            .db
            .read(|connection| resolve::by_ids(connection, [track_id]))?
            .remove(track_id);
        let Some(Location::File { folder, rel_path }) = found.map(|found| found.location) else {
            return Ok(Lyrics::None);
        };
        let file = self.fs.file(&folder, &rel_path);
        let embedded = match self.fs.open(&file) {
            Ok(source) => embedded::read(source, &extension(&rel_path)),
            Err(_) => embedded::Embedded::default(),
        };

        if let Some(lines) = embedded.synced {
            return Ok(Lyrics::Synced {
                lines,
                source: LyricsSource::Embedded,
            });
        }
        if let Some(lyrics) = self.sidecar(&folder, &rel_path) {
            return Ok(lyrics);
        }
        Ok(embedded
            .text
            .and_then(|text| from_parsed(Parsed::Static(text), LyricsSource::Embedded))
            .unwrap_or(Lyrics::None))
    }
}

#[cfg(test)]
mod tests;
