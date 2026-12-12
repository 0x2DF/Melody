//! Finding music across sources: the remote part of search, and the Explore
//! view (SDS §6.9, §6.10).

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use tokio::task::JoinSet;
use tokio::time::Instant;

use super::remote::{Error, Listing};
use super::{Sources, archive, jamendo, presets, store, subsonic};
use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::CoreEvent;
use crate::identity::{self, fold};
use crate::library::queries;
use crate::model::{
    Album, ExploreTracks, Origin, RemoteResults, RemoteSource, SearchScope, Source, SourceKind,
    Track,
};
use crate::player::by_ids;
use crate::time::now_ms;

/// How long a source has to answer a search.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(3);
/// Left out of that for opening Internet Archive items, so what has arrived is
/// still shown.
const SEARCH_MARGIN: Duration = Duration::from_millis(200);
/// How long a source has to answer for Explore.
const LISTING_TIMEOUT: Duration = Duration::from_secs(10);
const LISTING_FRESH_MS: i64 = 6 * 60 * 60 * 1000;
const SEARCH_TRACKS: usize = 30;
const LISTING_TRACKS: usize = 30;
const NEW_TRACKS: usize = 30;
const NEW_ALBUMS: usize = 12;
const MAX_GENRES: usize = 60;
const MAX_QUERY: usize = 200;

const SEARCH_ITEMS: archive::Limits = archive::Limits {
    items: 6,
    per_item: 8,
};
/// Fewer from each, so that a listing is not one release.
const LISTING_ITEMS: archive::Limits = archive::Limits {
    items: 10,
    per_item: 3,
};

#[derive(Debug, Clone, Copy)]
enum Ask<'a> {
    Search(&'a str),
    Popular,
    Genre(&'a str),
}

/// Fails unless the tier allows exploring preset sources.
fn require_explore(db: &Database) -> Result<()> {
    let unlocked: bool = db.read(|connection| {
        Ok(
            connection.query_row("SELECT presets_unlocked FROM source_access", [], |row| {
                row.get(0)
            })?,
        )
    })?;
    if unlocked {
        Ok(())
    } else {
        Err(AppError::new("GATE_DENIED", "Sign in to explore music."))
    }
}

fn sources_unlocked(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row("SELECT unlocked FROM source_access", [], |row| row.get(0))?)
}

/// The ids of the listed presets, in the administrator's order. `enabled` also
/// leaves out those the user hid or that are not set up.
fn preset_ids(connection: &Connection, only: Option<&str>, enabled: bool) -> Result<Vec<String>> {
    let mut statement = connection.prepare(
        "SELECT id FROM sources
         WHERE is_preset AND listed AND (?1 IS NULL OR id = ?1)
             AND (NOT ?2 OR (enabled AND status = 'online'))
         ORDER BY sort, name COLLATE NOCASE, id",
    )?;
    let rows = statement.query_map(params![only, enabled], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// These tracks as they are now, in this order.
fn read_tracks(connection: &Connection, ids: &[String]) -> Result<Vec<Track>> {
    let mut found: HashMap<String, Track> = by_ids(connection, ids.iter().map(String::as_str))?
        .into_iter()
        .map(|(id, found)| (id, found.track))
        .collect();
    Ok(ids.iter().filter_map(|id| found.remove(id)).collect())
}

/// Ids of the catalog tracks most recently added, newest first.
fn newest_ids(
    connection: &Connection,
    source: Option<&str>,
    genre: Option<&str>,
    limit: usize,
) -> Result<Vec<String>> {
    if !sources_unlocked(connection)? {
        return Ok(Vec::new());
    }
    let mut statement = connection.prepare(
        "SELECT t.id FROM source_tracks st JOIN tracks t ON t.id = st.track_id
         WHERE t.origin = 'catalog' AND NOT st.missing AND (?1 IS NULL OR st.source_id = ?1)
             AND (?2 IS NULL OR EXISTS (SELECT 1 FROM json_each(t.genres_json) g
                 WHERE lower(g.value) = lower(?2)))
         ORDER BY st.first_seen_at DESC, t.album_fold, t.disc_no, t.track_no, t.title_fold
         LIMIT ?3",
    )?;
    let rows = statement.query_map(params![source, genre, limit], |row| row.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl Sources {
    /// The preset sources the backend lists, in its order.
    pub fn presets(&self) -> Result<Vec<Source>> {
        self.inner.db.read(|connection| {
            preset_ids(connection, None, false)?
                .iter()
                .map(|id| store::get(connection, id))
                .collect()
        })
    }

    /// Shows or hides a preset in search and Explore.
    pub fn set_preset_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        require_explore(&self.inner.db)?;
        let id = id.to_owned();
        let changed = self.inner.db.write(move |connection| {
            Ok(connection.execute(
                "UPDATE sources SET enabled = ?2 WHERE id = ?1 AND is_preset",
                params![id, enabled],
            )?)
        })?;
        if changed == 0 {
            return Err(store::not_found());
        }
        self.inner.events.emit(CoreEvent::SourcesChanged);
        Ok(())
    }

    /// The sources a search over `scopes` asks live: Subsonic servers in the
    /// catalog scope, and the shown presets in theirs.
    pub fn remote_sources(&self, scopes: &[SearchScope]) -> Result<Vec<RemoteSource>> {
        self.inner.db.read(|connection| {
            let mut ids = Vec::new();
            if scopes.contains(&SearchScope::Catalog) && sources_unlocked(connection)? {
                let mut statement = connection.prepare(
                    "SELECT id FROM sources WHERE kind = 'subsonic' AND NOT is_preset
                     ORDER BY name COLLATE NOCASE, id",
                )?;
                for id in statement.query_map([], |row| row.get::<_, String>(0))? {
                    ids.push((id?, Origin::Catalog));
                }
            }
            let explore: bool =
                connection.query_row("SELECT presets_unlocked FROM source_access", [], |row| {
                    row.get(0)
                })?;
            if scopes.contains(&SearchScope::Preset) && explore {
                for id in preset_ids(connection, None, true)? {
                    ids.push((id, Origin::Preset));
                }
            }
            ids.into_iter()
                .map(|(source_id, origin)| {
                    let name = store::get(connection, &source_id)?.name;
                    Ok(RemoteSource {
                        source_id,
                        name,
                        origin,
                    })
                })
                .collect()
        })
    }

    /// Asks every one of `sources` at once. Each answer is announced as it
    /// arrives, and again when its covers have.
    pub async fn search_remote(&self, query: &str, sources: Vec<RemoteSource>) {
        let mut jobs = JoinSet::new();
        for source in sources {
            let (this, query) = (self.clone(), query.to_owned());
            jobs.spawn(async move { this.search_source(query, source).await });
        }
        while jobs.join_next().await.is_some() {}
    }

    fn announce(&self, query: &str, source: &RemoteSource, tracks: Vec<Track>, failed: bool) {
        self.inner
            .events
            .emit(CoreEvent::RemoteResults(Box::new(RemoteResults {
                query: query.to_owned(),
                source: source.clone(),
                tracks,
                failed,
            })));
    }

    async fn search_source(&self, query: String, source: RemoteSource) {
        let words: String = query.chars().take(MAX_QUERY).collect();
        let deadline = Instant::now() + SEARCH_TIMEOUT;
        let asked = tokio::time::timeout_at(
            deadline,
            self.ask(
                &source.source_id,
                Ask::Search(&words),
                deadline - SEARCH_MARGIN,
            ),
        )
        .await;
        let ids = match asked {
            Ok(Ok(listing)) => self.keep(&source.source_id, source.origin, listing),
            Ok(Err(error)) => Err(error),
            Err(_) => Err(AppError::new(
                "SRC_UNREACHABLE",
                "It took too long to answer.",
            )),
        };
        let tracks = ids.and_then(|ids| {
            let tracks = self.inner.db.read(|c| read_tracks(c, &ids))?;
            Ok((ids, tracks))
        });
        match tracks {
            Ok((ids, tracks)) => {
                self.announce(&query, &source, tracks, false);
                if self.covers(&source.source_id, &ids).await
                    && let Ok(tracks) = self.inner.db.read(|c| read_tracks(c, &ids))
                {
                    self.announce(&query, &source, tracks, false);
                }
            }
            Err(error) => {
                tracing::warn!(code = %error.code, "a source could not be searched");
                self.announce(&query, &source, Vec::new(), true);
            }
        }
    }

    /// What a source answers now.
    async fn ask(&self, id: &str, ask: Ask<'_>, deadline: Instant) -> Result<Listing> {
        let stored = self
            .inner
            .db
            .read(|connection| store::stored(connection, id))?;
        let site = self.site(id).await?;
        let listing = match stored.kind {
            SourceKind::Subsonic => match ask {
                Ask::Search(query) => subsonic::search(&site, query, SEARCH_TRACKS).await,
                _ => Ok(Listing::default()),
            },
            SourceKind::Jamendo => {
                let client = presets::client_id(&stored.config).ok_or_else(|| {
                    AppError::new("SRC_NOT_SET_UP", "This source is not set up yet.")
                })?;
                let (query, limit) = match ask {
                    Ask::Search(words) => (jamendo::Query::Search(words), SEARCH_TRACKS),
                    Ask::Popular => (jamendo::Query::Popular, LISTING_TRACKS),
                    Ask::Genre(genre) => (jamendo::Query::Genre(genre), LISTING_TRACKS),
                };
                jamendo::tracks(&site, client, query, limit).await
            }
            SourceKind::InternetArchive => {
                let (query, limits) = match ask {
                    Ask::Search(words) => (archive::Query::Search(words), SEARCH_ITEMS),
                    Ask::Popular => (archive::Query::Popular, LISTING_ITEMS),
                    Ask::Genre(genre) => (archive::Query::Genre(genre), LISTING_ITEMS),
                };
                let collections = archive::collections(&stored.config);
                archive::tracks(&site, &collections, query, limits, deadline).await
            }
            SourceKind::Manifest => Ok(Listing::default()),
        };
        listing.map_err(|error| match error {
            Error::Fetch(error) => error.into(),
            Error::Invalid(why) => AppError::new("SRC_INVALID", why),
        })
    }

    /// Writes what a source answered into the index and returns the ids, in the
    /// answer's order.
    fn keep(&self, source_id: &str, origin: Origin, listing: Listing) -> Result<Vec<String>> {
        let id = source_id.to_owned();
        let kind = match origin {
            Origin::Preset => "preset",
            _ => "catalog",
        };
        let (ids, added) = self.inner.db.write(move |connection| {
            let transaction = connection.transaction()?;
            let (mut ids, mut added) = (Vec::new(), false);
            // Removed while it was being asked.
            if store::get(&transaction, &id).is_ok() {
                let stamp = now_ms();
                for track in &listing.tracks {
                    let known: Option<i64> = transaction
                        .prepare_cached("SELECT 1 FROM tracks WHERE id = ?1")?
                        .query_row([identity::source_track_id(&id, &track.item_id)], |row| {
                            row.get(0)
                        })
                        .optional()?;
                    added |= known.is_none();
                    let track = store::upsert(&transaction, &id, kind, track, stamp)?;
                    if !ids.contains(&track) {
                        ids.push(track);
                    }
                }
            }
            transaction.commit()?;
            Ok((ids, added))
        })?;
        // New catalog tracks belong in the library lists too.
        if added && origin == Origin::Catalog {
            self.tracks_changed();
        }
        Ok(ids)
    }

    /// Fetches the covers these tracks lack. `true` when any arrived.
    async fn covers(&self, source_id: &str, ids: &[String]) -> bool {
        let Ok(site) = self.site(source_id).await else {
            return false;
        };
        match self.fetch_artwork(source_id, &site, Some(ids)).await {
            Ok(any) => any,
            Err(error) => {
                tracing::warn!(%error, "could not keep a cover");
                false
            }
        }
    }

    fn listing(&self, source_id: &str, key: &str) -> Result<Option<(Vec<String>, i64)>> {
        self.inner.db.read(|connection| {
            Ok(connection
                .query_row(
                    "SELECT ids_json, fetched_at FROM preset_listings
                     WHERE source_id = ?1 AND listing = ?2",
                    [source_id, key],
                    |row| Ok((row.get::<_, String>(0)?, row.get(1)?)),
                )
                .optional()?
                .map(|(ids, at)| (serde_json::from_str(&ids).unwrap_or_default(), at)))
        })
    }

    /// A preset's listing, from the last six hours or else asked for now. When
    /// it can't be asked, the last answer stands and the flag is `true`.
    async fn preset_listing(
        &self,
        id: &str,
        key: &str,
        ask: Ask<'_>,
    ) -> Result<(Vec<String>, bool)> {
        let cached = self.listing(id, key)?;
        if let Some((ids, at)) = &cached
            && now_ms().abs_diff(*at) < LISTING_FRESH_MS as u64
        {
            return Ok((ids.clone(), false));
        }
        let deadline = Instant::now() + LISTING_TIMEOUT;
        let asked = tokio::time::timeout_at(deadline, self.ask(id, ask, deadline - SEARCH_MARGIN))
            .await
            .unwrap_or_else(|_| Err(AppError::new("SRC_UNREACHABLE", "It took too long.")));
        let listing = match asked {
            Ok(listing) => listing,
            Err(error) => {
                tracing::warn!(code = %error.code, "a preset could not be listed");
                return Ok((cached.map(|(ids, _)| ids).unwrap_or_default(), true));
            }
        };
        let ids = self.keep(id, Origin::Preset, listing)?;
        let (source, listed, text) = (id.to_owned(), key.to_owned(), json!(ids).to_string());
        self.inner.db.write(move |connection| {
            connection.execute(
                "INSERT OR REPLACE INTO preset_listings (source_id, listing, ids_json, fetched_at)
                 SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM sources WHERE id = ?1)",
                params![source, listed, text, now_ms()],
            )?;
            Ok(())
        })?;
        // The list is shown at once; its covers follow.
        let (this, source, wanted) = (self.clone(), id.to_owned(), ids.clone());
        tokio::spawn(async move {
            if this.covers(&source, &wanted).await {
                this.inner.events.emit(CoreEvent::ExploreChanged);
            }
        });
        Ok((ids, false))
    }

    /// The catalog tracks most recently added, from one source or all of them.
    pub fn new_tracks(&self, source: Option<&str>) -> Result<Vec<Track>> {
        require_explore(&self.inner.db)?;
        self.inner.db.read(|connection| {
            let ids = newest_ids(connection, source, None, NEW_TRACKS)?;
            read_tracks(connection, &ids)
        })
    }

    /// The albums catalog sources gained most recently.
    pub fn recent_albums(&self) -> Result<Vec<Album>> {
        self.inner
            .db
            .read(queries::recent_source_albums)
            .map(|mut albums| {
                albums.truncate(NEW_ALBUMS);
                albums
            })
    }

    /// The genres there is something to browse in.
    pub fn genres(&self, source: Option<&str>) -> Result<Vec<String>> {
        require_explore(&self.inner.db)?;
        let (tagged, presets) = self.inner.db.read(|connection| {
            let mut statement = connection.prepare(
                "SELECT DISTINCT g.value FROM tracks t, json_each(t.genres_json) g
                 WHERE t.origin = 'catalog' AND (?1 IS NULL OR t.source_id = ?1)
                     AND (SELECT unlocked FROM source_access)",
            )?;
            let tagged: Vec<String> = statement
                .query_map([source], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let presets = preset_ids(connection, source, true)?
                .iter()
                .map(|id| Ok(store::get(connection, id)?.kind))
                .collect::<Result<Vec<_>>>()?;
            Ok((tagged, presets))
        })?;
        let offered = presets.into_iter().flat_map(|kind| match kind {
            SourceKind::Jamendo => jamendo::GENRES,
            SourceKind::InternetArchive => archive::GENRES,
            _ => &[],
        });
        // One entry for each genre, however its case is written.
        let mut genres: BTreeMap<String, String> = BTreeMap::new();
        for name in tagged.iter().map(String::as_str).chain(offered.copied()) {
            let name = name.trim();
            if !name.is_empty() {
                genres.entry(fold(name)).or_insert_with(|| name.to_owned());
            }
        }
        Ok(genres.into_values().take(MAX_GENRES).collect())
    }

    async fn preset_tracks(
        &self,
        source: Option<&str>,
        key: &str,
        ask: Ask<'_>,
        found: &mut ExploreTracks,
    ) -> Result<Vec<String>> {
        let presets = self
            .inner
            .db
            .read(|connection| preset_ids(connection, source, true))?;
        let mut all = Vec::new();
        for id in presets {
            let (ids, failed) = self.preset_listing(&id, key, ask).await?;
            if failed {
                found.unreachable.push(self.get(&id)?.name);
            }
            all.extend(ids);
        }
        Ok(all)
    }

    /// What is popular on a preset now.
    pub async fn popular(&self, source: &str) -> Result<ExploreTracks> {
        require_explore(&self.inner.db)?;
        let mut found = ExploreTracks::default();
        let ids = self
            .preset_tracks(Some(source), "popular", Ask::Popular, &mut found)
            .await?;
        found.tracks = self.inner.db.read(|c| read_tracks(c, &ids))?;
        Ok(found)
    }

    /// The tracks of a genre: the user's catalog sources first, then presets.
    pub async fn genre(&self, genre: &str, source: Option<&str>) -> Result<ExploreTracks> {
        require_explore(&self.inner.db)?;
        let genre: String = genre.trim().chars().take(MAX_QUERY).collect();
        let mut found = ExploreTracks::default();
        let mut ids = self
            .inner
            .db
            .read(|c| newest_ids(c, source, Some(&genre), LISTING_TRACKS))?;
        let key = format!("genre:{}", fold(&genre));
        ids.extend(
            self.preset_tracks(source, &key, Ask::Genre(&genre), &mut found)
                .await?,
        );
        found.tracks = self.inner.db.read(|c| read_tracks(c, &ids))?;
        Ok(found)
    }
}
