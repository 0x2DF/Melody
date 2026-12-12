//! Catalog sources (SDS §6.3): adding and removing them, keeping their tracks
//! mirrored in the index, and saying how to reach them.

mod archive;
mod discover;
#[cfg(test)]
mod discover_tests;
pub(crate) mod generate;
mod jamendo;
mod manifest;
mod presets;
mod remote;
mod store;
mod subsonic;

pub use generate::{ManifestGenerator, ManifestRequest};
pub(crate) use presets::{PresetRow, save_presets};

#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;
use url::Url;

use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::library::artwork::{Artwork, ArtworkCache, MAX_BYTES as MAX_IMAGE, SIZES, file_name};
use crate::model::{NewSource, Source, SourceAuth, SourceChange, SourceKind, SourceStatus};
use crate::net::{self, FetchError, Site};
use crate::platform::SecretStore;
use crate::time::now_ms;

const REFRESH_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const PRUNE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
/// Sources refreshed at startup begin this far apart.
const STAGGER: Duration = Duration::from_secs(3);
/// A Subsonic index is read in full again after this long.
const FULL_EVERY_MS: i64 = 24 * 60 * 60 * 1000;
const ART_AT_ONCE: usize = 4;
/// The most the credential store holds (SDS §3).
const MAX_SECRET: usize = 2_560;
const MAX_NAME: usize = 80;

/// Where a Subsonic refresh got to.
#[derive(Debug, Serialize, Deserialize)]
struct SubsonicToken {
    newest: String,
    full_at: i64,
}

struct Inner {
    db: Database,
    events: EventBus,
    secrets: Arc<dyn SecretStore>,
    artwork_dir: PathBuf,
    refreshing: Mutex<HashSet<String>>,
}

#[derive(Clone)]
pub struct Sources {
    inner: Arc<Inner>,
}

fn secret_key(id: &str) -> String {
    format!("melody/source/{id}")
}

/// Fails unless the tier allows catalog sources.
pub(crate) fn require_access(db: &Database) -> Result<()> {
    let unlocked: bool = db.read(|connection| {
        Ok(connection.query_row("SELECT unlocked FROM source_access", [], |row| row.get(0))?)
    })?;
    if unlocked {
        Ok(())
    } else {
        Err(AppError::new(
            "GATE_DENIED",
            "Sign in to use catalog sources.",
        ))
    }
}

fn parse_url(text: &str) -> Result<Url> {
    Url::parse(text.trim())
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .ok_or_else(|| {
            AppError::new(
                "SRC_URL_NOT_ALLOWED",
                "Enter a full address, starting with https://.",
            )
        })
}

fn check_auth(kind: SourceKind, auth: &SourceAuth) -> Result<()> {
    let fits = match kind {
        SourceKind::Manifest => !matches!(auth, SourceAuth::ApiKey { .. }),
        SourceKind::Subsonic => {
            matches!(auth, SourceAuth::Basic { .. } | SourceAuth::ApiKey { .. })
        }
        // Preset sources are not added by hand.
        SourceKind::Jamendo | SourceKind::InternetArchive => false,
    };
    if fits {
        Ok(())
    } else {
        Err(AppError::new(
            "SRC_AUTH_INVALID",
            "That way of signing in does not work with this kind of source.",
        ))
    }
}

fn source_name(name: &str) -> String {
    name.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect()
}

impl Sources {
    pub fn new(
        db: Database,
        events: EventBus,
        secrets: Arc<dyn SecretStore>,
        artwork_dir: PathBuf,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                db,
                events,
                secrets,
                artwork_dir,
                refreshing: Mutex::default(),
            }),
        }
    }

    fn refreshing(&self) -> MutexGuard<'_, HashSet<String>> {
        self.inner
            .refreshing
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn with_progress(&self, mut source: Source) -> Source {
        if self.refreshing().contains(&source.id) {
            source.status = SourceStatus::Refreshing;
        }
        source
    }

    pub fn list(&self) -> Result<Vec<Source>> {
        let sources = self.inner.db.read(store::list)?;
        Ok(sources
            .into_iter()
            .map(|source| self.with_progress(source))
            .collect())
    }

    pub fn get(&self, id: &str) -> Result<Source> {
        let source = self
            .inner
            .db
            .read(|connection| store::get(connection, id))?;
        Ok(self.with_progress(source))
    }

    fn save_secret(&self, id: &str, auth: &SourceAuth) -> Result<()> {
        if *auth == SourceAuth::None {
            return self.inner.secrets.delete(&secret_key(id));
        }
        let text = serde_json::to_string(auth)
            .map_err(|_| AppError::new("SRC_AUTH_INVALID", "Those credentials can't be kept."))?;
        if text.len() > MAX_SECRET {
            return Err(AppError::new(
                "SRC_AUTH_INVALID",
                "Those credentials are too long to keep.",
            ));
        }
        self.inner.secrets.set(&secret_key(id), &text)
    }

    fn secret(&self, id: &str) -> Result<SourceAuth> {
        Ok(self
            .inner
            .secrets
            .get(&secret_key(id))?
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default())
    }

    /// How to reach a source now.
    pub(crate) async fn site(&self, id: &str) -> Result<Site> {
        let stored = self
            .inner
            .db
            .read(|connection| store::stored(connection, id))?;
        let url = parse_url(&stored.url)?;
        Ok(Site::new(url, stored.kind, self.secret(id)?).await?)
    }

    /// Adds a source and begins reading it. Call [`Sources::refresh`] to wait
    /// for its tracks.
    pub async fn add(&self, new: NewSource) -> Result<Source> {
        require_access(&self.inner.db)?;
        let url = parse_url(&new.url)?;
        check_auth(new.kind, &new.auth)?;
        // Refuses an address the fetch rules do not allow before anything is kept.
        Site::new(url.clone(), new.kind, new.auth.clone()).await?;

        let id = uuid::Uuid::new_v4().to_string();
        let given = new
            .name
            .as_deref()
            .map(source_name)
            .filter(|n| !n.is_empty());
        let display = given
            .clone()
            .unwrap_or_else(|| url.host_str().unwrap_or("Source").to_owned());
        self.save_secret(&id, &new.auth)?;
        store::insert(
            &self.inner.db,
            &id,
            new.kind,
            &display,
            url.as_str(),
            given.is_none(),
        )?;
        self.inner.events.emit(CoreEvent::SourcesChanged);
        self.get(&id)
    }

    pub async fn update(&self, id: &str, change: SourceChange) -> Result<Source> {
        require_access(&self.inner.db)?;
        let stored = self
            .inner
            .db
            .read(|connection| store::stored(connection, id))?;
        if matches!(
            stored.kind,
            SourceKind::Jamendo | SourceKind::InternetArchive
        ) {
            return Err(store::not_found());
        }
        let url = change.url.as_deref().map(parse_url).transpose()?;
        if let Some(auth) = &change.auth {
            check_auth(stored.kind, auth)?;
        }
        let moved = url.as_ref().is_some_and(|url| url.as_str() != stored.url);
        if moved {
            let url = url.clone().expect("a moved source has an address");
            Site::new(url, stored.kind, SourceAuth::None).await?;
        }
        if let Some(auth) = &change.auth {
            self.save_secret(id, auth)?;
        } else if moved {
            // Credentials for one server are never handed to another.
            let old = parse_url(&stored.url)?;
            if url.as_ref().is_some_and(|url| url.origin() != old.origin()) {
                self.inner.secrets.delete(&secret_key(id))?;
            }
        }
        let display = change
            .name
            .as_deref()
            .map(source_name)
            .filter(|name| !name.is_empty());
        store::update(
            &self.inner.db,
            id,
            display,
            url.map(String::from),
            moved || change.auth.is_some(),
        )?;
        self.inner.events.emit(CoreEvent::SourcesChanged);
        self.get(id)
    }

    /// Removes a source, its tracks and its credentials.
    pub fn remove(&self, id: &str) -> Result<()> {
        // Only an administrator takes a preset away.
        if self.get(id)?.is_preset {
            return Err(store::not_found());
        }
        store::delete(&self.inner.db, id)?;
        self.inner.secrets.delete(&secret_key(id))?;
        self.inner.events.emit(CoreEvent::SourcesChanged);
        self.tracks_changed();
        Ok(())
    }

    fn tracks_changed(&self) {
        for event in [
            CoreEvent::LibraryChanged,
            CoreEvent::PlaylistsChanged,
            CoreEvent::QueueChanged,
        ] {
            self.inner.events.emit(event);
        }
    }

    /// Records that reaching a source failed, such as while streaming from it.
    pub(crate) fn report_failure(&self, id: &str, error: &FetchError) {
        // A preset is asked live, so nothing would ever clear the mark.
        if self.get(id).is_ok_and(|source| source.is_preset) {
            return;
        }
        let status = match error {
            FetchError::Auth => SourceStatus::AuthFailed,
            FetchError::Unreachable => SourceStatus::Unreachable,
            FetchError::Status(500..=599) => SourceStatus::Unreachable,
            // One missing file says nothing about the source.
            _ => return,
        };
        self.mark(id, status, error.message());
    }

    fn mark(&self, id: &str, status: SourceStatus, message: String) {
        match store::set_status(&self.inner.db, id, status, Some(message)) {
            Ok(changed) => {
                self.inner.events.emit(CoreEvent::SourcesChanged);
                if changed {
                    self.tracks_changed();
                }
            }
            Err(error) => tracing::error!(%error, "could not record a source's status"),
        }
    }

    /// Reads a source again. `full` rereads everything; otherwise only what is
    /// new is asked for, where the source can say.
    pub async fn refresh(&self, id: &str, full: bool) -> Result<()> {
        require_access(&self.inner.db)?;
        if !self.refreshing().insert(id.to_owned()) {
            return Ok(());
        }
        self.inner.events.emit(CoreEvent::SourcesChanged);
        let result = self.read_source(id, full).await;
        self.refreshing().remove(id);
        self.inner.events.emit(CoreEvent::SourcesChanged);
        result
    }

    async fn read_source(&self, id: &str, full: bool) -> Result<()> {
        let stored = self
            .inner
            .db
            .read(|connection| store::stored(connection, id))?;
        let previous = self.get(id)?.status;
        let site = match self.site(id).await {
            Ok(site) => site,
            Err(error) => {
                let status = if error.code == "SRC_URL_NOT_ALLOWED" {
                    SourceStatus::Invalid
                } else {
                    SourceStatus::Unreachable
                };
                self.mark(id, status, error.message.clone());
                return Err(error);
            }
        };
        // Conditions are only worth sending while the tracks are here.
        let keep = !full && stored.track_count > 0;
        let listed =
            match stored.kind {
                SourceKind::Manifest => {
                    let token = stored.sync_token.as_deref().filter(|_| keep);
                    manifest::fetch(&site, token)
                        .await
                        .map_err(|error| match error {
                            manifest::Error::Fetch(error) => Failure::Fetch(error),
                            manifest::Error::Invalid(why) => Failure::Invalid(why),
                        })
                }
                SourceKind::Subsonic => read_subsonic(&site, &stored, keep)
                    .await
                    .map(Some)
                    .map_err(|error| match error {
                        subsonic::Error::Fetch(error) => Failure::Fetch(error),
                        subsonic::Error::Invalid(why) => Failure::Invalid(why),
                    }),
                SourceKind::Jamendo | SourceKind::InternetArchive => return Ok(()),
            };
        match listed {
            Ok(Some(listing)) => {
                store::apply(&self.inner.db, &stored, listing)?;
                self.tracks_changed();
                if self.fetch_artwork(id, &site, None).await? {
                    self.tracks_changed();
                }
            }
            Ok(None) => {
                store::unchanged(&self.inner.db, id, None)?;
                if previous != SourceStatus::Online {
                    self.tracks_changed();
                }
                if self.fetch_artwork(id, &site, None).await? {
                    self.tracks_changed();
                }
            }
            Err(Failure::Fetch(error)) => {
                let status = match error {
                    FetchError::Auth => SourceStatus::AuthFailed,
                    FetchError::Blocked | FetchError::TooLarge => SourceStatus::Invalid,
                    _ => SourceStatus::Unreachable,
                };
                self.mark(id, status, error.message());
                return Err(error.into());
            }
            Err(Failure::Invalid(why)) => {
                self.mark(id, SourceStatus::Invalid, why.clone());
                return Err(AppError::new("SRC_INVALID", why));
            }
        }
        Ok(())
    }

    /// Fetches a cover for each album that has none, among `only` when given.
    /// A cover that cannot be had is left for the next time. `true` when any
    /// was stored.
    async fn fetch_artwork(&self, id: &str, site: &Site, only: Option<&[String]>) -> Result<bool> {
        let wanted = store::missing_artwork(&self.inner.db, id, only)?;
        if wanted.is_empty() {
            return Ok(false);
        }
        let cache = Arc::new(ArtworkCache::new(&self.inner.artwork_dir));
        let site = Arc::new(site.clone());
        let mut jobs = JoinSet::new();
        let mut wanted = wanted.into_iter();
        let mut stored = 0;
        loop {
            while jobs.len() < ART_AT_ONCE {
                let Some((album, url)) = wanted.next() else {
                    break;
                };
                let (cache, site) = (cache.clone(), site.clone());
                jobs.spawn(async move {
                    let url = Url::parse(&url).ok()?;
                    let response = site.get(&url, HeaderMap::new()).await.ok()?;
                    let bytes = net::read_limited(response, MAX_IMAGE).await.ok()?;
                    let artwork = tokio::task::spawn_blocking(move || cache.store(&bytes))
                        .await
                        .ok()??;
                    Some((album, artwork))
                });
            }
            let Some(done) = jobs.join_next().await else {
                break;
            };
            if let Ok(Some((album, artwork))) = done {
                self.keep_artwork(id, album, artwork)?;
                stored += 1;
                if stored % 50 == 0 {
                    self.inner.events.emit(CoreEvent::LibraryChanged);
                }
            }
        }
        Ok(stored > 0)
    }

    fn keep_artwork(&self, source_id: &str, album: String, artwork: Artwork) -> Result<()> {
        let source_id = source_id.to_owned();
        self.inner.db.write(move |connection| {
            let transaction = connection.transaction()?;
            transaction.execute(
                "INSERT INTO artwork (id, w64_path, w300_path, w640_path, dominant_color)
                 VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (id) DO NOTHING",
                rusqlite::params![
                    artwork.id,
                    file_name(&artwork.id, SIZES[0]),
                    file_name(&artwork.id, SIZES[1]),
                    file_name(&artwork.id, SIZES[2]),
                    artwork.dominant_color,
                ],
            )?;
            transaction.execute(
                "UPDATE tracks SET artwork_id = ?1
                 WHERE source_id = ?2 AND album_id = ?3 AND artwork_id IS NULL",
                rusqlite::params![artwork.id, source_id, album],
            )?;
            transaction.commit()?;
            Ok(())
        })
    }

    async fn refresh_all(&self, full: bool) {
        let sources = match self.list() {
            Ok(sources) => sources,
            Err(error) => return tracing::error!(%error, "could not list the sources"),
        };
        let mut jobs = JoinSet::new();
        for (place, source) in (0..).zip(sources) {
            let this = self.clone();
            jobs.spawn(async move {
                tokio::time::sleep(STAGGER * place).await;
                if let Err(error) = this.refresh(&source.id, full).await {
                    tracing::warn!(code = %error.code, "a source could not be refreshed");
                }
            });
        }
        while jobs.join_next().await.is_some() {}
    }

    /// Refreshes at startup, whenever access is granted and every six hours.
    pub async fn run(self) {
        let mut refreshed_at = None::<tokio::time::Instant>;
        let mut full = true;
        let mut pruned_at = None::<tokio::time::Instant>;
        loop {
            if pruned_at.is_none_or(|at| at.elapsed() >= PRUNE_EVERY) {
                pruned_at = Some(tokio::time::Instant::now());
                if let Err(error) = presets::prune(&self.inner.db, now_ms()) {
                    tracing::warn!(%error, "could not clear old preset results");
                }
            }
            let due = refreshed_at.is_none_or(|at| at.elapsed() >= REFRESH_EVERY);
            if due && require_access(&self.inner.db).is_ok() {
                refreshed_at = Some(tokio::time::Instant::now());
                self.refresh_all(full).await;
                full = false;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }
}

enum Failure {
    Fetch(FetchError),
    Invalid(String),
}

async fn read_subsonic(
    site: &Site,
    stored: &store::Stored,
    keep: bool,
) -> Result<remote::Listing, subsonic::Error> {
    let token = stored
        .sync_token
        .as_deref()
        .and_then(|token| serde_json::from_str::<SubsonicToken>(token).ok())
        .filter(|token| keep && now_ms() - token.full_at < FULL_EVERY_MS);
    let (mut listing, next) = match token {
        Some(token) => {
            let (listing, newest) = subsonic::newer(site, &token.newest).await?;
            (
                listing,
                Some(SubsonicToken {
                    newest,
                    full_at: token.full_at,
                }),
            )
        }
        None => {
            let listing = subsonic::everything(site).await?;
            // Without it the next refresh reads everything again.
            let newest = subsonic::latest(site).await.ok().flatten();
            (
                listing,
                newest.map(|newest| SubsonicToken {
                    newest,
                    full_at: now_ms(),
                }),
            )
        }
    };
    listing.token = next.and_then(|token| serde_json::to_string(&token).ok());
    Ok(listing)
}
