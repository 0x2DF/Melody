//! The player against a recording engine and a library inserted directly.

use crate::model::Availability;
use std::collections::HashSet;
use std::io::Cursor;
use std::sync::mpsc::Sender;

use serde_json::json;

use super::*;
use crate::platform::{FileEntry, FileRef, FileStat, FolderRef, FsEvent, MediaSource, WatchHandle};

#[derive(Debug, PartialEq)]
enum Did {
    Load {
        id: u64,
        file: String,
        start_ms: u64,
        playing: bool,
    },
    Preload(Option<String>),
    Play,
    Pause,
    Seek(u64),
    Stop,
}

/// Records commands. A source's bytes are its file name, so loads can be named.
#[derive(Default)]
struct FakeEngine {
    did: Mutex<Vec<Did>>,
    ids: Mutex<Vec<(String, u64)>>,
    volume: Mutex<f32>,
}

fn name_of(source: &mut Source) -> String {
    let mut name = String::new();
    source.reader.read_to_string(&mut name).unwrap();
    name
}

impl FakeEngine {
    fn push(&self, did: Did) {
        self.did.lock().unwrap().push(did);
    }

    fn take(&self) -> Vec<Did> {
        std::mem::take(&mut self.did.lock().unwrap())
    }

    /// The ticket of the latest load or preload of a file.
    fn ticket(&self, file: &str) -> u64 {
        let ids = self.ids.lock().unwrap();
        ids.iter().rev().find(|(name, _)| name == file).unwrap().1
    }
}

impl PlaybackEngine for FakeEngine {
    fn load(&self, mut source: Source, start_ms: u64, playing: bool) {
        let file = name_of(&mut source);
        self.ids.lock().unwrap().push((file.clone(), source.id));
        self.push(Did::Load {
            id: source.id,
            file,
            start_ms,
            playing,
        });
    }
    fn preload(&self, source: Option<Source>) {
        let file = source.map(|mut source| {
            let file = name_of(&mut source);
            self.ids.lock().unwrap().push((file.clone(), source.id));
            file
        });
        self.push(Did::Preload(file));
    }
    fn play(&self) {
        self.push(Did::Play);
    }
    fn pause(&self) {
        self.push(Did::Pause);
    }
    fn seek(&self, position_ms: u64) {
        self.push(Did::Seek(position_ms));
    }
    fn set_volume(&self, volume: f32) {
        *self.volume.lock().unwrap() = volume;
    }
    fn stop(&self) {
        self.push(Did::Stop);
    }
}

#[derive(Default)]
struct FakeFs {
    unreadable: Mutex<HashSet<String>>,
}

impl LibraryFs for FakeFs {
    fn canonical(&self, root: &FolderRef) -> Result<String> {
        Ok(root.0.clone())
    }
    fn walk(&self, _: &FolderRef) -> Result<Box<dyn Iterator<Item = Result<FileEntry>>>> {
        Ok(Box::new(std::iter::empty()))
    }
    fn file(&self, _: &FolderRef, rel_path: &str) -> FileRef {
        FileRef(rel_path.into())
    }
    fn open(&self, file: &FileRef) -> Result<Box<dyn MediaSource>> {
        if self.unreadable.lock().unwrap().contains(&file.0) {
            return Err(AppError::new("IO_ERROR", "no"));
        }
        Ok(Box::new(Cursor::new(file.0.clone().into_bytes())))
    }
    fn stat(&self, _: &FileRef) -> Result<FileStat> {
        Ok(FileStat { size: 0, mtime: 0 })
    }
    fn watch(&self, _: &FolderRef, _: Sender<FsEvent>) -> Result<Option<WatchHandle>> {
        Ok(None)
    }
    fn is_reachable(&self, _: &FolderRef) -> bool {
        true
    }
}

struct NoMedia;

impl MediaControls for NoMedia {
    fn set_metadata(&self, _: &NowPlaying) {}
    fn set_state(&self, _: PlaybackState) {}
    fn on_command(&self, _: Box<dyn Fn(MediaCommand) + Send>) {}
}

struct Rig {
    player: Player,
    engine: Arc<FakeEngine>,
    fs: Arc<FakeFs>,
    db: Database,
    settings: Settings,
    events: tokio::sync::broadcast::Receiver<CoreEvent>,
    bus: EventBus,
    _dir: tempfile::TempDir,
}

const DURATION: u64 = 100_000;

fn add_track(db: &Database, id: &str) {
    let id = id.to_owned();
    db.write(move |connection| {
        connection.execute(
            "INSERT OR IGNORE INTO scan_folders (id, folder_ref, canonical_path, display_name, added_at)
             VALUES ('f', '/music', '/music', 'music', 0)",
            [],
        )?;
        connection.execute(
            "INSERT INTO files (id, folder_id, rel_path, canonical_path, size, mtime, indexed_at)
             VALUES (?1, 'f', ?1 || '.mp3', '/music/' || ?1, 1, 1, 0)",
            [&id],
        )?;
        connection.execute(
            "INSERT INTO tracks (id, file_id, origin, title, artist, listed_artist, album_id,
                 artist_id, title_fold, artist_fold, album_fold, track_key, duration_ms)
             VALUES (?1, ?1, 'library', ?1, 'A', 'A', 'al', 'ar', ?1, 'a', '', ?1, ?2)",
            rusqlite::params![id, DURATION],
        )?;
        Ok(())
    })
    .unwrap();
}

fn set_status(db: &Database, id: &str, status: &'static str) {
    let id = id.to_owned();
    db.write(move |connection| {
        Ok(connection.execute("UPDATE files SET status = ?2 WHERE id = ?1", [&id, status])?)
    })
    .unwrap();
}

fn player(rig_db: &Database, bus: &EventBus, engine: &Arc<FakeEngine>, fs: &Arc<FakeFs>) -> Player {
    Player::new(
        rig_db.clone(),
        bus.clone(),
        fs.clone(),
        engine.clone(),
        Arc::new(NoMedia),
        Settings::new(rig_db.clone(), bus.clone()),
    )
    .unwrap()
}

/// A library of tracks `a` to `e`.
fn rig() -> Rig {
    let (dir, db) = crate::db::temporary();
    for id in ["a", "b", "c", "d", "e"] {
        add_track(&db, id);
    }
    let bus = EventBus::new();
    let events = bus.subscribe();
    let engine = Arc::new(FakeEngine::default());
    let fs = Arc::new(FakeFs::default());
    Rig {
        player: player(&db, &bus, &engine, &fs),
        settings: Settings::new(db.clone(), bus.clone()),
        engine,
        fs,
        db,
        events,
        bus,
        _dir: dir,
    }
}

fn tracks(ids: &str) -> PlayScope {
    PlayScope::Tracks {
        ids: ids.split(' ').map(str::to_owned).collect(),
    }
}

impl Rig {
    fn play(&self, ids: &str, start: &str) {
        self.player
            .queue_play(&tracks(ids), Some(start), false)
            .unwrap();
    }

    fn queued(&self) -> String {
        let state = self.player.queue_state().unwrap();
        let ids: Vec<_> = state.entries.iter().map(|e| e.track.id.clone()).collect();
        ids.join(" ")
    }

    fn current(&self) -> String {
        self.player
            .snapshot()
            .current
            .map_or_else(String::new, |item| item.track.id)
    }

    fn entry(&self, index: usize) -> String {
        self.player.queue_state().unwrap().entries[index]
            .entry_id
            .clone()
    }

    fn at(&self, file: &str, position_ms: u64, listened_ms: u64) {
        let id = self.engine.ticket(file);
        self.player.handle(EngineEvent::Position {
            id,
            position_ms,
            listened_ms,
        });
    }

    fn ended(&self, file: &str, next: Option<&str>) {
        self.player.handle(EngineEvent::Ended {
            id: self.engine.ticket(file),
            listened_ms: DURATION,
            next: next.map(|next| (self.engine.ticket(next), Some(DURATION))),
        });
    }

    /// The files the engine was told to load.
    fn loads(&self) -> Vec<String> {
        self.engine
            .take()
            .into_iter()
            .filter_map(|did| match did {
                Did::Load { file, .. } => Some(file),
                _ => None,
            })
            .collect()
    }

    fn notices(&mut self) -> Vec<String> {
        let mut codes = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            if let CoreEvent::PlayerError(error) = event {
                codes.push(error.code);
            }
        }
        codes
    }

    fn history(&self) -> Vec<(String, u64, bool)> {
        self.db
            .read(|connection| {
                let mut statement = connection.prepare(
                    "SELECT track_key, ms_played, completed FROM play_history ORDER BY id",
                )?;
                let rows = statement.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            })
            .unwrap()
    }
}

#[test]
fn picking_a_track_replaces_the_queue_and_starts_there() {
    let rig = rig();
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Stopped);
    rig.play("a b c", "b");

    assert_eq!(rig.queued(), "a b c");
    assert_eq!(rig.current(), "b");
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Playing);
    assert_eq!(rig.loads(), ["b.mp3"]);
}

#[test]
fn in_add_mode_picking_appends_and_only_starts_when_idle() {
    let rig = rig();
    rig.settings
        .set("playback.queueBehaviour", json!("add"))
        .unwrap();
    rig.play("a b c", "b");
    assert_eq!(
        (rig.queued().as_str(), rig.loads()),
        ("b", vec!["b.mp3".into()])
    );

    rig.play("a b c", "c");
    assert_eq!(rig.queued(), "b c");
    assert!(rig.loads().is_empty(), "playback was interrupted");

    // A play action adds the whole list.
    rig.player.queue_play(&tracks("d e"), None, false).unwrap();
    assert_eq!(rig.queued(), "b c d e");
}

#[test]
fn shuffle_actions_turn_shuffle_on_and_keep_every_track() {
    let rig = rig();
    rig.player
        .queue_play(&tracks("a b c d e"), None, true)
        .unwrap();
    assert!(rig.player.snapshot().shuffle);
    assert_eq!(rig.player.queue_state().unwrap().current_index, 0);
    rig.player.set_shuffle(false);
    assert_eq!(rig.queued(), "a b c d e");
}

#[test]
fn the_next_track_is_prepared_near_the_end_and_taken_over_without_a_load() {
    let rig = rig();
    rig.play("a b c", "a");
    rig.engine.take();

    rig.at("a.mp3", 80_000, 1_000);
    assert!(rig.engine.take().is_empty());
    rig.at("a.mp3", 90_000, 2_000);
    rig.at("a.mp3", 91_000, 3_000);
    assert_eq!(rig.engine.take(), [Did::Preload(Some("b.mp3".into()))]);

    rig.ended("a.mp3", Some("b.mp3"));
    assert_eq!(rig.current(), "b");
    assert!(rig.loads().is_empty());
}

#[test]
fn without_gapless_the_next_track_is_loaded_at_the_end() {
    let rig = rig();
    rig.settings.set("playback.gapless", json!(false)).unwrap();
    rig.play("a b", "a");
    rig.engine.take();
    rig.at("a.mp3", 99_000, 1_000);
    assert!(rig.engine.take().is_empty());
    rig.ended("a.mp3", None);
    assert_eq!(rig.loads(), ["b.mp3"]);
}

#[test]
fn a_queue_change_that_alters_the_next_track_discards_the_preload() {
    let rig = rig();
    rig.play("a b c", "a");
    rig.at("a.mp3", 95_000, 1_000);
    rig.engine.take();

    // Adding at the end changes nothing that comes next.
    rig.player.queue_add(&tracks("d")).unwrap();
    assert!(rig.engine.take().is_empty());

    rig.player.queue_play_next(&tracks("e")).unwrap();
    assert_eq!(rig.engine.take(), [Did::Preload(None)]);
    rig.at("a.mp3", 96_000, 2_000);
    assert_eq!(rig.engine.take(), [Did::Preload(Some("e.mp3".into()))]);

    // The engine took over with a successor that is no longer next.
    rig.player.queue_remove(&rig.entry(1)).unwrap();
    rig.engine.take();
    rig.ended("a.mp3", Some("e.mp3"));
    assert_eq!(rig.loads(), ["b.mp3"]);
}

#[test]
fn reaching_the_end_while_paused_moves_on_without_playing() {
    let rig = rig();
    rig.play("a b", "a");
    rig.player.pause();
    rig.engine.take();
    rig.ended("a.mp3", None);
    assert!(matches!(
        rig.engine.take().as_slice(),
        [Did::Load { playing: false, .. }]
    ));
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Paused);
}

#[test]
fn repeat_modes_decide_what_follows() {
    let rig = rig();
    rig.play("a b", "b");
    rig.engine.take();
    rig.ended("b.mp3", None);
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Paused);
    assert_eq!(
        (rig.current().as_str(), rig.player.snapshot().position_ms),
        ("b", 0)
    );

    rig.player.set_repeat(Repeat::All);
    rig.player.play();
    rig.engine.take();
    rig.ended("b.mp3", None);
    assert_eq!(rig.loads(), ["a.mp3"]);

    rig.player.set_repeat(Repeat::One);
    rig.ended("a.mp3", None);
    assert_eq!(rig.loads(), ["a.mp3"]);
    rig.player.next();
    assert_eq!(rig.loads(), ["b.mp3"]);
}

#[test]
fn previous_restarts_a_track_that_is_under_way() {
    let rig = rig();
    rig.play("a b", "b");
    rig.at("b.mp3", 3_001, 3_001);
    rig.engine.take();
    rig.player.previous();
    assert_eq!(rig.engine.take(), [Did::Seek(0)]);

    rig.player.previous();
    assert_eq!(rig.loads(), ["a.mp3"]);
    // Nothing before the first entry.
    rig.player.previous();
    assert_eq!(rig.engine.take(), [Did::Seek(0)]);
}

#[test]
fn unplayable_entries_are_skipped_with_a_notice() {
    let mut rig = rig();
    set_status(&rig.db, "b", "unavailable");
    rig.fs.unreadable.lock().unwrap().insert("c.mp3".into());
    rig.play("a b c d", "a");
    rig.engine.take();

    rig.ended("a.mp3", None);
    assert_eq!(rig.loads(), ["d.mp3"]);
    assert_eq!(rig.notices(), ["PLAY_UNAVAILABLE", "PLAY_UNAVAILABLE"]);

    // A source the engine rejects is skipped too.
    rig.player.set_repeat(Repeat::All);
    rig.player.handle(EngineEvent::Failed {
        id: rig.engine.ticket("d.mp3"),
        message: "The file is damaged.".into(),
    });
    assert_eq!(rig.loads(), ["a.mp3"]);
    assert_eq!(rig.notices(), ["PLAY_DECODE"]);

    let error = rig
        .player
        .queue_play(&tracks("a b"), Some("b"), false)
        .unwrap_err();
    assert_eq!(error.code, "PLAY_UNAVAILABLE");
}

#[test]
fn playback_stops_after_ten_failures_in_a_row() {
    let mut rig = rig();
    rig.play("a b c d e", "a");
    rig.player.set_repeat(Repeat::All);
    rig.engine.take();
    for _ in 0..10 {
        let file = format!("{}.mp3", rig.current());
        rig.player.handle(EngineEvent::Failed {
            id: rig.engine.ticket(&file),
            message: "no".into(),
        });
    }
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Paused);
    assert_eq!(rig.notices().last().unwrap(), "PLAY_STOPPED");
}

#[test]
fn removing_entries_follows_the_current_entry_rules() {
    let rig = rig();
    rig.play("a b c", "b");
    rig.engine.take();

    rig.player.queue_remove(&rig.entry(1)).unwrap();
    assert_eq!(rig.loads(), ["c.mp3"]);
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Playing);

    rig.player.queue_remove(&rig.entry(1)).unwrap();
    assert_eq!(rig.engine.take(), [Did::Stop]);
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Paused);

    rig.player.queue_remove(&rig.entry(0)).unwrap();
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Stopped);
    assert!(rig.player.snapshot().current.is_none());
}

#[test]
fn adding_to_an_empty_queue_waits_to_be_played() {
    let rig = rig();
    rig.player.queue_add(&tracks("a b")).unwrap();
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Paused);
    assert!(rig.loads().is_empty());
    rig.player.toggle();
    assert_eq!(rig.loads(), ["a.mp3"]);
    rig.player.toggle();
    rig.player.toggle();
    assert_eq!(rig.engine.take(), [Did::Pause, Did::Play]);
}

#[test]
fn the_queue_position_and_volume_survive_a_restart() {
    let rig = rig();
    rig.player
        .queue_play(&tracks("a b c d e"), Some("c"), false)
        .unwrap();
    rig.player.set_shuffle(true);
    rig.player.set_repeat(Repeat::All);
    rig.player.set_volume(0.4);
    rig.player.set_muted(true);
    rig.player.seek(12_345);
    let order = rig.queued();
    rig.player.shutdown();

    let engine = Arc::new(FakeEngine::default());
    let again = player(&rig.db, &rig.bus, &engine, &rig.fs);
    let state = again.snapshot();
    assert_eq!(state.status, PlayerStatus::Paused);
    assert_eq!(state.current.unwrap().track.id, "c");
    assert_eq!(state.position_ms, 12_345);
    assert_eq!((state.volume, state.muted), (0.4, true));
    assert_eq!((state.shuffle, state.repeat), (true, Repeat::All));
    assert_eq!(*engine.volume.lock().unwrap(), 0.0);
    // Nothing is loaded until the listener asks for it.
    assert!(engine.take().is_empty());

    again.play();
    assert!(matches!(
        engine.take().as_slice(),
        [Did::Load {
            start_ms: 12_345,
            playing: true,
            ..
        }]
    ));
    let queue = again.queue_state().unwrap();
    let ids: Vec<_> = queue.entries.iter().map(|e| e.track.id.clone()).collect();
    assert_eq!(ids.join(" "), order);
    again.set_shuffle(false);
    let queue = again.queue_state().unwrap();
    assert_eq!(queue.current_index, 2);
}

#[test]
fn entries_follow_a_replaced_file_and_stay_listed_when_it_is_gone() {
    let rig = rig();
    rig.play("a b", "a");
    // `b` is deleted, and a copy with the same artist and title appears.
    rig.db
        .write(|c| Ok(c.execute("DELETE FROM files WHERE id = 'b'", [])?))
        .unwrap();
    let queue = rig.player.queue_state().unwrap();
    assert_eq!(queue.entries[1].track.title, "b");
    assert_eq!(
        queue.entries[1].track.availability,
        Availability::Unavailable
    );

    add_track(&rig.db, "copy");
    rig.db
        .write(|c| Ok(c.execute("UPDATE tracks SET track_key = 'b' WHERE id = 'copy'", [])?))
        .unwrap();
    rig.engine.take();
    rig.player.next();
    assert_eq!(rig.loads(), ["copy.mp3"]);
}

#[test]
fn a_local_track_names_its_file_only_while_the_library_holds_it() {
    let rig = rig();
    assert_eq!(rig.player.track_file("a").unwrap(), FileRef("a.mp3".into()));
    let error = rig.player.track_file("nope").unwrap_err();
    assert_eq!(error.code, "TRACK_NO_FILE");
}

#[test]
fn a_play_counts_after_half_the_track() {
    let rig = rig();
    rig.play("a b c", "a");
    rig.at("a.mp3", 49_000, 49_000);
    assert!(rig.history().is_empty());
    // Skipping ahead is not listening.
    rig.at("a.mp3", 99_000, 49_500);
    assert!(rig.history().is_empty());
    rig.at("a.mp3", 99_500, 50_000);
    assert_eq!(rig.history(), [("a".into(), 50_000, false)]);
    rig.ended("a.mp3", None);
    assert_eq!(rig.history(), [("a".into(), DURATION, true)]);
}

#[test]
fn a_jam_queue_is_set_aside_and_restored_even_after_a_crash() {
    let rig = rig();
    rig.play("a b c", "b");
    rig.player.seek(5_000);
    rig.player.enter_mode(QueueMode::JamHost).unwrap();
    assert_eq!(rig.queued(), "");
    rig.player.queue_add(&tracks("e")).unwrap();

    let engine = Arc::new(FakeEngine::default());
    let again = player(&rig.db, &rig.bus, &engine, &rig.fs);
    let queue = again.queue_state().unwrap();
    assert_eq!(queue.mode, QueueMode::Queue);
    assert_eq!(queue.entries.len(), 3);
    assert_eq!(again.snapshot().position_ms, 5_000);
}

#[test]
fn replay_gain_applies_only_when_enabled() {
    assert_eq!(
        replay_gain(r#"{"trackGain":"-6.0206 dB"}"#).map(|g| (g * 100.0).round()),
        Some(50.0)
    );
    let limited = replay_gain(r#"{"trackGain":"+12 dB","trackPeak":"0.8"}"#);
    assert_eq!(limited, Some(1.25));
    assert_eq!(replay_gain(r#"{"albumGain":"-3 dB"}"#), None);
    assert_eq!(replay_gain(r#"{"trackGain":"loud"}"#), None);
}

#[test]
fn scopes_expand_in_the_order_they_are_shown() {
    let rig = rig();
    let play = |scope: &PlayScope| {
        rig.player.queue_play(scope, None, false).unwrap();
        rig.queued()
    };
    assert_eq!(play(&PlayScope::Album { id: "al".into() }), "a b c d e");
    assert_eq!(
        play(&PlayScope::Folder {
            folder_id: "f".into(),
            path: String::new()
        }),
        "a b c d e"
    );
    assert_eq!(
        play(&PlayScope::Library {
            query: crate::model::TrackQuery {
                descending: true,
                ..Default::default()
            }
        }),
        "e d c b a"
    );
    let empty = PlayScope::Artist { id: "none".into() };
    let error = rig.player.queue_play(&empty, None, false).unwrap_err();
    assert_eq!(error.code, "QUEUE_NOTHING_TO_PLAY");
}

use crate::playlists::Playlists;

fn playlist_of(rig: &Rig, ids: &str) -> (Playlists, String) {
    let playlists = Playlists::new(rig.db.clone(), rig.bus.clone());
    let id = playlists.create("Mix", None).unwrap().id;
    playlists.add(&id, &tracks(ids), false).unwrap();
    (playlists, id)
}

#[test]
fn a_playlist_plays_with_repeats_and_keeps_entries_that_are_gone() {
    let rig = rig();
    let (playlists, id) = playlist_of(&rig, "a b a c");
    rig.db
        .write(|c| Ok(c.execute("DELETE FROM files WHERE id = 'c'", [])?))
        .unwrap();
    let scope = PlayScope::Playlist { id: id.clone() };
    let items = playlists.get(&id).unwrap().items;

    // The start is an entry, so the second `a` is the one that plays.
    rig.player
        .queue_play(&scope, Some(&items[2].id), false)
        .unwrap();
    assert_eq!(rig.queued(), "a b a c");
    assert_eq!(rig.player.queue_state().unwrap().current_index, 2);
    assert_eq!(rig.loads(), ["a.mp3"]);

    let queue = rig.player.queue_state().unwrap();
    assert_eq!(
        queue.entries[3].track.availability,
        Availability::Unavailable
    );
    // An entry that is gone cannot be picked, and is skipped when its turn comes.
    let error = rig
        .player
        .queue_play(&scope, Some(&items[3].id), false)
        .unwrap_err();
    assert_eq!(error.code, "PLAY_UNAVAILABLE");
    let mut rig = rig;
    rig.player.queue_play(&scope, None, false).unwrap();
    rig.player.queue_play_entry(&rig.entry(2)).unwrap();
    rig.engine.take();
    rig.player.next();
    assert_eq!(rig.notices(), ["PLAY_UNAVAILABLE"]);
    assert_eq!(rig.player.snapshot().status, PlayerStatus::Paused);
}

#[test]
fn the_queue_can_be_saved_as_a_playlist() {
    let rig = rig();
    rig.play("c a b", "a");
    let playlists = Playlists::new(rig.db.clone(), rig.bus.clone());
    let saved = playlists
        .create_from_queue(&rig.player, " Evening ")
        .unwrap();
    assert_eq!((saved.name.as_str(), saved.entry_count), ("Evening", 3));
    let items = playlists.get(&saved.id).unwrap().items;
    let ids: Vec<_> = items.iter().map(|item| item.track.id.as_str()).collect();
    assert_eq!(ids, ["c", "a", "b"]);

    rig.player.queue_clear();
    let error = playlists
        .create_from_queue(&rig.player, "Empty")
        .unwrap_err();
    assert_eq!(error.code, "PLAYLIST_NOTHING_TO_ADD");
    assert_eq!(playlists.list().unwrap().len(), 3);
}

#[test]
fn most_played_orders_by_plays_then_recency_and_stops_at_a_hundred() {
    let rig = rig();
    let play = |id: &str, at: i64| {
        let (id, media) = (
            id.to_owned(),
            json!({ "origin": "library", "fileId": id, "trackKey": id, "mbid": null, "durationMs": DURATION }),
        );
        rig.db
            .write(move |c| {
                Ok(c.execute(
                    "INSERT INTO play_history (track_key, ref_json, played_at, ms_played)
                     VALUES (?1, ?2, ?3, 60000)",
                    rusqlite::params![id, media.to_string(), at],
                )?)
            })
            .unwrap();
    };
    for (id, at) in [
        ("a", 1),
        ("b", 2),
        ("a", 3),
        ("b", 4),
        ("c", 5),
        ("d", 6),
        ("gone", 7),
    ] {
        play(id, at);
    }
    let playlists = Playlists::new(rig.db.clone(), rig.bus.clone());
    let detail = playlists.get("most_played").unwrap();
    let ids: Vec<_> = detail
        .items
        .iter()
        .map(|item| item.track.id.as_str())
        .collect();
    // b and a were played twice, b more recently; then d before c; "gone" is not in the library.
    assert_eq!(ids, ["b", "a", "d", "c"]);
    assert_eq!(detail.playlist.entry_count, 4);
    let plays: Vec<_> = detail.items.iter().map(|item| item.plays).collect();
    assert_eq!(plays, [Some(2), Some(2), Some(1), Some(1)]);

    let scope = PlayScope::Playlist {
        id: "most_played".into(),
    };
    rig.player.queue_play(&scope, None, false).unwrap();
    assert_eq!(rig.queued(), "b a d c");

    let mut more = rig;
    for index in 0..150 {
        let id = format!("t{index}");
        add_track(&more.db, &id);
        for _ in 0..3 {
            let (id, media) = (
                id.clone(),
                json!({ "origin": "library", "fileId": id, "trackKey": id, "mbid": null, "durationMs": DURATION }),
            );
            more.db
                .write(move |c| {
                    Ok(c.execute(
                        "INSERT INTO play_history (track_key, ref_json, played_at, ms_played)
                         VALUES (?1, ?2, 8, 60000)",
                        rusqlite::params![id, media.to_string()],
                    )?)
                })
                .unwrap();
        }
    }
    let detail = Playlists::new(more.db.clone(), more.bus.clone())
        .get("most_played")
        .unwrap();
    assert_eq!(detail.items.len(), 100);
    more.notices();
}

#[test]
fn recent_plays_list_each_track_once_newest_first() {
    let rig = rig();
    for (id, at) in [("a", 1), ("b", 2), ("gone", 3), ("c", 4), ("a", 5)] {
        let media = json!({ "origin": "library", "fileId": id, "trackKey": id, "mbid": null, "durationMs": DURATION });
        rig.db
            .write(move |c| {
                Ok(c.execute(
                    "INSERT INTO play_history (track_key, ref_json, played_at, ms_played)
                     VALUES (?1, ?2, ?3, 60000)",
                    rusqlite::params![id, media.to_string(), at],
                )?)
            })
            .unwrap();
    }
    let ids: Vec<String> = rig
        .player
        .recently_played()
        .unwrap()
        .into_iter()
        .map(|track| track.id)
        .collect();
    // "gone" is not in the library.
    assert_eq!(ids, ["a", "c", "b"]);
}
