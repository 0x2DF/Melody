//! The local library: scan folders, the index over them and search.

pub(crate) mod artwork;
pub(crate) mod queries;
mod scanner;
mod tags;
mod worker;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};

use rusqlite::params;

use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::model::{
    Album, AlbumQuery, Artist, FolderListing, Origin, ScanFolder, ScanReportEntry, ScanSummary,
    SearchResults, SearchScope, Track, TrackPage, TrackQuery,
};
use crate::platform::{FolderRef, LibraryFs};
use crate::time::now_ms;

pub use tags::AUDIO_EXTENSIONS;
pub(crate) use tags::{UNKNOWN_ALBUM, UNKNOWN_ARTIST};

#[derive(Clone)]
pub struct Library {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    events: EventBus,
    fs: Arc<dyn LibraryFs>,
    artwork_dir: PathBuf,
    /// Held while scanning.
    scanning: Mutex<()>,
    worker: Mutex<Option<Sender<worker::Message>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Library {
    pub fn new(
        db: Database,
        events: EventBus,
        fs: Arc<dyn LibraryFs>,
        artwork_dir: PathBuf,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                db,
                events,
                fs,
                artwork_dir,
                scanning: Mutex::new(()),
                worker: Mutex::new(None),
            }),
        }
    }

    /// Scans in the background now, then again whenever files change or a
    /// folder's reachability does.
    pub fn start(&self) -> Result<()> {
        let mut worker = lock(&self.inner.worker);
        if worker.is_none() {
            *worker = Some(worker::spawn(self.clone())?);
        }
        Ok(())
    }

    pub fn stop(&self) {
        if let Some(worker) = lock(&self.inner.worker).take() {
            let _ = worker.send(worker::Message::Stop);
        }
    }

    /// Asks the background worker for a scan.
    pub fn request_scan(&self) {
        if let Some(worker) = lock(&self.inner.worker).as_ref() {
            let _ = worker.send(worker::Message::Scan);
        }
    }

    /// Scans on the calling thread.
    pub fn scan(&self) -> Result<ScanSummary> {
        let _scanning = lock(&self.inner.scanning);
        scanner::scan(&scanner::Context {
            db: &self.inner.db,
            events: &self.inner.events,
            fs: self.inner.fs.as_ref(),
            artwork_dir: &self.inner.artwork_dir,
        })
        .inspect_err(|error| {
            tracing::error!(%error, "scan failed");
            // Whoever is showing progress must still see the scan end.
            self.inner
                .events
                .emit(CoreEvent::ScanFinished(ScanSummary::default()));
        })
    }

    pub fn folders(&self) -> Result<Vec<ScanFolder>> {
        self.inner.db.read(queries::folders)
    }

    /// Adds a folder the user chose and scans it.
    pub fn add_folder(&self, folder: &FolderRef) -> Result<ScanFolder> {
        let canonical = self.inner.fs.canonical(folder)?;
        let name = match canonical.rsplit('/').next() {
            Some(name) if !name.is_empty() => name.to_owned(),
            _ => canonical.clone(),
        };
        let id = uuid::Uuid::new_v4().to_string();
        let (new_id, path) = (id.clone(), folder.0.clone());
        self.inner.db.write(move |connection| {
            let added = connection.execute(
                "INSERT INTO scan_folders (id, folder_ref, canonical_path, display_name, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (canonical_path) DO NOTHING",
                params![new_id, path, canonical, name, now_ms()],
            )?;
            if added == 0 {
                return Err(AppError::new(
                    "LIB_FOLDER_EXISTS",
                    "That folder is already in your library.",
                ));
            }
            Ok(())
        })?;
        self.inner.events.emit(CoreEvent::LibraryChanged);
        self.request_scan();
        self.folders()?
            .into_iter()
            .find(|added| added.id == id)
            .ok_or_else(|| AppError::new("LIB_FOLDER_NOT_FOUND", "That folder was removed."))
    }

    /// Removes a folder and its tracks. Files that another scan folder also
    /// covers stay, keeping their ids.
    pub fn remove_folder(&self, id: &str) -> Result<()> {
        let removed = id.to_owned();
        self.inner.db.write(move |connection| {
            let transaction = connection.transaction()?;
            let others: Vec<(String, String)> = {
                let mut statement = transaction
                    .prepare("SELECT id, canonical_path FROM scan_folders WHERE id <> ?1")?;
                let rows = statement.query_map([&removed], |r| Ok((r.get(0)?, r.get(1)?)))?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            for (other, canonical) in others {
                transaction.execute(
                    "UPDATE files SET folder_id = ?2,
                         rel_path = substr(canonical_path, length(?3) + 2)
                     WHERE folder_id = ?1
                       AND canonical_path >= ?3 || '/' AND canonical_path < ?3 || '0'",
                    params![removed, other, canonical],
                )?;
            }
            transaction.execute(
                "DELETE FROM scan_report WHERE EXISTS (
                     SELECT 1 FROM scan_folders s WHERE s.id = ?1
                       AND scan_report.path >= s.canonical_path || '/'
                       AND scan_report.path < s.canonical_path || '0')",
                [&removed],
            )?;
            transaction.execute("DELETE FROM scan_folders WHERE id = ?1", [&removed])?;
            transaction.commit()?;
            Ok(())
        })?;
        // A running scan may still need the images; it tidies up when it ends.
        if let Ok(_idle) = self.inner.scanning.try_lock() {
            scanner::collect_garbage(&self.inner.db, &self.inner.artwork_dir)?;
        }
        self.inner.events.emit(CoreEvent::LibraryChanged);
        self.request_scan();
        Ok(())
    }

    pub fn scan_report(&self) -> Result<Vec<ScanReportEntry>> {
        self.inner.db.read(queries::report)
    }

    pub fn tracks(&self, query: &TrackQuery) -> Result<TrackPage> {
        self.inner
            .db
            .read(|connection| queries::tracks(connection, query))
    }

    pub fn track(&self, id: &str) -> Result<Track> {
        self.inner
            .db
            .read(|connection| queries::track_by_id(connection, id))
    }

    pub fn albums(&self, query: &AlbumQuery) -> Result<Vec<Album>> {
        self.inner
            .db
            .read(|connection| queries::albums(connection, query))
    }

    pub fn recent_albums(&self) -> Result<Vec<Album>> {
        self.inner.db.read(queries::recent_albums)
    }

    pub fn artists(&self) -> Result<Vec<Artist>> {
        self.inner.db.read(queries::artists)
    }

    pub fn folder(&self, folder_id: &str, path: &str) -> Result<FolderListing> {
        self.inner
            .db
            .read(|connection| queries::folder(connection, folder_id, path))
    }

    pub fn search(&self, query: &str, scopes: &[SearchScope]) -> Result<SearchResults> {
        let wanted = |scope, origin| {
            if scopes.contains(&scope) {
                self.inner
                    .db
                    .read(|connection| queries::search(connection, query, origin))
            } else {
                Ok(Vec::new())
            }
        };
        Ok(SearchResults {
            library: wanted(SearchScope::Library, Origin::Library)?,
            catalog: wanted(SearchScope::Catalog, Origin::Catalog)?,
            remote: Vec::new(),
        })
    }

    /// The thumbnail for an artwork id, or `None` for anything else. Only a
    /// well-formed id and size are turned into a path.
    pub fn artwork_file(&self, id: &str, size: u32) -> Option<PathBuf> {
        let valid = id.len() == 40
            && id.bytes().all(|byte| byte.is_ascii_hexdigit())
            && artwork::SIZES.contains(&size);
        valid
            .then(|| self.inner.artwork_dir.join(artwork::file_name(id, size)))
            .filter(|path: &PathBuf| Path::is_file(path))
    }
}
