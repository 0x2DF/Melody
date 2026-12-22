//! The player: owns the queue, decides what the engine plays and records what
//! was heard (SDS §6.6, §10.2). It runs with no UI attached.

pub(crate) mod queue;
pub(crate) mod resolve;
mod store;

#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::cache::Cache;
use crate::db::Database;
use crate::engine::{EngineEvent, PlaybackEngine, Source};
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::model::{
    Availability, PlayScope, PlayerPosition, PlayerState, PlayerStatus, QueueItem, QueueMode,
    QueueState, Repeat, Track,
};
use crate::platform::{
    FileRef, LibraryFs, MediaCommand, MediaControls, MediaSource, NowPlaying, PlaybackState,
};
use crate::settings::Settings;
use crate::time::now_ms;
pub(crate) use queue::MediaRef;
use queue::{Entry, MAX_ENTRIES, Queue, Removed};
use resolve::Location;
pub(crate) use resolve::by_ids;
use store::Levels;

/// Previous restarts the track when this far into it.
const RESTART_AFTER_MS: u64 = 3_000;
/// The next track is prepared this long before the current one ends.
const PRELOAD_MS: u64 = 10_000;
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// A play counts once half the track or this much has been heard.
const COUNTS_AFTER_MS: u64 = 4 * 60 * 1000;
const MAX_FAILURES: u32 = 10;

#[derive(Clone)]
pub struct Player {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    events: EventBus,
    fs: Arc<dyn LibraryFs>,
    engine: Arc<dyn PlaybackEngine>,
    media: Arc<dyn MediaControls>,
    settings: Settings,
    /// Where catalog tracks come from.
    cache: OnceLock<Cache>,
    state: Mutex<State>,
}

/// The source the engine will continue into.
struct Preload {
    ticket: u64,
    entry_id: String,
}

/// One hearing of a track, for the play history.
struct Play {
    entry: Entry,
    row: Option<i64>,
    listened_ms: u64,
}

struct State {
    queue: Queue,
    status: PlayerStatus,
    position_ms: u64,
    duration_ms: Option<u64>,
    volume: f32,
    muted: bool,
    /// The id of the source the engine plays. Nothing is loaded after a
    /// restart, a stop or an error.
    loaded: Option<u64>,
    preload: Option<Preload>,
    play: Option<Play>,
    tickets: u64,
    /// Entries in a row that could not be played.
    failures: u32,
    saved: Instant,
    announced: Option<String>,
}

impl State {
    fn levels(&self) -> Levels {
        Levels {
            position_ms: self.position_ms,
            volume: self.volume,
            muted: self.muted,
        }
    }

    fn gain(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume }
    }

    /// The status when nothing plays.
    fn at_rest(&self) -> PlayerStatus {
        if self.queue.entries.is_empty() {
            PlayerStatus::Stopped
        } else {
            PlayerStatus::Paused
        }
    }
}

fn skipped(code: &str, track: &Track, reason: &str) -> AppError {
    AppError::new(code, format!("Skipped “{}”. {reason}", track.title))
}

fn unavailable() -> AppError {
    AppError::new("PLAY_UNAVAILABLE", "That track is unavailable.")
}

fn no_file() -> AppError {
    AppError::new("TRACK_NO_FILE", "That track has no file on this device.")
}

/// The linear factor a ReplayGain tag asks for, limited so peaks do not clip.
fn replay_gain(json: &str) -> Option<f32> {
    let tags: Value = serde_json::from_str(json).ok()?;
    let number = |key: &str| -> Option<f32> {
        let text = tags.get(key)?.as_str()?.trim();
        let value = text.split_whitespace().next()?.parse::<f32>().ok()?;
        value.is_finite().then_some(value)
    };
    let decibels = number("trackGain")?.clamp(-30.0, 30.0);
    let gain = 10f32.powf(decibels / 20.0);
    Some(match number("trackPeak") {
        Some(peak) if peak > 0.0 => gain.min(1.0 / peak),
        _ => gain,
    })
}

impl Player {
    /// Restores the queue, paused where it was.
    pub fn new(
        db: Database,
        events: EventBus,
        fs: Arc<dyn LibraryFs>,
        engine: Arc<dyn PlaybackEngine>,
        media: Arc<dyn MediaControls>,
        settings: Settings,
    ) -> Result<Self> {
        let (queue, levels) = store::load(&db)?;
        let mut state = State {
            status: PlayerStatus::Stopped,
            position_ms: levels.position_ms,
            duration_ms: queue.current().and_then(|entry| entry.track.duration_ms),
            volume: levels.volume,
            muted: levels.muted,
            loaded: None,
            preload: None,
            play: None,
            tickets: 0,
            failures: 0,
            saved: Instant::now(),
            announced: None,
            queue,
        };
        state.status = state.at_rest();
        engine.set_volume(state.gain());
        let player = Self {
            inner: Arc::new(Inner {
                db,
                events,
                fs,
                engine,
                media,
                settings,
                cache: OnceLock::new(),
                state: Mutex::new(state),
            }),
        };
        // The last run stopped during a Jam: bring the regular queue back.
        if player.state().queue.mode == QueueMode::JamHost {
            player.leave_mode()?;
        } else {
            player.announce(&mut player.state());
        }
        Ok(player)
    }

    /// Lets catalog tracks be played.
    pub fn set_cache(&self, cache: Cache) {
        let _ = self.inner.cache.set(cache);
    }

    /// Handles engine events on their own thread until the sender is dropped.
    pub fn listen(&self, events: Receiver<EngineEvent>) -> std::io::Result<()> {
        let player = self.clone();
        std::thread::Builder::new()
            .name("melody-player".into())
            .spawn(move || {
                for event in events {
                    player.handle(event);
                }
            })?;
        Ok(())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // Reading

    pub fn snapshot(&self) -> PlayerState {
        let state = self.state();
        self.describe(&state)
    }

    /// The tracks played most recently, from the play history.
    pub fn recently_played(&self) -> Result<Vec<Track>> {
        self.inner.db.read(store::recently_played)
    }

    pub fn queue_state(&self) -> Result<QueueState> {
        let state = self.state();
        let found = self
            .inner
            .db
            .read(|connection| resolve::resolve(connection, &state.queue.entries))?;
        let entries = state
            .queue
            .entries
            .iter()
            .zip(found)
            .map(|(entry, found)| QueueItem {
                entry_id: entry.id.clone(),
                track: resolve::current_track(entry, found),
            })
            .collect();
        Ok(QueueState {
            entries,
            current_index: state.queue.current as u32,
            shuffle: state.queue.shuffle,
            repeat: state.queue.repeat,
            mode: state.queue.mode,
        })
    }

    fn item(&self, entry: &Entry) -> QueueItem {
        let found = self
            .inner
            .db
            .read(|connection| resolve::resolve(connection, std::slice::from_ref(entry)))
            .ok()
            .and_then(|mut found| found.pop().flatten());
        QueueItem {
            entry_id: entry.id.clone(),
            track: resolve::current_track(entry, found),
        }
    }

    fn describe(&self, state: &State) -> PlayerState {
        PlayerState {
            status: state.status,
            current: state.queue.current().map(|entry| self.item(entry)),
            position_ms: state.position_ms,
            duration_ms: state.duration_ms,
            volume: state.volume,
            muted: state.muted,
            shuffle: state.queue.shuffle,
            repeat: state.queue.repeat,
        }
    }

    // Announcing and saving

    fn announce(&self, state: &mut State) {
        let described = self.describe(state);
        let current = described.current.as_ref().map(|item| item.entry_id.clone());
        if current != state.announced {
            state.announced = current;
            self.inner.events.emit(CoreEvent::TrackChanged(
                described.current.clone().map(Box::new),
            ));
            if let Some(item) = &described.current {
                self.inner.media.set_metadata(&NowPlaying {
                    title: item.track.title.clone(),
                    artist: item.track.artist.clone(),
                    album: item.track.album.clone(),
                    duration_ms: item.track.duration_ms,
                });
            }
        }
        self.inner.media.set_state(match state.status {
            PlayerStatus::Playing => PlaybackState::Playing,
            PlayerStatus::Paused => PlaybackState::Paused,
            PlayerStatus::Stopped => PlaybackState::Stopped,
        });
        self.inner
            .events
            .emit(CoreEvent::PlayerState(Box::new(described)));
    }

    fn announce_position(&self, state: &State) {
        self.inner
            .events
            .emit(CoreEvent::PlayerPosition(PlayerPosition {
                position_ms: state.position_ms,
                duration_ms: state.duration_ms,
            }));
    }

    fn notify(&self, error: AppError) {
        self.inner.events.emit(CoreEvent::PlayerError(error));
    }

    /// Saves position, volume and modes.
    fn save(&self, state: &mut State) {
        state.saved = Instant::now();
        if let Err(error) = store::save_state(&self.inner.db, &state.queue, state.levels()) {
            tracing::error!(%error, "could not save the player state");
        }
    }

    fn save_queue(&self, state: &mut State) {
        state.saved = Instant::now();
        if let Err(error) = store::save(&self.inner.db, &state.queue, state.levels()) {
            tracing::error!(%error, "could not save the queue");
        }
    }

    /// After the entries changed: keep the engine's successor right, save and
    /// tell the UI.
    fn queue_changed(&self, state: &mut State) {
        self.check_preload(state);
        self.save_queue(state);
        self.announce(state);
        self.inner.events.emit(CoreEvent::QueueChanged);
    }

    // Files

    /// The file that holds a track on this device: a local file, or the
    /// offline copy of a source's track.
    pub fn track_file(&self, track_id: &str) -> Result<FileRef> {
        let found = self
            .inner
            .db
            .read(|connection| resolve::by_ids(connection, [track_id]))?
            .remove(track_id)
            .ok_or_else(no_file)?;
        match &found.location {
            Location::File { folder, rel_path } => {
                let file = self.inner.fs.file(folder, rel_path);
                self.inner.fs.stat(&file).map_err(|_| no_file())?;
                Ok(file)
            }
            // Only a copy the listener may play is shown.
            Location::Source { .. } if found.track.availability == Availability::Cached => {
                let cache = self.inner.cache.get().ok_or_else(no_file)?;
                let path = cache.copy_of(track_id)?.ok_or_else(no_file)?;
                Ok(FileRef(path.to_string_lossy().into_owned()))
            }
            Location::Source { .. } => Err(no_file()),
        }
    }

    /// The audio of the file [`Player::track_file`] names, and its extension.
    pub fn track_audio(&self, track_id: &str) -> Result<(Box<dyn MediaSource>, Option<String>)> {
        let file = self.track_file(track_id)?;
        let extension = Path::new(&file.0)
            .extension()
            .map(|extension| extension.to_string_lossy().to_lowercase());
        let reader = self.inner.fs.open(&file).map_err(|_| no_file())?;
        Ok((reader, extension))
    }

    // Driving the engine

    fn source(&self, state: &mut State, entry: &Entry) -> Result<(Source, Option<u64>)> {
        let found = self
            .inner
            .db
            .read(|connection| resolve::resolve(connection, std::slice::from_ref(entry)))?
            .pop()
            .flatten()
            .filter(|found| found.track.availability.playable());
        let missing = || skipped("PLAY_UNAVAILABLE", &entry.track, "It is unavailable.");
        let found = found.ok_or_else(missing)?;
        let (reader, extension, stream) = match &found.location {
            Location::File { folder, rel_path } => {
                let file = self.inner.fs.file(folder, rel_path);
                let reader = self.inner.fs.open(&file).map_err(|_| missing())?;
                let extension = Path::new(rel_path)
                    .extension()
                    .map(|extension| extension.to_string_lossy().to_lowercase());
                (reader, extension, None)
            }
            Location::Source {
                source_id,
                stream_url,
                extension,
            } => {
                let cache = self.inner.cache.get().ok_or_else(missing)?;
                let opened = cache
                    .open(&found.track.id, source_id, stream_url)
                    .map_err(|_| missing())?;
                (opened.reader, extension.clone(), opened.stream)
            }
        };
        let normalise = self
            .inner
            .settings
            .get_all()
            .is_ok_and(|settings| settings["playback.replayGain"] == Value::Bool(true));
        let gain = found
            .replaygain_json
            .as_deref()
            .filter(|_| normalise)
            .and_then(replay_gain)
            .unwrap_or(1.0);
        state.tickets += 1;
        let source = Source {
            id: state.tickets,
            reader,
            extension,
            gain,
            stream,
        };
        Ok((source, found.track.duration_ms))
    }

    /// Loads the current entry, skipping over any that cannot be opened.
    fn start(&self, state: &mut State, playing: bool, mut position_ms: u64) {
        self.finish_play(state, false);
        loop {
            let Some(entry) = state.queue.current().cloned() else {
                return self.halt(state);
            };
            match self.source(state, &entry) {
                Ok((source, duration_ms)) => {
                    state.loaded = Some(source.id);
                    state.preload = None;
                    state.position_ms = position_ms;
                    state.duration_ms = duration_ms;
                    state.status = if playing {
                        PlayerStatus::Playing
                    } else {
                        PlayerStatus::Paused
                    };
                    state.play = Some(Play {
                        entry,
                        row: None,
                        listened_ms: 0,
                    });
                    self.inner.engine.load(source, position_ms, playing);
                    return;
                }
                Err(error) => {
                    if !self.skip(state, error) {
                        return;
                    }
                    position_ms = 0;
                }
            }
        }
    }

    /// Reports why the current entry failed and moves to the next. `false` when
    /// there is nothing further to try.
    fn skip(&self, state: &mut State, error: AppError) -> bool {
        self.notify(error);
        state.failures += 1;
        if state.failures >= MAX_FAILURES {
            self.notify(AppError::new(
                "PLAY_STOPPED",
                "Playback stopped: too many tracks in a row could not be played.",
            ));
            self.halt(state);
            return false;
        }
        match state.queue.next_index(true) {
            Some(index) if index != state.queue.current => {
                state.queue.current = index;
                true
            }
            _ => {
                self.halt(state);
                false
            }
        }
    }

    /// Stops, leaving the current entry at its start.
    fn halt(&self, state: &mut State) {
        self.unload(state);
        state.failures = 0;
        state.status = state.at_rest();
    }

    fn unload(&self, state: &mut State) {
        self.finish_play(state, false);
        self.inner.engine.stop();
        state.loaded = None;
        state.preload = None;
        state.position_ms = 0;
        state.duration_ms = state
            .queue
            .current()
            .and_then(|entry| entry.track.duration_ms);
    }

    /// Discards a successor that is no longer what comes next.
    fn check_preload(&self, state: &mut State) {
        let expected = state
            .queue
            .next_index(false)
            .map(|index| &state.queue.entries[index].id);
        if state
            .preload
            .as_ref()
            .is_some_and(|preload| Some(&preload.entry_id) != expected)
        {
            self.inner.engine.preload(None);
            state.preload = None;
        }
    }

    fn prepare_next(&self, state: &mut State) {
        let ending = state
            .duration_ms
            .is_none_or(|duration| duration.saturating_sub(state.position_ms) <= PRELOAD_MS);
        let gapless = self
            .inner
            .settings
            .get_all()
            .is_ok_and(|settings| settings["playback.gapless"] == Value::Bool(true));
        if state.preload.is_some() || state.status != PlayerStatus::Playing || !ending || !gapless {
            return;
        }
        let Some(index) = state.queue.next_index(false) else {
            return;
        };
        let entry = state.queue.entries[index].clone();
        // One that cannot be opened is remembered, not retried, and reported
        // when its turn comes.
        let ticket = match self.source(state, &entry) {
            Ok((source, _)) => {
                let ticket = source.id;
                self.inner.engine.preload(Some(source));
                ticket
            }
            Err(_) => 0,
        };
        state.preload = Some(Preload {
            ticket,
            entry_id: entry.id,
        });
    }

    // History

    fn count_play(&self, state: &mut State, listened_ms: u64) {
        let duration = state.duration_ms;
        let Some(play) = &mut state.play else { return };
        play.listened_ms = listened_ms;
        let threshold = duration
            .filter(|duration| *duration > 0)
            .map_or(COUNTS_AFTER_MS, |duration| {
                (duration / 2).min(COUNTS_AFTER_MS)
            });
        if play.row.is_none() && listened_ms >= threshold {
            match store::add_play(&self.inner.db, &play.entry, listened_ms) {
                Ok(row) => {
                    play.row = Some(row);
                    self.inner.events.emit(CoreEvent::HistoryChanged);
                }
                Err(error) => tracing::error!(%error, "could not record a play"),
            }
        }
    }

    fn finish_play(&self, state: &mut State, completed: bool) {
        if let Some(play) = state.play.take()
            && let Some(row) = play.row
            && let Err(error) = store::finish_play(&self.inner.db, row, play.listened_ms, completed)
        {
            tracing::error!(%error, "could not record a play");
        }
    }

    // Engine events

    pub fn handle(&self, event: EngineEvent) {
        let state = &mut *self.state();
        let loaded = state.loaded;
        match event {
            EngineEvent::Started { id, duration_ms } if loaded == Some(id) => {
                state.failures = 0;
                state.duration_ms = duration_ms.or(state.duration_ms);
                self.save(state);
                self.announce(state);
            }
            EngineEvent::Position {
                id,
                position_ms,
                listened_ms,
            } if loaded == Some(id) => {
                state.position_ms = position_ms;
                self.announce_position(state);
                self.count_play(state, listened_ms);
                self.prepare_next(state);
                if state.saved.elapsed() >= SAVE_EVERY {
                    self.save(state);
                }
            }
            EngineEvent::Ended {
                id,
                listened_ms,
                next,
            } if loaded == Some(id) => {
                self.count_play(state, listened_ms);
                self.finish_play(state, true);
                self.advance(state, next);
                self.save(state);
                self.announce(state);
                self.inner.events.emit(CoreEvent::QueueChanged);
            }
            EngineEvent::Failed { id, message } => {
                if let Some(preload) = &mut state.preload
                    && preload.ticket == id
                {
                    preload.ticket = 0;
                } else if loaded == Some(id) {
                    let playing = state.status == PlayerStatus::Playing;
                    if let Some(entry) = state.queue.current() {
                        let error = skipped("PLAY_DECODE", &entry.track, &message);
                        if self.skip(state, error) {
                            self.start(state, playing, 0);
                        }
                        self.save(state);
                        self.announce(state);
                        self.inner.events.emit(CoreEvent::QueueChanged);
                    }
                }
            }
            EngineEvent::Interrupted { message } => {
                state.status = state.at_rest();
                if let Some(message) = message {
                    self.notify(AppError::new("PLAY_OUTPUT", message).retryable());
                }
                self.save(state);
                self.announce(state);
            }
            // About a source that has since been replaced.
            _ => {}
        }
    }

    /// The current source was heard to its end.
    fn advance(&self, state: &mut State, next: Option<(u64, Option<u64>)>) {
        // Did the engine carry on into what should come next?
        if let Some((ticket, duration_ms)) = next
            && let Some(preload) = state.preload.take()
            && preload.ticket == ticket
            && let Ok(index) = state.queue.position_of(&preload.entry_id)
        {
            let entry = state.queue.entries[index].clone();
            state.queue.current = index;
            state.loaded = Some(ticket);
            state.position_ms = 0;
            state.duration_ms = duration_ms.or(entry.track.duration_ms);
            state.failures = 0;
            state.play = Some(Play {
                entry,
                row: None,
                listened_ms: 0,
            });
            return;
        }
        // A seek to the very end while paused moves on, still paused.
        let playing = state.status == PlayerStatus::Playing;
        match state.queue.next_index(false) {
            Some(index) => {
                state.queue.current = index;
                self.start(state, playing, 0);
            }
            None => self.halt(state),
        }
    }

    // Controls

    pub fn play(&self) {
        let state = &mut *self.state();
        if state.status == PlayerStatus::Playing || state.queue.entries.is_empty() {
            return;
        }
        if state.loaded.is_some() {
            self.inner.engine.play();
            state.status = PlayerStatus::Playing;
        } else {
            state.failures = 0;
            let position_ms = state.position_ms;
            self.start(state, true, position_ms);
        }
        self.announce(state);
    }

    pub fn pause(&self) {
        let state = &mut *self.state();
        if state.status != PlayerStatus::Playing {
            return;
        }
        self.inner.engine.pause();
        state.status = PlayerStatus::Paused;
        self.announce(state);
        self.save(state);
    }

    pub fn toggle(&self) {
        let playing = self.state().status == PlayerStatus::Playing;
        if playing { self.pause() } else { self.play() }
    }

    pub fn next(&self) {
        let state = &mut *self.state();
        if state.queue.entries.is_empty() {
            return;
        }
        state.failures = 0;
        match state.queue.next_index(true) {
            Some(index) => {
                state.queue.current = index;
                self.start(state, true, 0);
            }
            None => self.halt(state),
        }
        self.save(state);
        self.announce(state);
        self.inner.events.emit(CoreEvent::QueueChanged);
    }

    pub fn previous(&self) {
        let state = &mut *self.state();
        if state.queue.entries.is_empty() {
            return;
        }
        match state.queue.previous_index() {
            Some(index) if state.position_ms <= RESTART_AFTER_MS => {
                state.queue.current = index;
                state.failures = 0;
                self.start(state, true, 0);
                self.save(state);
                self.announce(state);
                self.inner.events.emit(CoreEvent::QueueChanged);
            }
            _ => self.seek_in(state, 0),
        }
    }

    pub fn seek(&self, position_ms: u64) {
        self.seek_in(&mut self.state(), position_ms);
    }

    fn seek_in(&self, state: &mut State, position_ms: u64) {
        if state.queue.entries.is_empty() {
            return;
        }
        let position_ms = state
            .duration_ms
            .map_or(position_ms, |duration| position_ms.min(duration));
        state.position_ms = position_ms;
        if state.loaded.is_some() {
            self.inner.engine.seek(position_ms);
        }
        self.announce_position(state);
        self.save(state);
    }

    pub fn set_volume(&self, volume: f32) {
        let state = &mut *self.state();
        if volume.is_finite() {
            state.volume = volume.clamp(0.0, 1.0);
            state.muted = false;
        }
        self.inner.engine.set_volume(state.gain());
        self.announce(state);
        self.save(state);
    }

    pub fn set_muted(&self, muted: bool) {
        let state = &mut *self.state();
        state.muted = muted;
        self.inner.engine.set_volume(state.gain());
        self.announce(state);
        self.save(state);
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        let state = &mut *self.state();
        state.queue.repeat = repeat;
        self.check_preload(state);
        self.announce(state);
        self.save(state);
    }

    pub fn set_shuffle(&self, shuffle: bool) {
        let state = &mut *self.state();
        state.queue.set_shuffle(shuffle);
        self.queue_changed(state);
    }

    pub fn command(&self, command: MediaCommand) {
        match command {
            MediaCommand::Play => self.play(),
            MediaCommand::Pause | MediaCommand::Stop => self.pause(),
            MediaCommand::Toggle => self.toggle(),
            MediaCommand::Next => self.next(),
            MediaCommand::Previous => self.previous(),
        }
    }

    /// Saves where playback is, before the app exits.
    pub fn shutdown(&self) {
        let state = &mut *self.state();
        self.finish_play(state, false);
        self.save(state);
    }

    // The queue

    fn expand(&self, scope: &PlayScope) -> Result<Vec<String>> {
        let ids = self
            .inner
            .db
            .read(|connection| resolve::expand(connection, scope))?;
        if ids.is_empty() {
            return Err(AppError::new(
                "QUEUE_NOTHING_TO_PLAY",
                "There are no tracks here to play.",
            ));
        }
        Ok(ids)
    }

    /// The entries for the keys `expand` returned, each with its key.
    fn entries(&self, scope: &PlayScope, keys: &[String]) -> Result<Vec<(String, Entry)>> {
        let tracks = self
            .inner
            .db
            .read(|connection| resolve::tracks_for(connection, scope, keys))?;
        let added_at = now_ms();
        Ok(tracks
            .into_iter()
            .map(|(key, track)| (key, Entry::new(track, added_at)))
            .collect())
    }

    /// Plays from a list. `start` is the track the user picked; `shuffle` is a
    /// shuffle action. In add mode the queue grows instead of being replaced.
    pub fn queue_play(&self, scope: &PlayScope, start: Option<&str>, shuffle: bool) -> Result<()> {
        let mut ids = self.expand(scope)?;
        let mut first = 0;
        if let Some(start) = start {
            first = ids.iter().position(|id| id == start).ok_or_else(|| {
                AppError::new("LIB_TRACK_NOT_FOUND", "That track is not in the library.")
            })?;
            let playable = self
                .entries(scope, std::slice::from_ref(&ids[first]))?
                .first()
                .is_some_and(|(_, entry)| entry.track.availability.playable());
            if !playable {
                return Err(unavailable());
            }
        }
        let add = self.inner.settings.get_all()?["playback.queueBehaviour"] == "add";
        let state = &mut *self.state();
        state.failures = 0;

        if add {
            if start.is_some() && !shuffle {
                ids = vec![ids.swap_remove(first)];
            } else if shuffle {
                fastrand::shuffle(&mut ids);
            }
            let idle = state.status != PlayerStatus::Playing;
            let at = state.queue.entries.len();
            ids.truncate(MAX_ENTRIES.saturating_sub(at).max(1));
            let entries = self.entries(scope, &ids)?;
            state
                .queue
                .append(entries.into_iter().map(|(_, entry)| entry).collect())?;
            if shuffle {
                state.queue.shuffle = true;
            }
            if idle {
                state.queue.current = at;
                self.start(state, true, 0);
            }
        } else {
            if shuffle {
                if ids.len() > MAX_ENTRIES {
                    // A random 10,000, still in the list's order.
                    let mut chosen: Vec<usize> = (0..ids.len()).collect();
                    fastrand::shuffle(&mut chosen);
                    chosen.truncate(MAX_ENTRIES);
                    if start.is_some() && !chosen.contains(&first) {
                        chosen[0] = first;
                    }
                    chosen.sort_unstable();
                    first = chosen.binary_search(&first).unwrap_or(0);
                    ids = chosen.into_iter().map(|i| ids[i].clone()).collect();
                }
                if start.is_none() {
                    first = fastrand::usize(..ids.len());
                }
            } else if ids.len() > MAX_ENTRIES {
                ids = ids.split_off(first);
                ids.truncate(MAX_ENTRIES);
                first = 0;
            }
            let chosen = ids[first].clone();
            let entries = self.entries(scope, &ids)?;
            let first = entries
                .iter()
                .position(|(key, _)| *key == chosen)
                .unwrap_or(0);
            if shuffle {
                state.queue.shuffle = true;
            }
            let entries = entries.into_iter().map(|(_, entry)| entry).collect();
            state.queue.replace(entries, first);
            self.start(state, true, 0);
        }
        self.save_queue(state);
        self.announce(state);
        self.inner.events.emit(CoreEvent::QueueChanged);
        Ok(())
    }

    fn insert(&self, scope: &PlayScope, next: bool) -> Result<()> {
        let entries = self
            .entries(scope, &self.expand(scope)?)?
            .into_iter()
            .map(|(_, entry)| entry)
            .collect();
        let state = &mut *self.state();
        if next {
            state.queue.play_next(entries)?;
        } else {
            state.queue.append(entries)?;
        }
        if state.status == PlayerStatus::Stopped {
            state.duration_ms = state
                .queue
                .current()
                .and_then(|entry| entry.track.duration_ms);
            state.status = state.at_rest();
        }
        self.queue_changed(state);
        Ok(())
    }

    pub fn queue_add(&self, scope: &PlayScope) -> Result<()> {
        self.insert(scope, false)
    }

    pub fn queue_play_next(&self, scope: &PlayScope) -> Result<()> {
        self.insert(scope, true)
    }

    pub fn queue_play_entry(&self, entry_id: &str) -> Result<()> {
        let state = &mut *self.state();
        let index = state.queue.position_of(entry_id)?;
        if !self
            .item(&state.queue.entries[index])
            .track
            .availability
            .playable()
        {
            return Err(unavailable());
        }
        state.queue.current = index;
        state.failures = 0;
        self.start(state, true, 0);
        self.save(state);
        self.announce(state);
        self.inner.events.emit(CoreEvent::QueueChanged);
        Ok(())
    }

    pub fn queue_move(&self, entry_id: &str, to: usize) -> Result<()> {
        let state = &mut *self.state();
        state.queue.move_to(entry_id, to)?;
        self.queue_changed(state);
        Ok(())
    }

    pub fn queue_remove(&self, entry_id: &str) -> Result<()> {
        let state = &mut *self.state();
        let playing = state.status == PlayerStatus::Playing;
        match state.queue.remove(entry_id)? {
            Removed::Other => {}
            Removed::Current if playing => self.start(state, true, 0),
            Removed::Current => {
                self.unload(state);
                state.status = state.at_rest();
            }
            Removed::CurrentAtEnd | Removed::Emptied => self.halt(state),
        }
        self.queue_changed(state);
        Ok(())
    }

    pub fn queue_clear(&self) {
        let state = &mut *self.state();
        state.queue.clear();
        self.halt(state);
        self.queue_changed(state);
    }

    /// The queue's entries in play order, to be saved as a playlist.
    pub(crate) fn queue_for_playlist(&self) -> Vec<(queue::MediaRef, Track)> {
        self.state()
            .queue
            .entries
            .iter()
            .map(|entry| (entry.media.clone(), entry.track.clone()))
            .collect()
    }

    // Modes

    /// Sets the regular queue aside for an empty one in `mode`.
    pub fn enter_mode(&self, mode: QueueMode) -> Result<()> {
        let state = &mut *self.state();
        store::save_snapshot(&self.inner.db, &state.queue, state.position_ms)?;
        state.queue = Queue {
            mode,
            ..Queue::default()
        };
        self.halt(state);
        self.queue_changed(state);
        Ok(())
    }

    /// Brings back the queue that `enter_mode` set aside, paused.
    pub fn leave_mode(&self) -> Result<()> {
        let state = &mut *self.state();
        let (queue, position_ms) = store::take_snapshot(&self.inner.db)?.unwrap_or_default();
        state.queue = Queue::default();
        self.halt(state);
        state.queue = Queue {
            mode: QueueMode::Queue,
            ..queue
        };
        state.position_ms = position_ms;
        state.duration_ms = state
            .queue
            .current()
            .and_then(|entry| entry.track.duration_ms);
        state.status = state.at_rest();
        self.queue_changed(state);
        Ok(())
    }
}
