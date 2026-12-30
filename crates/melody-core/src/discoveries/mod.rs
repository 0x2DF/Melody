//! Discoveries: songs the user wants to listen to again (SDS §6.18). The
//! backend holds the list, per user; this keeps a copy that works offline.
//! They are not tracks, and nothing else in the core reads them.

mod store;
mod sync;
#[cfg(test)]
mod tests;
mod transfer;
mod youtube;

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Notify;
use tokio::sync::broadcast::error::RecvError;
use url::Url;

pub(crate) use store::{clear, clear_others};
pub use transfer::{COMPANION_FILE, MAX_FILE};

use crate::accounts::Accounts;
use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::identity::track_key;
use crate::model::{
    AddedVia, Discovery, DiscoveryChange, DiscoveryImport, DiscoveryPage, DiscoveryStatus,
    DiscoveryVideo, Feature,
};
use crate::time::now_ms;
use youtube::YouTube;

/// How often a running app asks for what changed elsewhere.
const SYNC_EVERY: Duration = Duration::from_secs(5 * 60);

/// The most discoveries a user has.
const MAX_DISCOVERIES: usize = 5_000;
const MAX_NAME: usize = 300;
const MAX_GENRE: usize = 100;
const MAX_URL: usize = 2_000;
const MAX_NOTE: usize = 2_000;

struct Inner {
    accounts: Accounts,
    db: Database,
    events: EventBus,
    youtube: YouTube,
    /// Held for a whole sync, so changes are sent once and in order.
    syncing: tokio::sync::Mutex<()>,
    changed: Notify,
}

#[derive(Clone)]
pub struct Discoveries {
    inner: Arc<Inner>,
}

fn invalid(message: impl Into<String>) -> AppError {
    AppError::new("DISCOVERY_INVALID", message)
}

fn full() -> AppError {
    AppError::new(
        "DISCOVERIES_FULL",
        format!("The list holds {MAX_DISCOVERIES} songs at most."),
    )
}

fn exists(found: &Discovery) -> AppError {
    let under = match found.status {
        DiscoveryStatus::ToListen => "To listen",
        DiscoveryStatus::Added => "Added",
        DiscoveryStatus::Dismissed => "Dismissed",
    };
    AppError::new(
        "DISCOVERY_EXISTS",
        format!(
            "“{}” by {} is already in your list, under {under}.",
            found.title, found.artist
        ),
    )
}

/// One line of text without control characters.
fn line(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.trim().to_owned()
}

fn bounded(text: String, max: usize, what: &str) -> Result<String> {
    if text.chars().count() > max {
        return Err(invalid(format!("{what} has {max} characters at most.")));
    }
    Ok(text)
}

/// `None` clears the field.
fn optional(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

fn note(text: &str) -> String {
    let text: String = text
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .collect();
    text.trim().to_owned()
}

/// An `https` link to a named host, as it is written down.
fn web_link(text: &str) -> Option<String> {
    let url = Url::parse(text.trim()).ok()?;
    let plain = url.scheme() == "https" && url.domain().is_some() && url.username().is_empty();
    (plain && url.as_str().len() <= MAX_URL).then(|| url.into())
}

/// What duplicates are found by: nothing until both names are known.
fn key_of(discovery: &Discovery) -> Option<String> {
    (!discovery.artist.is_empty() && !discovery.title.is_empty())
        .then(|| track_key(&discovery.artist, &discovery.title))
}

/// Applies `change`, refusing anything the backend would refuse.
fn apply(discovery: &mut Discovery, change: DiscoveryChange) -> Result<()> {
    if let Some(title) = change.title {
        discovery.title = bounded(line(&title), MAX_NAME, "A title")?;
    }
    if let Some(artist) = change.artist {
        discovery.artist = bounded(line(&artist), MAX_NAME, "An artist")?;
    }
    if let Some(album) = change.album {
        discovery.album = optional(bounded(line(&album), MAX_NAME, "An album")?);
    }
    if let Some(genre) = change.genre {
        discovery.genre = optional(bounded(line(&genre), MAX_GENRE, "A genre")?);
    }
    if let Some(text) = change.note {
        discovery.note = optional(bounded(note(&text), MAX_NOTE, "A note")?);
    }
    if let Some(link) = change.reference_url {
        discovery.reference_url = match link.trim() {
            "" => None,
            link => Some(
                web_link(link)
                    .ok_or_else(|| invalid("A reference is a link that starts with https://."))?,
            ),
        };
    }
    if let Some(video) = change.video {
        discovery.video_id = match video.trim() {
            "" => None,
            video => Some(
                youtube::video_id(video)
                    .ok_or_else(|| invalid("That doesn't look like a YouTube link."))?,
            ),
        };
    }
    if let Some(status) = change.status {
        discovery.status = status;
    }
    if let Some(favorite) = change.favorite {
        discovery.favorite = favorite;
    }
    if discovery.title.is_empty() && discovery.artist.is_empty() {
        return Err(invalid("A song needs a title or an artist."));
    }
    Ok(())
}

fn blank(added_via: AddedVia, created_at: i64) -> Discovery {
    Discovery {
        id: uuid::Uuid::new_v4().to_string(),
        title: String::new(),
        artist: String::new(),
        album: None,
        genre: None,
        reference_url: None,
        note: None,
        video_id: None,
        status: DiscoveryStatus::ToListen,
        favorite: false,
        added_via,
        created_at,
    }
}

impl Discoveries {
    pub fn new(accounts: Accounts, db: Database, events: EventBus) -> Result<Self> {
        Self::with_youtube(accounts, db, events, YouTube::new()?)
    }

    fn with_youtube(
        accounts: Accounts,
        db: Database,
        events: EventBus,
        youtube: YouTube,
    ) -> Result<Self> {
        Ok(Self {
            inner: Arc::new(Inner {
                accounts,
                db,
                events,
                youtube,
                syncing: tokio::sync::Mutex::new(()),
                changed: Notify::new(),
            }),
        })
    }

    /// The signed-in user, whose rows are the only ones ever read.
    fn user(&self) -> Result<String> {
        let denied = || AppError::new("GATE_DENIED", "Sign in to use Discoveries.");
        if !self.inner.accounts.can_use(Feature::Discoveries)? {
            return Err(denied());
        }
        let user = self.inner.accounts.state()?.user.ok_or_else(denied)?;
        Ok(user.user_id)
    }

    /// Announces a change made here and has it sent.
    fn touched(&self) {
        self.inner.events.emit(CoreEvent::DiscoveriesChanged);
        self.inner.changed.notify_one();
    }

    /// Every discovery, newest first.
    pub fn list(&self) -> Result<Vec<Discovery>> {
        let user = self.user()?;
        store::list(&self.inner.db, &user)
    }

    pub fn add(&self, song: DiscoveryChange) -> Result<Discovery> {
        let user = self.user()?;
        let mut discovery = blank(AddedVia::User, now_ms());
        apply(&mut discovery, song)?;
        let added = discovery.clone();
        self.inner.db.write(move |connection| {
            let transaction = connection.transaction()?;
            if store::count(&transaction, &user)? >= MAX_DISCOVERIES {
                return Err(full());
            }
            if let Some(found) = store::same_song(&transaction, &user, &added)? {
                return Err(exists(&found));
            }
            store::insert(&transaction, &user, &added)?;
            store::note_new(&transaction, &user, &added)?;
            Ok(transaction.commit()?)
        })?;
        self.touched();
        Ok(discovery)
    }

    pub fn update(&self, id: &str, change: DiscoveryChange) -> Result<Discovery> {
        let user = self.user()?;
        let id = id.to_owned();
        let updated = self.inner.db.write(move |connection| {
            let transaction = connection.transaction()?;
            let before = store::get(&transaction, &user, &id)?;
            let mut after = before.clone();
            apply(&mut after, change)?;
            if key_of(&after) != key_of(&before)
                && let Some(found) = store::same_song(&transaction, &user, &after)?
            {
                return Err(exists(&found));
            }
            store::save(&transaction, &after)?;
            store::note_change(&transaction, &user, &before, &after)?;
            transaction.commit()?;
            Ok(after)
        })?;
        self.touched();
        Ok(updated)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let user = self.user()?;
        let id = id.to_owned();
        self.inner.db.write(move |connection| {
            let transaction = connection.transaction()?;
            store::get(&transaction, &user, &id)?;
            store::remove(&transaction, &id)?;
            store::note_deletion(&transaction, &user, &id, now_ms())?;
            Ok(transaction.commit()?)
        })?;
        self.touched();
        Ok(())
    }

    /// How many discoveries have changes that signing out would lose.
    pub fn unsent(&self) -> Result<u32> {
        match self.inner.accounts.state()?.user {
            Some(user) => store::unsent(&self.inner.db, &user.user_id),
            None => Ok(0),
        }
    }

    /// The videos YouTube finds for a discovery, best first. The first becomes
    /// its video if it has none.
    pub async fn videos(&self, id: &str) -> Result<Vec<DiscoveryVideo>> {
        let user = self.user()?;
        let discovery = self
            .inner
            .db
            .read(|connection| store::get(connection, &user, id))?;
        let query = format!("{} {}", discovery.artist, discovery.title);
        let found = self.inner.youtube.search(query.trim()).await?;
        if let Some(first) = found.first() {
            // Read again: one may have been chosen during the search.
            let current = self
                .inner
                .db
                .read(|connection| store::get(connection, &user, id))?;
            if current.video_id.is_none() {
                self.update(
                    id,
                    DiscoveryChange {
                        video: Some(first.video_id.clone()),
                        ..Default::default()
                    },
                )?;
            }
        }
        Ok(found)
    }

    /// The address of a page to open in the browser.
    pub fn page(&self, id: &str, page: DiscoveryPage) -> Result<String> {
        let user = self.user()?;
        let discovery = self
            .inner
            .db
            .read(|connection| store::get(connection, &user, id))?;
        let missing = || invalid("This song has no such link.");
        match page {
            DiscoveryPage::Video => discovery
                .video_id
                .map(|id| format!("https://www.youtube.com/watch?v={id}"))
                .ok_or_else(missing),
            DiscoveryPage::Reference => discovery.reference_url.ok_or_else(missing),
            DiscoveryPage::Search => {
                let query = format!("{} {}", discovery.artist, discovery.title);
                Ok(youtube::search_page(query.trim()))
            }
        }
    }

    /// Adds the songs of an Explore Music list or a file Melody exported.
    /// `companion` is Explore Music's file of ratings and videos.
    pub fn import(&self, file: &[u8], companion: Option<&[u8]>) -> Result<DiscoveryImport> {
        let user = self.user()?;
        let (songs, unnamed) = transfer::read(file, companion)?;
        let result = self.inner.db.write(move |connection| {
            let transaction = connection.transaction()?;
            let mut held = store::count(&transaction, &user)?;
            let mut result = DiscoveryImport {
                imported: 0,
                skipped: unnamed,
            };
            for song in songs {
                if store::same_song(&transaction, &user, &song)?.is_some()
                    || store::same_names(&transaction, &user, &song)?
                {
                    result.skipped += 1;
                    continue;
                }
                // All or nothing, so a list is never left half imported.
                if held >= MAX_DISCOVERIES {
                    return Err(full());
                }
                store::insert(&transaction, &user, &song)?;
                store::note_new(&transaction, &user, &song)?;
                held += 1;
                result.imported += 1;
            }
            transaction.commit()?;
            Ok(result)
        })?;
        if result.imported > 0 {
            self.touched();
        }
        Ok(result)
    }

    /// Everything in the list, as a file `import` reads.
    pub fn export(&self) -> Result<Vec<u8>> {
        transfer::write(&self.list()?)
    }

    /// Keeps the list in step with the backend until the app closes.
    pub async fn run(self) {
        let mut events = self.inner.events.subscribe();
        loop {
            if let Err(error) = self.sync().await {
                // Being signed out or offline is ordinary.
                tracing::debug!(code = %error.code, "discoveries not synced");
            }
            let signed_in = async {
                loop {
                    match events.recv().await {
                        Ok(CoreEvent::AuthChanged(state)) if state.user.is_some() => break,
                        Ok(_) | Err(RecvError::Lagged(_)) => {}
                        Err(RecvError::Closed) => std::future::pending().await,
                    }
                }
            };
            tokio::select! {
                () = signed_in => {}
                () = self.inner.changed.notified() => {}
                () = tokio::time::sleep(SYNC_EVERY) => {}
            }
        }
    }
}
