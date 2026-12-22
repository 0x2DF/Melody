//! Playlists against a library inserted directly.

use rusqlite::params;
use serde_json::json;

use super::*;
use crate::model::{Availability, PlayScope};

fn add_track(db: &Database, id: &str, artist: &str, title: &str) {
    let (id, artist, title) = (id.to_owned(), artist.to_owned(), title.to_owned());
    db.write(move |connection| {
        connection.execute(
            "INSERT OR IGNORE INTO scan_folders (id, folder_ref, canonical_path, display_name, added_at)
             VALUES ('f', '/music', '/music', 'music', 0)",
            [],
        )?;
        connection.execute(
            "INSERT INTO files (id, folder_id, rel_path, canonical_path, size, mtime, indexed_at)
             VALUES (?1, 'f', ?1 || '.mp3', '/music/' || ?1 || '.mp3', 1, 1, 0)",
            [&id],
        )?;
        connection.execute(
            "INSERT INTO tracks (id, file_id, origin, title, artist, listed_artist, album_id,
                 artist_id, title_fold, artist_fold, album_fold, track_key, duration_ms)
             VALUES (?1, ?1, 'library', ?2, ?3, ?3, 'al', 'ar', ?2, ?3, '', ?4, 100000)",
            params![id, title, artist, crate::identity::track_key(&artist, &title)],
        )?;
        Ok(())
    })
    .unwrap();
}

fn remove_file(db: &Database, id: &str) {
    let id = id.to_owned();
    db.write(move |connection| Ok(connection.execute("DELETE FROM files WHERE id = ?1", [&id])?))
        .unwrap();
}

struct Rig {
    playlists: Playlists,
    db: Database,
    events: tokio::sync::broadcast::Receiver<CoreEvent>,
    _dir: tempfile::TempDir,
}

/// Tracks `a` to `e`, titled "Song A" and so on.
fn rig() -> Rig {
    let (dir, db) = crate::db::temporary();
    for id in ["a", "b", "c", "d", "e"] {
        add_track(&db, id, "Band", &format!("Song {}", id.to_uppercase()));
    }
    let bus = EventBus::new();
    let events = bus.subscribe();
    Rig {
        playlists: Playlists::new(db.clone(), bus),
        db,
        events,
        _dir: dir,
    }
}

fn tracks(ids: &str) -> PlayScope {
    PlayScope::Tracks {
        ids: ids
            .split(' ')
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect(),
    }
}

impl Rig {
    fn new_playlist(&self, name: &str) -> String {
        self.playlists.create(name, None).unwrap().id
    }

    fn titles(&self, id: &str) -> String {
        let items = self.playlists.get(id).unwrap().items;
        items
            .iter()
            .map(|item| item.track.id.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn entry(&self, id: &str, index: usize) -> String {
        self.playlists.get(id).unwrap().items[index].id.clone()
    }

    fn changes(&mut self) -> usize {
        let mut count = 0;
        while let Ok(event) = self.events.try_recv() {
            count += usize::from(event == CoreEvent::PlaylistsChanged);
        }
        count
    }
}

#[test]
fn favorites_exists_from_the_start_and_most_played_follows_it() {
    let rig = rig();
    rig.new_playlist("Zebra");
    rig.new_playlist("apple");
    let names: Vec<_> = rig
        .playlists
        .list()
        .unwrap()
        .into_iter()
        .map(|playlist| (playlist.kind, playlist.name))
        .collect();
    assert_eq!(
        names,
        [
            (PlaylistKind::Favorites, "Favorites".to_owned()),
            (PlaylistKind::MostPlayed, "100 Most Played".to_owned()),
            (PlaylistKind::User, "apple".to_owned()),
            (PlaylistKind::User, "Zebra".to_owned()),
        ]
    );
}

#[test]
fn creating_and_editing_checks_the_text() {
    let mut rig = rig();
    assert_eq!(
        rig.playlists.create("  ", None).unwrap_err().code,
        "PLAYLIST_NAME_EMPTY"
    );
    let long = "x".repeat(MAX_NAME + 1);
    assert_eq!(
        rig.playlists.create(&long, None).unwrap_err().code,
        "PLAYLIST_NAME_LONG"
    );

    let playlist = rig
        .playlists
        .create("  Road trip ", Some(" Windows down "))
        .unwrap();
    assert_eq!(playlist.name, "Road trip");
    assert_eq!(playlist.description.as_deref(), Some("Windows down"));
    assert_eq!(rig.changes(), 1);

    let renamed = rig
        .playlists
        .update(&playlist.id, Some("Drive"), Some(""))
        .unwrap();
    assert_eq!(
        (renamed.name.as_str(), renamed.description),
        ("Drive", None)
    );
    let kept = rig
        .playlists
        .update(&playlist.id, None, Some("Loud"))
        .unwrap();
    assert_eq!(
        (kept.name.as_str(), kept.description.as_deref()),
        ("Drive", Some("Loud"))
    );

    for id in [store::FAVORITES, store::MOST_PLAYED] {
        assert_eq!(
            rig.playlists.update(id, Some("x"), None).unwrap_err().code,
            "PLAYLIST_READ_ONLY"
        );
        assert_eq!(
            rig.playlists.delete(id).unwrap_err().code,
            "PLAYLIST_READ_ONLY"
        );
    }
    assert_eq!(
        rig.playlists
            .update("nope", Some("x"), None)
            .unwrap_err()
            .code,
        "PLAYLIST_NOT_FOUND"
    );

    rig.playlists.delete(&playlist.id).unwrap();
    assert_eq!(
        rig.playlists.get(&playlist.id).unwrap_err().code,
        "PLAYLIST_NOT_FOUND"
    );
}

#[test]
fn entries_keep_their_order_and_may_repeat() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    assert_eq!(
        rig.playlists.add(&id, &tracks("c a b a"), false).unwrap(),
        4
    );
    assert_eq!(rig.titles(&id), "c a b a");
    rig.playlists.add(&id, &tracks("e"), false).unwrap();
    assert_eq!(rig.titles(&id), "c a b a e");

    let playlist = rig.playlists.get(&id).unwrap().playlist;
    assert_eq!((playlist.entry_count, playlist.duration_ms), (5, 500_000));

    // Removing one instance leaves the other.
    let second_a = rig.entry(&id, 3);
    rig.playlists
        .remove(&id, std::slice::from_ref(&second_a))
        .unwrap();
    assert_eq!(rig.titles(&id), "c a b e");
    assert_eq!(
        rig.playlists
            .remove(&id, std::slice::from_ref(&second_a))
            .unwrap_err()
            .code,
        "PLAYLIST_ENTRY_NOT_FOUND"
    );
    let playlist = rig.playlists.get(&id).unwrap().playlist;
    assert_eq!((playlist.entry_count, playlist.duration_ms), (4, 400_000));
}

#[test]
fn moving_places_an_entry_at_the_index_it_will_have() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    rig.playlists.add(&id, &tracks("a b c d e"), false).unwrap();
    let mv = |entry: usize, to: usize| {
        let entry = rig.entry(&id, entry);
        rig.playlists.move_entry(&id, &entry, to).unwrap();
        rig.titles(&id)
    };
    assert_eq!(mv(0, 2), "b c a d e");
    assert_eq!(mv(4, 0), "e b c a d");
    assert_eq!(mv(1, 4), "e c a d b");
    assert_eq!(mv(2, 2), "e c a d b");
    assert_eq!(mv(0, 99), "c a d b e");
}

#[test]
fn positions_are_renumbered_when_they_run_out_of_room() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    rig.playlists.add(&id, &tracks("a b c"), false).unwrap();
    // Dropping `c` between `a` and `b`, then `a` after it, over and over, halves
    // the same gap until it is renumbered.
    let mut expected = vec!["a", "b", "c"];
    for round in 0..200 {
        let (from, to) = if round % 2 == 0 { (2, 1) } else { (0, 1) };
        let entry = rig.entry(&id, from);
        rig.playlists.move_entry(&id, &entry, to).unwrap();
        let moved = expected.remove(from);
        expected.insert(to, moved);
        assert_eq!(rig.titles(&id), expected.join(" "), "after move {round}");
    }
    let positions = rig
        .db
        .read(|connection| Ok(store::positions(connection, &id)))
        .unwrap();
    assert!(
        positions
            .windows(2)
            .all(|pair| pair[1].1 - pair[0].1 >= 1e-9)
    );
}

#[test]
fn a_playlist_holds_at_most_2048_entries_and_refuses_an_addition_whole() {
    let rig = rig();
    let id = rig.new_playlist("Big");
    let many = |count: usize| PlayScope::Tracks {
        ids: vec!["a".to_owned(); count],
    };
    rig.playlists
        .add(&id, &many(MAX_ENTRIES - 2), false)
        .unwrap();
    let error = rig.playlists.add(&id, &many(3), false).unwrap_err();
    assert_eq!(error.code, "PLAYLIST_FULL");
    assert_eq!(
        rig.playlists.get(&id).unwrap().playlist.entry_count as usize,
        MAX_ENTRIES - 2
    );
    rig.playlists.add(&id, &many(2), false).unwrap();
    assert_eq!(
        rig.playlists.get(&id).unwrap().playlist.entry_count as usize,
        MAX_ENTRIES
    );
}

#[test]
fn adding_from_a_scope_and_to_a_read_only_playlist() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    assert_eq!(
        rig.playlists
            .add(&id, &PlayScope::Album { id: "al".into() }, false)
            .unwrap(),
        5
    );
    assert_eq!(
        rig.playlists
            .add(&id, &PlayScope::Album { id: "none".into() }, false)
            .unwrap_err()
            .code,
        "PLAYLIST_NOTHING_TO_ADD"
    );
    assert_eq!(
        rig.playlists
            .add(store::MOST_PLAYED, &tracks("a"), false)
            .unwrap_err()
            .code,
        "PLAYLIST_READ_ONLY"
    );
    assert_eq!(
        rig.playlists
            .add("nope", &tracks("a"), false)
            .unwrap_err()
            .code,
        "PLAYLIST_NOT_FOUND"
    );

    // A playlist can be added to another, unavailable entries included.
    remove_file(&rig.db, "a");
    let copy = rig.new_playlist("Copy");
    rig.playlists
        .add(&copy, &PlayScope::Playlist { id: id.clone() }, false)
        .unwrap();
    assert_eq!(rig.titles(&copy), rig.titles(&id));
}

#[test]
fn clearing_a_playlist_keeps_it() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    rig.playlists.add(&id, &tracks("a b"), false).unwrap();
    let all = rig.playlists.get(&id).unwrap().items;
    let entries: Vec<String> = all.into_iter().map(|item| item.id).collect();
    // One that is not there stops the whole removal.
    let mut with_stranger = entries.clone();
    with_stranger.push("stranger".into());
    assert_eq!(
        rig.playlists.remove(&id, &with_stranger).unwrap_err().code,
        "PLAYLIST_ENTRY_NOT_FOUND"
    );
    assert_eq!(rig.titles(&id), "a b");
    rig.playlists.remove(&id, &entries).unwrap();
    let detail = rig.playlists.get(&id).unwrap();
    assert!(detail.items.is_empty());
    assert_eq!(
        (detail.playlist.entry_count, detail.playlist.duration_ms),
        (0, 0)
    );
}

#[test]
fn favorites_toggle_on_and_off() {
    let mut rig = rig();
    assert!(rig.playlists.favorite_toggle("b").unwrap());
    assert!(rig.playlists.favorite_toggle("a").unwrap());
    assert_eq!(rig.titles(store::FAVORITES), "b a");
    assert!(!rig.playlists.favorite_toggle("b").unwrap());
    assert_eq!(rig.titles(store::FAVORITES), "a");
    assert_eq!(
        rig.playlists.favorite_toggle("nope").unwrap_err().code,
        "LIB_TRACK_NOT_FOUND"
    );
    assert_eq!(rig.changes(), 3);
}

#[test]
fn entries_follow_a_moved_file_and_stay_listed_when_it_is_gone() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    rig.playlists.add(&id, &tracks("a b"), false).unwrap();

    // The file is replaced by another copy of the same recording.
    remove_file(&rig.db, "a");
    add_track(&rig.db, "a2", "Band", "Song A");
    let items = rig.playlists.get(&id).unwrap().items;
    assert_eq!(items[0].track.id, "a2");
    assert_eq!(items[0].track.availability, Availability::Available);

    // With no copy left, the entry is listed from what it remembers.
    remove_file(&rig.db, "a2");
    let items = rig.playlists.get(&id).unwrap().items;
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].track.title, "Song A");
    assert_eq!(items[0].track.availability, Availability::Unavailable);
    assert_eq!(items[1].track.availability, Availability::Available);
}

#[test]
fn removing_a_scan_folder_keeps_entries_as_unavailable() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    rig.playlists.add(&id, &tracks("a b"), false).unwrap();
    rig.db
        .write(|connection| Ok(connection.execute("DELETE FROM scan_folders", [])?))
        .unwrap();
    let detail = rig.playlists.get(&id).unwrap();
    assert_eq!(detail.playlist.entry_count, 2);
    assert!(
        detail
            .items
            .iter()
            .all(|item| item.track.availability == Availability::Unavailable)
    );
}

fn export_text(rig: &Rig, id: &str, format: PlaylistFormat) -> (String, u32, u32) {
    let exported = rig.playlists.export(id, format).unwrap();
    (
        String::from_utf8(exported.bytes).unwrap(),
        exported.saved,
        exported.skipped,
    )
}

fn picked(name: &str, text: &str) -> PickedFile {
    PickedFile {
        name: name.into(),
        dir: Some("/music/lists".into()),
        bytes: text.as_bytes().to_vec(),
    }
}

#[test]
fn m3u8_round_trips_through_paths() {
    let rig = rig();
    let id = rig.new_playlist("Road/trip");
    rig.playlists.add(&id, &tracks("c a c"), false).unwrap();
    let (text, saved, skipped) = export_text(&rig, &id, PlaylistFormat::M3u8);
    assert_eq!((saved, skipped), (3, 0));
    assert!(text.starts_with("#EXTM3U\n#PLAYLIST:Road/trip\n"));
    assert!(text.contains("#EXTINF:100,Band - Song C\n/music/c.mp3\n"));
    assert_eq!(
        rig.playlists
            .export(&id, PlaylistFormat::M3u8)
            .unwrap()
            .file_name,
        "Road_trip.m3u8"
    );

    let imported = rig.playlists.import(picked("x.m3u8", &text)).unwrap();
    assert_eq!((imported.imported, imported.unavailable), (3, 0));
    assert_eq!(imported.playlist.name, "Road/trip");
    assert_eq!(rig.titles(&imported.playlist.id), "c a c");
}

#[test]
fn m3u8_import_falls_back_to_the_title_and_keeps_what_it_cannot_find() {
    let rig = rig();
    let text = "#EXTM3U\n\
        #EXTINF:100,Band - Song D\n\
        /elsewhere/other-name.mp3\n\
        #EXTINF:100,Nobody - Missing\n\
        /gone/missing.mp3\n\
        ..\\b.mp3\n\
        https://example.com/stream.mp3\n";
    let imported = rig.playlists.import(picked("Mixtape.m3u", text)).unwrap();
    assert_eq!(imported.playlist.name, "Mixtape");
    assert_eq!((imported.imported, imported.unavailable), (4, 2));

    let items = rig.playlists.get(&imported.playlist.id).unwrap().items;
    // Found by artist and title.
    assert_eq!(items[0].track.id, "d");
    // Found by a relative path, read against the playlist's folder.
    assert_eq!(items[2].track.id, "b");
    // Not found: kept, marked, and shown as the file said.
    assert_eq!(items[1].track.availability, Availability::Unavailable);
    assert_eq!(
        (
            items[1].track.artist.as_str(),
            items[1].track.title.as_str()
        ),
        ("Nobody", "Missing")
    );
    assert_eq!(items[3].track.title, "stream");

    // The entry that matched nothing is found once the library has it.
    add_track(&rig.db, "m", "Nobody", "Missing");
    let items = rig.playlists.get(&imported.playlist.id).unwrap().items;
    assert_eq!(items[1].track.id, "m");
}

#[test]
fn melody_json_round_trips_and_resolves_by_identity() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    rig.playlists
        .update(&id, None, Some("For the car"))
        .unwrap();
    rig.playlists.add(&id, &tracks("b a b"), false).unwrap();
    let (text, saved, skipped) = export_text(&rig, &id, PlaylistFormat::Json);
    assert_eq!((saved, skipped), (3, 0));
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["melodyPlaylist"], 1);
    assert_eq!(value["entries"][0]["ref"]["origin"], "library");

    // The same library.
    let same = rig.playlists.import(picked("mix.json", &text)).unwrap();
    assert_eq!(same.playlist.description.as_deref(), Some("For the car"));
    assert_eq!(rig.titles(&same.playlist.id), "b a b");

    // Another library: the files have other ids, so tracks are found by their
    // identity, and a track that is not there is kept unavailable.
    let (dir, other) = crate::db::temporary();
    add_track(&other, "x1", "Band", "Song B");
    let elsewhere = Playlists::new(other, EventBus::new());
    let imported = elsewhere.import(picked("mix.json", &text)).unwrap();
    assert_eq!((imported.imported, imported.unavailable), (3, 1));
    let items = elsewhere.get(&imported.playlist.id).unwrap().items;
    let found: Vec<_> = items.iter().map(|item| item.track.availability).collect();
    assert_eq!(
        found,
        [
            Availability::Available,
            Availability::Unavailable,
            Availability::Available
        ]
    );
    assert_eq!(items[0].track.id, "x1");
    drop(dir);
}

#[test]
fn imports_refuse_what_they_cannot_use() {
    let rig = rig();
    let code = |name: &str, text: &str| rig.playlists.import(picked(name, text)).unwrap_err().code;
    assert_eq!(code("a.json", "not json"), "PLAYLIST_IMPORT_INVALID");
    assert_eq!(
        code(
            "a.json",
            &json!({ "melodyPlaylist": 2, "name": "x", "entries": [] }).to_string()
        ),
        "PLAYLIST_IMPORT_INVALID"
    );
    assert_eq!(
        code(
            "a.json",
            &json!({ "melodyPlaylist": 1, "name": "x", "entries": [] }).to_string()
        ),
        "PLAYLIST_IMPORT_EMPTY"
    );
    assert_eq!(code("a.m3u8", "#EXTM3U\n"), "PLAYLIST_IMPORT_EMPTY");

    let too_many = "/music/a.mp3\n".repeat(MAX_ENTRIES + 1);
    assert_eq!(code("a.m3u8", &too_many), "PLAYLIST_FULL");
    // Nothing was made by any of them.
    assert_eq!(rig.playlists.list().unwrap().len(), 2);
}

#[test]
fn m3u8_export_leaves_out_entries_that_name_no_file() {
    let rig = rig();
    let id = rig.new_playlist("Mix");
    rig.playlists.add(&id, &tracks("a b"), false).unwrap();
    remove_file(&rig.db, "a");
    let (text, saved, skipped) = export_text(&rig, &id, PlaylistFormat::M3u8);
    assert_eq!((saved, skipped), (1, 1));
    assert!(text.contains("/music/b.mp3") && !text.contains("Song A"));
}

#[test]
fn matches_count_the_same_song_in_each_playlist() {
    let rig = rig();
    // Another copy of "Song A".
    add_track(&rig.db, "copy", "Band", "Song A (Remastered)");
    let first = rig.new_playlist("First");
    let second = rig.new_playlist("Second");
    rig.playlists.add(&first, &tracks("a b"), false).unwrap();
    rig.playlists.add(&second, &tracks("c"), false).unwrap();
    rig.playlists.favorite_toggle("a").unwrap();

    let matches = rig.playlists.matches(&tracks("copy b d")).unwrap();

    assert_eq!(matches.total, 3);
    // Favorites is not a playlist to add to.
    assert_eq!(
        matches.playlists,
        [PlaylistMatch {
            id: first,
            count: 2
        }]
    );
}

#[test]
fn a_retagged_file_is_still_held() {
    let rig = rig();
    let id = rig.new_playlist("Mine");
    rig.playlists.add(&id, &tracks("a"), false).unwrap();
    rig.db
        .write(|c| Ok(c.execute("UPDATE tracks SET track_key = 'new' WHERE id = 'a'", [])?))
        .unwrap();

    assert_eq!(rig.playlists.add(&id, &tracks("a"), true).unwrap(), 0);
}

#[test]
fn adding_can_leave_out_what_is_held() {
    let rig = rig();
    let id = rig.new_playlist("Mine");
    rig.playlists.add(&id, &tracks("a b"), false).unwrap();

    assert_eq!(rig.playlists.add(&id, &tracks("a c b d"), true).unwrap(), 2);
    assert_eq!(rig.titles(&id), "a b c d");
    assert_eq!(rig.playlists.add(&id, &tracks("a"), false).unwrap(), 1);
    assert_eq!(rig.titles(&id), "a b c d a");
}
