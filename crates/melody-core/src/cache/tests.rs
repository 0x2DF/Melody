use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{LIMIT, LOCATION, WHILE_STREAMING, store};
use crate::events::CoreEvent;
use crate::identity::source_track_id;
use crate::model::{Availability, CacheRef, CacheScopeKind, SourceAuth, SourceKind, SourceStatus};
use crate::net::runtime;
use crate::sources::testing::{File, Rig, server};

/// Long enough to be read ahead of, with no two parts alike.
fn audio(seed: u8) -> Vec<u8> {
    (0..600_000u32).map(|i| (i % 251) as u8 ^ seed).collect()
}

fn serve(server: &MockServer, at: &str, response: impl wiremock::Respond + 'static) {
    let mock = Mock::given(method("GET"))
        .and(path(at))
        .respond_with(response);
    runtime().block_on(mock.mount(server));
}

/// A source with tracks `1` and `2`, whose audio the server holds.
fn source(rig: &Rig, server: &MockServer, ranges: bool) -> String {
    let entry = |id: &str| json!({ "id": id, "url": format!("{id}.mp3"), "title": id, "artist": "A", "album": "B" });
    serve(
        server,
        "/m.json",
        ResponseTemplate::new(200)
            .set_body_json(json!({ "melodyManifest": 1, "tracks": [entry("1"), entry("2")] })),
    );
    for (at, seed) in [("/1.mp3", 1), ("/2.mp3", 2)] {
        serve(
            server,
            at,
            File {
                bytes: audio(seed),
                ranges,
            },
        );
    }
    let url = format!("{}/m.json", server.uri());
    let id = rig.add(SourceKind::Manifest, url, SourceAuth::None).id;
    rig.refresh(&id).unwrap();
    id
}

fn open(rig: &Rig, server: &MockServer, source: &str, item: &str) -> super::Opened {
    let url = format!("{}/{item}.mp3", server.uri());
    rig.cache
        .open(&source_track_id(source, item), source, &url)
        .unwrap()
}

fn wait_until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn kept(rig: &Rig, key: &str) -> Option<PathBuf> {
    store::complete_path(&rig.db, key)
        .unwrap()
        .map(|path| rig.cache.resolve(&path))
}

#[test]
fn a_stream_reads_and_seeks_with_and_without_ranges() {
    for ranges in [true, false] {
        let rig = Rig::new();
        rig.settings.set(WHILE_STREAMING, json!(false)).unwrap();
        let server = server();
        let id = source(&rig, &server, ranges);
        let expected = audio(1);
        let mut opened = open(&rig, &server, &id, "1");
        let stream = opened.stream.clone().unwrap();

        assert_eq!(opened.reader.seek(SeekFrom::End(0)).unwrap(), 600_000);
        opened.reader.seek(SeekFrom::Start(500_000)).unwrap();
        let mut tail = Vec::new();
        opened.reader.read_to_end(&mut tail).unwrap();
        assert!(tail == expected[500_000..], "ranges: {ranges}");

        opened.reader.seek(SeekFrom::Start(0)).unwrap();
        let mut all = Vec::new();
        opened.reader.read_to_end(&mut all).unwrap();
        assert!(all == expected, "ranges: {ranges}");
        assert!(stream.ready());
    }
}

#[test]
fn a_fully_streamed_track_is_kept_and_then_read_from_the_device() {
    let rig = Rig::new();
    let server = server();
    let id = source(&rig, &server, true);
    let key = source_track_id(&id, "1");
    let mut opened = open(&rig, &server, &id, "1");
    let mut all = Vec::new();
    opened.reader.read_to_end(&mut all).unwrap();
    wait_until("never kept", || kept(&rig, &key).is_some());
    assert!(std::fs::read(kept(&rig, &key).unwrap()).unwrap() == audio(1));
    let copy = rig.cache.copy_of(&key).unwrap().expect("no copy named");
    assert!(std::fs::read(copy).unwrap() == audio(1));
    drop(opened);

    runtime().block_on(server.reset());
    let mut again = open(&rig, &server, &id, "1");
    assert!(again.stream.is_none());
    let mut all = Vec::new();
    again.reader.read_to_end(&mut all).unwrap();
    assert!(all == audio(1));
}

#[test]
fn a_stream_that_fails_marks_its_source() {
    let rig = Rig::new();
    let server = server();
    let id = source(&rig, &server, true);
    runtime().block_on(server.reset());
    serve(&server, "/1.mp3", ResponseTemplate::new(503));

    let mut opened = open(&rig, &server, &id, "1");
    assert!(opened.reader.read(&mut [0; 16]).is_err());
    wait_until("still online", || {
        rig.source(&id).status == SourceStatus::Unreachable
    });
}

#[test]
fn pinned_items_are_downloaded_resumed_and_kept_within_the_limit() {
    let rig = Rig::new();
    let server = server();
    let id = source(&rig, &server, true);
    let (one, two) = (source_track_id(&id, "1"), source_track_id(&id, "2"));
    let album = rig.column("album_id")[0].clone();

    // An earlier try left the first part of the first track.
    let partial = rig.dir.path().join("cache").join("tracks");
    std::fs::create_dir_all(&partial).unwrap();
    std::fs::write(partial.join(format!("{one}.part")), &audio(1)[..1000]).unwrap();

    rig.cache
        .pin(&[CacheRef {
            kind: CacheScopeKind::Album,
            id: album.clone(),
        }])
        .unwrap();
    runtime().block_on(rig.cache.download_waiting());
    for (key, seed) in [(&one, 1), (&two, 2)] {
        assert!(std::fs::read(kept(&rig, key).unwrap()).unwrap() == audio(seed));
    }
    let resumed = runtime()
        .block_on(server.received_requests())
        .unwrap()
        .iter()
        .any(|request| {
            request.url.path() == "/1.mp3"
                && request
                    .headers
                    .get("range")
                    .is_some_and(|r| r == "bytes=1000-")
        });
    assert!(resumed);
    let status = rig.cache.status().unwrap();
    assert_eq!((status.used_bytes, status.pinned.len()), (1_200_000, 1));

    // Pinned copies are never evicted, however small the limit.
    rig.settings.set(LIMIT, json!(1)).unwrap();
    rig.cache.apply_settings().unwrap();
    assert!(kept(&rig, &one).is_some() && kept(&rig, &two).is_some());

    // Unpinned, they make way.
    rig.settings.set(LIMIT, json!(700_000)).unwrap();
    rig.cache
        .unpin(&[CacheRef {
            kind: CacheScopeKind::Album,
            id: album,
        }])
        .unwrap();
    assert_eq!(rig.cache.status().unwrap().used_bytes, 600_000);
}

#[test]
fn a_pin_that_cannot_fit_is_reported_once() {
    let rig = Rig::new();
    let server = server();
    source(&rig, &server, true);
    rig.settings.set(LIMIT, json!(100)).unwrap();
    let mut events = rig.events.subscribe();
    let refs: Vec<CacheRef> = rig
        .column("id")
        .into_iter()
        .map(|id| CacheRef {
            kind: CacheScopeKind::Track,
            id,
        })
        .collect();
    rig.cache.pin(&refs).unwrap();
    runtime().block_on(rig.cache.download_waiting());

    let mut notices = 0;
    while let Ok(event) = events.try_recv() {
        notices += u32::from(matches!(event, CoreEvent::CacheError(_)));
    }
    assert_eq!(notices, 1);
    assert_eq!(rig.cache.status().unwrap().over_limit, 2);
}

#[test]
fn copies_move_with_the_location_and_go_with_the_source() {
    let rig = Rig::new();
    let server = server();
    let id = source(&rig, &server, true);
    let key = source_track_id(&id, "1");
    rig.cache
        .pin(&[CacheRef {
            kind: CacheScopeKind::Track,
            id: key.clone(),
        }])
        .unwrap();
    runtime().block_on(rig.cache.download_waiting());
    let before = kept(&rig, &key).unwrap();
    assert!(before.is_file());
    // Recorded relative to the default folder, so the data folder can move.
    let recorded = store::complete_path(&rig.db, &key).unwrap().unwrap();
    assert!(PathBuf::from(recorded).is_relative());

    let elsewhere = rig.dir.path().join("elsewhere");
    rig.settings
        .set(LOCATION, json!(elsewhere.to_string_lossy()))
        .unwrap();
    rig.cache.apply_settings().unwrap();
    let after = kept(&rig, &key).unwrap();
    assert!(after.starts_with(&elsewhere) && after.is_file() && !before.exists());

    // A copy outlives the source losing access.
    let track = |rig: &Rig| {
        rig.db
            .read(|connection| crate::library::queries::track_by_id(connection, &key))
            .unwrap()
    };
    rig.db
        .write(|connection| {
            connection.execute("UPDATE sources SET status = 'auth_failed'", [])?;
            Ok(())
        })
        .unwrap();
    assert_eq!(track(&rig).availability, Availability::Cached);

    rig.sources.remove(&id).unwrap();
    rig.cache.forget_source(&id).unwrap();
    assert!(!after.exists());
    assert_eq!(rig.cache.status().unwrap().used_bytes, 0);
}
