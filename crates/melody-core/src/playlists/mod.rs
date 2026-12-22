//! Playlists, Favorites and 100 Most Played (SDS §6.7).

mod store;
mod transfer;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::library::queries;
use crate::model::{
    AddedBy, PlayScope, Playlist, PlaylistDetail, PlaylistFormat, PlaylistImport, PlaylistKind,
    PlaylistMatch, PlaylistMatches,
};
use crate::platform::PickedFile;
use crate::player::{Player, resolve};
use store::NewEntry;

pub use store::MAX_ENTRIES;
pub(crate) use store::items;
pub use transfer::Exported;

const MAX_NAME: usize = 200;
const MAX_DESCRIPTION: usize = 2_000;

fn name_of(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(AppError::new(
            "PLAYLIST_NAME_EMPTY",
            "Give the playlist a name.",
        ));
    }
    if name.chars().count() > MAX_NAME {
        return Err(AppError::new(
            "PLAYLIST_NAME_LONG",
            format!("A playlist name holds up to {MAX_NAME} characters."),
        ));
    }
    Ok(name.to_owned())
}

/// `None` for a description that is empty.
fn description_of(description: &str) -> Result<Option<String>> {
    let description = description.trim();
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(AppError::new(
            "PLAYLIST_DESCRIPTION_LONG",
            format!("A description holds up to {MAX_DESCRIPTION} characters."),
        ));
    }
    Ok((!description.is_empty()).then(|| description.to_owned()))
}

#[derive(Clone)]
pub struct Playlists {
    db: Database,
    events: EventBus,
}

impl Playlists {
    pub fn new(db: Database, events: EventBus) -> Self {
        Self { db, events }
    }

    fn changed(&self) {
        self.events.emit(CoreEvent::PlaylistsChanged);
    }

    pub fn list(&self) -> Result<Vec<Playlist>> {
        self.db.read(store::list)
    }

    pub fn get(&self, id: &str) -> Result<PlaylistDetail> {
        self.db.read(|connection| store::detail(connection, id))
    }

    pub fn create(&self, name: &str, description: Option<&str>) -> Result<Playlist> {
        let name = name_of(name)?;
        let description = description.map(description_of).transpose()?.flatten();
        let playlist = self.db.write(move |connection| {
            let transaction = connection.transaction()?;
            let playlist = store::insert(&transaction, &name, description.as_deref())?;
            transaction.commit()?;
            Ok(playlist)
        })?;
        self.changed();
        Ok(playlist)
    }

    /// Changes what is given. An empty description removes it.
    pub fn update(
        &self,
        id: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<Playlist> {
        let name = name.map(name_of).transpose()?;
        let description = description.map(description_of).transpose()?;
        let id = id.to_owned();
        let playlist = self.db.write(move |connection| {
            if store::kind_of(connection, &id)? != PlaylistKind::User {
                return Err(store::read_only());
            }
            let transaction = connection.transaction()?;
            if let Some(name) = name {
                transaction
                    .execute("UPDATE playlists SET name = ?2 WHERE id = ?1", [&id, &name])?;
            }
            if let Some(description) = description {
                transaction.execute(
                    "UPDATE playlists SET description = ?2 WHERE id = ?1",
                    rusqlite::params![id, description],
                )?;
            }
            transaction.execute(
                "UPDATE playlists SET updated_at = ?2 WHERE id = ?1",
                rusqlite::params![id, crate::time::now_ms()],
            )?;
            transaction.commit()?;
            store::row_of(connection, &id)
        })?;
        self.changed();
        Ok(playlist)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.db.write(move |connection| {
            if store::kind_of(connection, &id)? != PlaylistKind::User {
                return Err(store::read_only());
            }
            connection.execute("DELETE FROM playlists WHERE id = ?1", [&id])?;
            Ok(())
        })?;
        self.changed();
        Ok(())
    }

    /// How many tracks of a scope each of the user's playlists already holds.
    pub fn matches(&self, scope: &PlayScope) -> Result<PlaylistMatches> {
        let entries = self.entries_of(scope)?;
        self.db.read(|connection| {
            let mut counts = BTreeMap::new();
            for entry in &entries {
                for playlist in store::holding(connection, entry)? {
                    *counts.entry(playlist).or_insert(0) += 1;
                }
            }
            Ok(PlaylistMatches {
                total: entries.len() as u32,
                playlists: counts
                    .into_iter()
                    .map(|(id, count)| PlaylistMatch { id, count })
                    .collect(),
            })
        })
    }

    fn entries_of(&self, scope: &PlayScope) -> Result<Vec<NewEntry>> {
        let tracks = self.db.read(|connection| {
            let keys = resolve::expand(connection, scope)?;
            resolve::tracks_for(connection, scope, &keys)
        })?;
        if tracks.is_empty() {
            return Err(AppError::new(
                "PLAYLIST_NOTHING_TO_ADD",
                "There are no tracks here to add.",
            ));
        }
        Ok(tracks
            .iter()
            .map(|(_, track)| NewEntry::from_track(track, AddedBy::User))
            .collect())
    }

    /// Adds the tracks of a scope at the end, all of them or none. With
    /// `skip_held`, those the playlist already holds are left out. Returns how
    /// many were added.
    pub fn add(&self, id: &str, scope: &PlayScope, skip_held: bool) -> Result<u32> {
        let mut entries = self.entries_of(scope)?;
        let id = id.to_owned();
        let added = self.db.write(move |connection| {
            store::require_editable(connection, &id)?;
            let transaction = connection.transaction()?;
            if skip_held {
                let mut new = Vec::with_capacity(entries.len());
                for entry in entries.drain(..) {
                    if !store::holding(&transaction, &entry)?.contains(&id) {
                        new.push(entry);
                    }
                }
                entries = new;
            }
            store::append(&transaction, &id, &entries)?;
            transaction.commit()?;
            Ok(entries.len() as u32)
        })?;
        self.changed();
        Ok(added)
    }

    /// Takes the entries out, all of them or none. A playlist left with nothing
    /// is kept.
    pub fn remove(&self, id: &str, entry_ids: &[String]) -> Result<()> {
        let (id, entry_ids) = (id.to_owned(), entry_ids.to_vec());
        self.db.write(move |connection| {
            store::require_editable(connection, &id)?;
            let transaction = connection.transaction()?;
            store::remove(&transaction, &id, &entry_ids)?;
            transaction.commit()?;
            Ok(())
        })?;
        self.changed();
        Ok(())
    }

    /// Moves an entry to index `to` of the order it will have afterwards.
    pub fn move_entry(&self, id: &str, entry_id: &str, to: usize) -> Result<()> {
        let (id, entry_id) = (id.to_owned(), entry_id.to_owned());
        self.db.write(move |connection| {
            store::require_editable(connection, &id)?;
            let transaction = connection.transaction()?;
            store::move_to(&transaction, &id, &entry_id, to)?;
            transaction.commit()?;
            Ok(())
        })?;
        self.changed();
        Ok(())
    }

    /// Adds the track to Favorites, or takes it out if it is there. Returns
    /// whether it is a favorite now.
    pub fn favorite_toggle(&self, track_id: &str) -> Result<bool> {
        let track_id = track_id.to_owned();
        let favorite = self.db.write(move |connection| {
            let transaction = connection.transaction()?;
            let track = queries::track_by_id(&transaction, &track_id)?;
            let existing: Vec<String> = store::items(&transaction, store::FAVORITES)?
                .into_iter()
                .filter(|item| item.track.id == track.id)
                .map(|item| item.id)
                .collect();
            let favorite = existing.is_empty();
            if favorite {
                let entry = NewEntry::from_track(&track, AddedBy::User);
                store::append(&transaction, store::FAVORITES, &[entry])?;
            } else {
                store::remove(&transaction, store::FAVORITES, &existing)?;
            }
            transaction.commit()?;
            Ok(favorite)
        })?;
        self.changed();
        Ok(favorite)
    }

    /// A new playlist holding the queue, in play order.
    pub fn create_from_queue(&self, player: &Player, name: &str) -> Result<Playlist> {
        let name = name_of(name)?;
        let queued = player.queue_for_playlist();
        if queued.is_empty() {
            return Err(AppError::new(
                "PLAYLIST_NOTHING_TO_ADD",
                "The queue is empty.",
            ));
        }
        if queued.len() > MAX_ENTRIES {
            return Err(AppError::new(
                "PLAYLIST_FULL",
                format!(
                    "The queue holds more than {MAX_ENTRIES} tracks, which is the most a playlist can hold."
                ),
            ));
        }
        let entries: Vec<NewEntry> = queued
            .into_iter()
            .map(|(media, track)| NewEntry {
                media,
                snapshot: store::Snapshot::of(&track),
                added_by: AddedBy::User,
            })
            .collect();
        let playlist = self.db.write(move |connection| {
            let transaction = connection.transaction()?;
            let playlist = store::insert(&transaction, &name, None)?;
            store::append(&transaction, &playlist.id, &entries)?;
            transaction.commit()?;
            store::row_of(connection, &playlist.id)
        })?;
        self.changed();
        Ok(playlist)
    }

    /// The playlist as a file's name and contents, ready to be saved.
    pub fn export(&self, id: &str, format: PlaylistFormat) -> Result<Exported> {
        self.db
            .read(|connection| transfer::export(connection, id, format))
    }

    /// Makes a playlist of the entries in a file the user chose.
    pub fn import(&self, file: PickedFile) -> Result<PlaylistImport> {
        let imported = self
            .db
            .write(move |connection| transfer::import(connection, &file))?;
        self.changed();
        Ok(imported)
    }
}
