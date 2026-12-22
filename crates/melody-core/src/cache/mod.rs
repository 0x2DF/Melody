//! The offline cache (SDS §6.15): pinned and played catalog tracks kept on the
//! device, and the way the player gets a catalog track's audio.

mod store;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{self, HeaderMap, HeaderValue};
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use url::Url;

use crate::db::Database;
use crate::engine::Streamed;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::model::{CacheRef, CacheStatus};
use crate::net::{self, FetchError, Site};
use crate::platform::MediaSource;
use crate::settings::Settings;
use crate::sources::{Sources, require_access};
use crate::stream::{HttpStream, Outcome};
use store::Kept;

/// The cache's settings.
pub const LOCATION: &str = "cache.location";
pub const LIMIT: &str = "cache.limitBytes";
pub const WHILE_STREAMING: &str = "cache.whileStreaming";

const DOWNLOADS_AT_ONCE: usize = 2;
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const RETRY_EVERY: Duration = Duration::from_secs(60);

/// A catalog track's audio, ready for the engine.
pub(crate) struct Opened {
    pub reader: Box<dyn MediaSource>,
    /// Present while it is still downloading.
    pub stream: Option<Arc<dyn Streamed>>,
}

struct Inner {
    db: Database,
    events: EventBus,
    sources: Sources,
    settings: Settings,
    default_dir: PathBuf,
    /// Tracks being downloaded.
    active: Mutex<HashSet<String>>,
    /// Pinned tracks that did not fit within the limit.
    over_limit: Mutex<HashSet<String>>,
    slots: Arc<Semaphore>,
    wake: tokio::sync::Notify,
}

#[derive(Clone)]
pub struct Cache {
    inner: Arc<Inner>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Where a download is written before it is complete.
fn part(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to).or_else(|_| {
        // Across drives a file has to be copied.
        let partial = to.with_extension("moving");
        std::fs::copy(from, &partial)?;
        std::fs::rename(&partial, to)?;
        std::fs::remove_file(from)
    })
}

impl Cache {
    pub fn new(
        db: Database,
        events: EventBus,
        sources: Sources,
        settings: Settings,
        default_dir: PathBuf,
    ) -> Self {
        let cache = Self {
            inner: Arc::new(Inner {
                db,
                events,
                sources,
                settings,
                default_dir,
                active: Mutex::default(),
                over_limit: Mutex::default(),
                slots: Arc::new(Semaphore::new(DOWNLOADS_AT_ONCE)),
                wake: tokio::sync::Notify::new(),
            }),
        };
        // Left by a run that did not end cleanly.
        let _ = std::fs::remove_dir_all(cache.directory().join("stream"));
        cache
    }

    fn setting(&self, key: &str) -> Value {
        self.inner
            .settings
            .get_all()
            .ok()
            .and_then(|mut all| all.remove(key))
            .unwrap_or_default()
    }

    /// Where the files go.
    pub fn directory(&self) -> PathBuf {
        match self.setting(LOCATION).as_str() {
            Some(location) if !location.is_empty() => PathBuf::from(location).join("Melody cache"),
            _ => self.inner.default_dir.clone(),
        }
    }

    /// Zero means no limit.
    fn limit(&self) -> u64 {
        self.setting(LIMIT).as_u64().unwrap_or(0)
    }

    /// A recorded path: relative to the default folder when the file is in it,
    /// so the data folder can move.
    fn record(&self, path: &Path) -> String {
        text(path.strip_prefix(&self.inner.default_dir).unwrap_or(path))
    }

    /// The file a recorded path names.
    fn resolve(&self, recorded: &str) -> PathBuf {
        self.inner.default_dir.join(recorded)
    }

    fn file_for(&self, key: &str) -> PathBuf {
        self.directory().join("tracks").join(key)
    }

    fn changed(&self, availability: bool) {
        self.inner.events.emit(CoreEvent::CacheChanged);
        if availability {
            for event in [
                CoreEvent::LibraryChanged,
                CoreEvent::PlaylistsChanged,
                CoreEvent::QueueChanged,
            ] {
                self.inner.events.emit(event);
            }
        }
    }

    pub fn status(&self) -> Result<CacheStatus> {
        let (pinned, (used_bytes, _)) = self
            .inner
            .db
            .read(|connection| Ok((store::pins(connection)?, store::usage(connection)?)))?;
        Ok(CacheStatus {
            location: text(&self.directory()),
            limit_bytes: self.limit(),
            used_bytes,
            cache_while_streaming: self.setting(WHILE_STREAMING) == json!(true),
            pinned,
            over_limit: lock(&self.inner.over_limit).len() as u32,
        })
    }

    /// Marks tracks, albums or playlists to be available offline.
    pub fn pin(&self, refs: &[CacheRef]) -> Result<()> {
        require_access(&self.inner.db)?;
        store::add_pins(&self.inner.db, refs)?;
        self.sync_pins()?;
        self.changed(false);
        Ok(())
    }

    /// The copies stay as ordinary cache, to be evicted when room is needed.
    pub fn unpin(&self, refs: &[CacheRef]) -> Result<()> {
        store::remove_pins(&self.inner.db, refs)?;
        self.sync_pins()?;
        self.evict(0)?;
        self.changed(false);
        Ok(())
    }

    fn sync_pins(&self) -> Result<()> {
        let directory = self.directory().join("tracks");
        store::sync_pins(&self.inner.db, |key| self.record(&directory.join(key)))?;
        lock(&self.inner.over_limit).clear();
        self.inner.wake.notify_one();
        Ok(())
    }

    fn delete(&self, kept: &[Kept]) -> Result<()> {
        for found in kept {
            let path = self.resolve(&found.path);
            let _ = std::fs::remove_file(part(&path));
            let _ = std::fs::remove_file(path);
        }
        store::remove(&self.inner.db, kept.iter().map(|k| k.key.clone()).collect())
    }

    /// Deletes every copy and unpins everything.
    pub fn clear(&self) -> Result<()> {
        store::clear_pins(&self.inner.db)?;
        self.delete(&store::all(&self.inner.db, None)?)?;
        lock(&self.inner.over_limit).clear();
        self.changed(true);
        Ok(())
    }

    /// Deletes a removed source's copies.
    pub fn forget_source(&self, source_id: &str) -> Result<()> {
        self.delete(&store::all(&self.inner.db, Some(source_id))?)?;
        self.sync_pins()?;
        self.changed(true);
        Ok(())
    }

    /// Removes unpinned copies, least recently played first, until `incoming`
    /// more bytes fit. `false` when they still would not.
    fn evict(&self, incoming: u64) -> Result<bool> {
        let limit = self.limit();
        if limit == 0 {
            return Ok(true);
        }
        let (mut used, pinned) = self.inner.db.read(store::usage)?;
        if pinned.saturating_add(incoming) > limit {
            // Nothing is thrown away for something that can never fit.
            return Ok(false);
        }
        let mut evicted = Vec::new();
        for (kept, size) in store::evictable(&self.inner.db)? {
            if used.saturating_add(incoming) <= limit {
                break;
            }
            used -= size.min(used);
            evicted.push(kept);
        }
        if !evicted.is_empty() {
            self.delete(&evicted)?;
            self.changed(true);
        }
        Ok(used.saturating_add(incoming) <= limit)
    }

    /// Applies a new limit or location.
    pub fn apply_settings(&self) -> Result<()> {
        self.relocate()?;
        self.evict(0)?;
        lock(&self.inner.over_limit).clear();
        self.inner.wake.notify_one();
        self.changed(false);
        Ok(())
    }

    /// Moves the copies to where the files now go.
    fn relocate(&self) -> Result<()> {
        let directory = self.directory().join("tracks");
        let mut failed = false;
        for kept in store::all(&self.inner.db, None)? {
            let target = directory.join(&kept.key);
            let current = self.resolve(&kept.path);
            if current == target {
                continue;
            }
            if current.is_file() {
                if std::fs::create_dir_all(&directory).is_err()
                    || move_file(&current, &target).is_err()
                {
                    failed = true;
                    continue;
                }
            } else {
                // A part download starts again in the new place.
                let _ = std::fs::remove_file(part(&current));
            }
            store::set_path(&self.inner.db, &kept.key, &self.record(&target))?;
        }
        if failed {
            return Err(AppError::new(
                "CACHE_MOVE_FAILED",
                "Some cached files could not be moved. They stay where they were.",
            ));
        }
        Ok(())
    }

    /// The complete copy of a track, when there is one.
    pub(crate) fn copy_of(&self, track_id: &str) -> Result<Option<PathBuf>> {
        let path = store::complete_path(&self.inner.db, track_id)?;
        Ok(path
            .map(|path| self.resolve(&path))
            .filter(|path| path.is_file()))
    }

    /// A catalog track's audio: the cached copy, or else a download of it.
    pub(crate) fn open(&self, track_id: &str, source_id: &str, url: &str) -> Result<Opened> {
        if let Some(path) = store::complete_path(&self.inner.db, track_id)?
            && let Ok(file) = File::open(self.resolve(&path))
        {
            store::touch(&self.inner.db, track_id)?;
            return Ok(Opened {
                reader: Box::new(file),
                stream: None,
            });
        }
        let url = Url::parse(url)
            .map_err(|_| AppError::new("SRC_URL_NOT_ALLOWED", "That address is not allowed."))?;
        let sources = self.inner.sources.clone();
        let id = source_id.to_owned();
        let site = async move { sources.site(&id).await.map_err(|_| FetchError::Unreachable) };
        let outcome = Keeper {
            cache: self.clone(),
            track_id: track_id.to_owned(),
            source_id: source_id.to_owned(),
        };
        let stream = HttpStream::open(&self.directory().join("stream"), site, url, outcome)?;
        Ok(Opened {
            stream: Some(stream.control()),
            reader: Box::new(stream),
        })
    }

    /// Keeps a track that was streamed to its end, if that is wanted and fits.
    fn keep(&self, track_id: &str, source_id: &str, downloaded: &Path) -> Result<()> {
        if self.setting(WHILE_STREAMING) != json!(true) {
            return Ok(());
        }
        let size = std::fs::metadata(downloaded)?.len();
        if store::complete_path(&self.inner.db, track_id)?.is_some() || !self.evict(size)? {
            return Ok(());
        }
        let target = self.file_for(track_id);
        std::fs::create_dir_all(self.directory().join("tracks"))?;
        // The player still has the file open, which a rename does not disturb.
        move_file(downloaded, &target)?;
        let recorded = self.record(&target);
        store::finished(&self.inner.db, track_id, source_id, &recorded, size)?;
        self.changed(true);
        Ok(())
    }

    /// Fetches what is pinned, keeping it so as playlists and libraries change.
    pub async fn run(self) {
        let mut events = self.inner.events.subscribe();
        let watched = self.clone();
        tokio::spawn(async move {
            while let Ok(event) = events.recv().await {
                if matches!(
                    event,
                    CoreEvent::PlaylistsChanged | CoreEvent::LibraryChanged
                ) && let Err(error) = watched.sync_pins()
                {
                    tracing::warn!(%error, "could not follow the pinned items");
                }
            }
        });
        let _ = self.sync_pins();
        loop {
            if require_access(&self.inner.db).is_ok() {
                self.download_waiting().await;
            }
            tokio::select! {
                () = self.inner.wake.notified() => {}
                () = tokio::time::sleep(RETRY_EVERY) => {}
            }
        }
    }

    /// Downloads every pinned track not yet here, two at a time.
    pub(crate) async fn download_waiting(&self) {
        let waiting = match store::waiting(&self.inner.db) {
            Ok(waiting) => waiting,
            Err(error) => return tracing::error!(%error, "could not list the downloads"),
        };
        let mut jobs = JoinSet::new();
        for (kept, source_id) in waiting {
            if lock(&self.inner.over_limit).contains(&kept.key)
                || !lock(&self.inner.active).insert(kept.key.clone())
            {
                continue;
            }
            let Ok(slot) = self.inner.slots.clone().acquire_owned().await else {
                break;
            };
            let this = self.clone();
            jobs.spawn(async move {
                if let Err(error) = this.download(&kept, &source_id).await {
                    tracing::warn!(code = %error.code, "a download failed");
                }
                lock(&this.inner.active).remove(&kept.key);
                drop(slot);
            });
        }
        while jobs.join_next().await.is_some() {}
    }

    /// Downloads one pinned track, resuming what an earlier try left.
    async fn download(&self, kept: &Kept, source_id: &str) -> Result<()> {
        let url: String = self.inner.db.read(|connection| {
            Ok(connection.query_row(
                "SELECT stream_url FROM source_tracks WHERE track_id = ?1",
                [&kept.key],
                |row| row.get(0),
            )?)
        })?;
        let url = Url::parse(&url)
            .map_err(|_| AppError::new("SRC_URL_NOT_ALLOWED", "That address is not allowed."))?;
        let site = self.inner.sources.site(source_id).await?;
        let target = self.resolve(&kept.path);
        let partial = part(&target);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let Some(size) = self.fetch_into(&site, &url, &partial, &kept.key).await? else {
            return Ok(());
        };
        std::fs::rename(&partial, &target)?;
        store::finished(&self.inner.db, &kept.key, source_id, &kept.path, size)?;
        self.changed(true);
        Ok(())
    }

    /// Writes the track to `partial` and returns its size, or `None` when it
    /// does not fit.
    async fn fetch_into(
        &self,
        site: &Site,
        url: &Url,
        partial: &Path,
        key: &str,
    ) -> Result<Option<u64>> {
        let have = std::fs::metadata(partial).map_or(0, |found| found.len());
        let mut headers = HeaderMap::new();
        if have > 0
            && let Ok(value) = HeaderValue::from_str(&format!("bytes={have}-"))
        {
            headers.insert(header::RANGE, value);
        }
        let mut response = match site.get(url, headers).await {
            // What is here is not a prefix of what the server has now.
            Err(FetchError::Status(416)) => {
                std::fs::remove_file(partial)?;
                return Err(FetchError::Status(416).into());
            }
            other => other?,
        };
        let resumed = response.status() == StatusCode::PARTIAL_CONTENT;
        let mut size = if resumed { have } else { 0 };
        let total = response.content_length().map(|length| size + length);
        if total.is_some_and(|total| total > MAX_BYTES) {
            return Err(FetchError::TooLarge.into());
        }
        if let Some(total) = total
            && !self.evict(total)?
        {
            self.does_not_fit(key, partial);
            return Ok(None);
        }
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(resumed)
            .truncate(!resumed)
            .open(partial)?;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| FetchError::Unreachable)?
        {
            size += chunk.len() as u64;
            if size > MAX_BYTES {
                return Err(FetchError::TooLarge.into());
            }
            file.write_all(&chunk)?;
        }
        if total.is_some_and(|total| size < total) {
            return Err(FetchError::Unreachable.into());
        }
        if total.is_none() && !self.evict(size)? {
            self.does_not_fit(key, partial);
            return Ok(None);
        }
        Ok(Some(size))
    }

    fn does_not_fit(&self, key: &str, partial: &Path) {
        let _ = std::fs::remove_file(partial);
        let first = {
            let mut over = lock(&self.inner.over_limit);
            let first = over.is_empty();
            over.insert(key.to_owned());
            first
        };
        if first {
            self.inner.events.emit(CoreEvent::CacheError(AppError::new(
                "CACHE_FULL",
                "The offline cache is full, so not everything could be downloaded. \
                 Raise the size limit in Settings.",
            )));
        }
        self.changed(false);
    }
}

/// How a streamed download ends.
struct Keeper {
    cache: Cache,
    track_id: String,
    source_id: String,
}

impl Outcome for Keeper {
    fn complete(&self, path: &Path) {
        if let Err(error) = self.cache.keep(&self.track_id, &self.source_id, path) {
            tracing::warn!(code = %error.code, "could not cache a streamed track");
        }
    }

    fn failed(&self, error: &FetchError) {
        self.cache
            .inner
            .sources
            .report_failure(&self.source_id, error);
    }
}

/// Starts the refresh and download loops, which run until the app exits.
pub fn spawn_services(sources: Sources, cache: Cache) {
    net::runtime().spawn(sources.run());
    net::runtime().spawn(cache.run());
}
