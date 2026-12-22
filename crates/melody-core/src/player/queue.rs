//! The play queue as data (SDS §6.6): entries in play order, each remembering
//! its place in the unshuffled order.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::identity::source_track_id;
use crate::model::{Origin, QueueMode, Repeat, Track};

pub(crate) const MAX_ENTRIES: usize = 10_000;

/// What to play, kept so it can be found again after files change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "origin",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub(crate) enum MediaRef {
    Library {
        file_id: String,
        track_key: String,
        mbid: Option<String>,
        duration_ms: Option<u64>,
    },
    Catalog {
        source_id: String,
        item_id: String,
        track_key: String,
        mbid: Option<String>,
        duration_ms: Option<u64>,
    },
    Preset {
        source_id: String,
        item_id: String,
        track_key: String,
        mbid: Option<String>,
        duration_ms: Option<u64>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub id: String,
    /// Place in the unshuffled order.
    pub home: u32,
    pub media: MediaRef,
    /// The track as it was when queued.
    pub track: Track,
    pub added_at: i64,
}

impl MediaRef {
    /// A reference to `track` as it is now.
    pub fn of(track: &Track) -> Self {
        match (&track.source_id, &track.item_id) {
            (Some(source_id), Some(item_id)) if track.origin == Origin::Preset => {
                MediaRef::Preset {
                    source_id: source_id.clone(),
                    item_id: item_id.clone(),
                    track_key: track.track_key.clone(),
                    mbid: track.mbid.clone(),
                    duration_ms: track.duration_ms,
                }
            }
            (Some(source_id), Some(item_id)) => MediaRef::Catalog {
                source_id: source_id.clone(),
                item_id: item_id.clone(),
                track_key: track.track_key.clone(),
                mbid: track.mbid.clone(),
                duration_ms: track.duration_ms,
            },
            _ => MediaRef::Library {
                file_id: track.id.clone(),
                track_key: track.track_key.clone(),
                mbid: track.mbid.clone(),
                duration_ms: track.duration_ms,
            },
        }
    }

    /// The id the referred track has in the index.
    pub fn track_id(&self) -> String {
        match self {
            MediaRef::Library { file_id, .. } => file_id.clone(),
            MediaRef::Catalog {
                source_id, item_id, ..
            }
            | MediaRef::Preset {
                source_id, item_id, ..
            } => source_track_id(source_id, item_id),
        }
    }
}

impl Entry {
    pub fn new(track: Track, added_at: i64) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            home: 0,
            media: MediaRef::of(&track),
            track,
            added_at,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Queue {
    /// In play order.
    pub entries: Vec<Entry>,
    /// Zero when empty.
    pub current: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub mode: QueueMode,
}

/// What removing an entry did to playback.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Removed {
    /// Another entry went; the current one is untouched.
    Other,
    /// The current entry went; the one after it is now current.
    Current,
    /// The current entry went and none followed; the one before is current.
    CurrentAtEnd,
    /// Nothing is left.
    Emptied,
}

fn full() -> AppError {
    AppError::new(
        "QUEUE_FULL",
        "The queue holds at most 10,000 tracks. Remove some to add more.",
    )
}

fn not_found() -> AppError {
    AppError::new(
        "QUEUE_ENTRY_NOT_FOUND",
        "That entry is no longer in the queue.",
    )
}

impl Queue {
    pub fn current(&self) -> Option<&Entry> {
        self.entries.get(self.current)
    }

    pub fn position_of(&self, id: &str) -> Result<usize> {
        self.entries
            .iter()
            .position(|entry| entry.id == id)
            .ok_or_else(not_found)
    }

    /// Replaces everything, starting at `start`. With shuffle on, the rest
    /// follows in random order.
    pub fn replace(&mut self, mut entries: Vec<Entry>, start: usize) {
        entries.truncate(MAX_ENTRIES);
        for (home, entry) in (0..).zip(&mut entries) {
            entry.home = home;
        }
        self.current = start.min(entries.len().saturating_sub(1));
        self.entries = entries;
        if self.shuffle && !self.entries.is_empty() {
            // The chosen track leads, and every other one is still to come.
            self.entries.swap(0, self.current);
            self.current = 0;
            fastrand::shuffle(&mut self.entries[1..]);
        }
    }

    pub fn append(&mut self, mut entries: Vec<Entry>) -> Result<()> {
        if self.entries.len() + entries.len() > MAX_ENTRIES {
            return Err(full());
        }
        let next = self
            .entries
            .iter()
            .map(|entry| entry.home + 1)
            .max()
            .unwrap_or(0);
        for (home, entry) in (next..).zip(&mut entries) {
            entry.home = home;
        }
        self.entries.append(&mut entries);
        Ok(())
    }

    /// Inserts right after the current entry.
    pub fn play_next(&mut self, mut entries: Vec<Entry>) -> Result<()> {
        if self.entries.is_empty() {
            return self.append(entries);
        }
        if self.entries.len() + entries.len() > MAX_ENTRIES {
            return Err(full());
        }
        let after = self.entries[self.current].home;
        let count = entries.len() as u32;
        for entry in &mut self.entries {
            if entry.home > after {
                entry.home += count;
            }
        }
        for (home, entry) in (after + 1..).zip(&mut entries) {
            entry.home = home;
        }
        let at = self.current + 1;
        self.entries.splice(at..at, entries);
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<Removed> {
        let index = self.position_of(id)?;
        self.entries.remove(index);
        if self.entries.is_empty() {
            self.current = 0;
            return Ok(Removed::Emptied);
        }
        Ok(if index < self.current {
            self.current -= 1;
            Removed::Other
        } else if index > self.current {
            Removed::Other
        } else if self.current < self.entries.len() {
            Removed::Current
        } else {
            self.current -= 1;
            Removed::CurrentAtEnd
        })
    }

    /// Moves an entry to `to` in play order. The current entry stays current.
    pub fn move_to(&mut self, id: &str, to: usize) -> Result<()> {
        let from = self.position_of(id)?;
        let current = self.entries[self.current].id.clone();
        let entry = self.entries.remove(from);
        self.entries.insert(to.min(self.entries.len()), entry);
        self.current = self.position_of(&current)?;
        // Unshuffled, the play order is the order.
        if !self.shuffle {
            for (home, entry) in (0..).zip(&mut self.entries) {
                entry.home = home;
            }
        }
        Ok(())
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.current = 0;
    }

    pub fn set_shuffle(&mut self, shuffle: bool) {
        if shuffle == self.shuffle {
            return;
        }
        self.shuffle = shuffle;
        if self.entries.is_empty() {
            return;
        }
        if shuffle {
            fastrand::shuffle(&mut self.entries[self.current + 1..]);
        } else {
            let current = self.entries[self.current].id.clone();
            self.entries.sort_by_key(|entry| entry.home);
            self.current = self.position_of(&current).unwrap_or(0);
        }
    }

    /// The entry after the current one. `manual` is a press of Next, which
    /// moves on even while one track repeats.
    pub fn next_index(&self, manual: bool) -> Option<usize> {
        if self.entries.is_empty() {
            None
        } else if !manual && self.repeat == Repeat::One {
            Some(self.current)
        } else if self.current + 1 < self.entries.len() {
            Some(self.current + 1)
        } else {
            (self.repeat == Repeat::All).then_some(0)
        }
    }

    pub fn previous_index(&self) -> Option<usize> {
        if self.current > 0 {
            Some(self.current - 1)
        } else if self.repeat == Repeat::All {
            self.entries.len().checked_sub(1)
        } else {
            None
        }
    }

    /// Restores a play order saved by id; entries it does not name keep their
    /// unshuffled order at the end.
    pub fn order_by(&mut self, ids: &[String]) {
        let places: HashMap<&str, usize> = ids
            .iter()
            .enumerate()
            .map(|(place, id)| (id.as_str(), place))
            .collect();
        self.entries.sort_by_key(|entry| {
            (
                places.get(entry.id.as_str()).copied().unwrap_or(usize::MAX),
                entry.home,
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Availability, Origin};

    fn entry(name: &str) -> Entry {
        let mut entry = Entry::new(
            Track {
                id: name.into(),
                origin: Origin::Library,
                source_id: None,
                item_id: None,
                title: name.into(),
                artist: "A".into(),
                album: None,
                album_artist: None,
                album_id: String::new(),
                artist_id: String::new(),
                track_no: None,
                disc_no: None,
                year: None,
                genres: Vec::new(),
                duration_ms: Some(1000),
                mbid: None,
                track_key: name.into(),
                artwork_id: None,
                availability: Availability::Available,
                codec: None,
                bitrate_kbps: None,
            },
            0,
        );
        entry.id = name.into();
        entry
    }

    fn queue(names: &str, start: usize) -> Queue {
        let mut queue = Queue::default();
        queue.replace(names.split(' ').map(entry).collect(), start);
        queue
    }

    fn names(queue: &Queue) -> String {
        let names: Vec<_> = queue.entries.iter().map(|e| e.id.as_str()).collect();
        names.join(" ")
    }

    fn current(queue: &Queue) -> &str {
        &queue.current().unwrap().id
    }

    #[test]
    fn shuffle_reorders_what_is_to_come_and_turning_it_off_restores_the_order() {
        let original = "a b c d e f g h i j k l";
        let mut queue = queue(original, 2);
        queue.set_shuffle(true);
        assert!(names(&queue).starts_with("a b c "));
        assert_ne!(names(&queue), original, "twelve entries stayed in order");

        queue.current = 5;
        let playing = current(&queue).to_owned();
        queue.set_shuffle(false);
        assert_eq!(names(&queue), original);
        assert_eq!(current(&queue), playing);
    }

    #[test]
    fn replacing_while_shuffled_starts_with_the_chosen_track() {
        let mut queue = Queue {
            shuffle: true,
            ..Queue::default()
        };
        queue.replace("a b c d e".split(' ').map(entry).collect(), 3);
        assert_eq!((current(&queue), queue.current), ("d", 0));
        queue.set_shuffle(false);
        assert_eq!(names(&queue), "a b c d e");
        assert_eq!(current(&queue), "d");
    }

    #[test]
    fn play_next_and_append_keep_their_place_after_unshuffling() {
        let mut queue = queue("a b c", 0);
        queue.set_shuffle(true);
        queue.play_next(vec![entry("x")]).unwrap();
        queue.append(vec![entry("y")]).unwrap();
        assert_eq!(queue.entries[1].id, "x");
        assert_eq!(queue.entries.last().unwrap().id, "y");
        queue.set_shuffle(false);
        assert_eq!(names(&queue), "a x b c y");
    }

    #[test]
    fn duplicates_are_separate_entries() {
        let mut queue = queue("a b", 0);
        let mut again = entry("a");
        again.id = "a2".into();
        queue.append(vec![again]).unwrap();
        queue.remove("a2").unwrap();
        assert_eq!(names(&queue), "a b");
    }

    #[test]
    fn removing_the_current_entry_moves_on_or_back() {
        let mut queue = queue("a b c", 1);
        assert_eq!(queue.remove("a").unwrap(), Removed::Other);
        assert_eq!(current(&queue), "b");
        assert_eq!(queue.remove("b").unwrap(), Removed::Current);
        assert_eq!(current(&queue), "c");
        queue.append(vec![entry("d")]).unwrap();
        queue.current = 1;
        assert_eq!(queue.remove("d").unwrap(), Removed::CurrentAtEnd);
        assert_eq!(current(&queue), "c");
        assert_eq!(queue.remove("c").unwrap(), Removed::Emptied);
        assert!(queue.current().is_none());
        assert_eq!(queue.remove("c").unwrap_err().code, "QUEUE_ENTRY_NOT_FOUND");
    }

    #[test]
    fn moving_keeps_the_current_entry_current() {
        let mut queue = queue("a b c d", 1);
        queue.move_to("b", 3).unwrap();
        assert_eq!((names(&queue).as_str(), current(&queue)), ("a c d b", "b"));
        queue.move_to("a", 99).unwrap();
        assert_eq!((names(&queue).as_str(), current(&queue)), ("c d b a", "b"));
        // The move is part of the order now.
        queue.set_shuffle(true);
        queue.set_shuffle(false);
        assert_eq!(names(&queue), "c d b a");
    }

    #[test]
    fn next_and_previous_follow_repeat() {
        let mut queue = queue("a b", 1);
        assert_eq!(
            (queue.next_index(false), queue.next_index(true)),
            (None, None)
        );
        queue.repeat = Repeat::All;
        assert_eq!(queue.next_index(false), Some(0));
        queue.repeat = Repeat::One;
        queue.current = 0;
        assert_eq!(
            (queue.next_index(false), queue.next_index(true)),
            (Some(0), Some(1))
        );
        assert_eq!(queue.previous_index(), None);
        queue.repeat = Repeat::All;
        assert_eq!(queue.previous_index(), Some(1));
    }

    #[test]
    fn refuses_to_grow_past_the_limit() {
        let mut queue = Queue::default();
        queue.replace((0..10_001).map(|i| entry(&i.to_string())).collect(), 0);
        assert_eq!(queue.entries.len(), MAX_ENTRIES);
        let error = queue.append(vec![entry("x")]).unwrap_err();
        assert_eq!(error.code, "QUEUE_FULL");
        let error = queue.play_next(vec![entry("x")]).unwrap_err();
        assert_eq!(error.code, "QUEUE_FULL");
    }
}
