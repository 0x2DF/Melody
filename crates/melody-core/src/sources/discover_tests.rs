use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::broadcast::Receiver;
use wiremock::matchers::{method, path, query_param, query_param_contains};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::testing::{Rig, server};
use super::{PresetRow, presets, save_presets};
use crate::events::CoreEvent;
use crate::library::queries;
use crate::model::{
    AlbumQuery, Availability, Origin, RemoteResults, SearchScope, SourceAuth, SourceKind,
    SourceStatus, TrackQuery,
};
use crate::net::runtime;
use crate::playlists::Playlists;

const JAMENDO: &str = "11111111-1111-1111-1111-111111111111";
const ARCHIVE: &str = "22222222-2222-2222-2222-222222222222";

fn row(id: &str, kind: &str, name: &str, config: Value, enabled: bool) -> PresetRow {
    PresetRow {
        id: id.into(),
        kind: kind.into(),
        name: name.into(),
        config,
        enabled,
        sort: if kind == "jamendo" { 1 } else { 2 },
    }
}

fn both() -> Vec<PresetRow> {
    vec![
        row(
            JAMENDO,
            "jamendo",
            "Jamendo",
            json!({ "clientId": "abc" }),
            true,
        ),
        row(
            ARCHIVE,
            "internet_archive",
            "Internet Archive",
            json!({}),
            true,
        ),
    ]
}

/// The presets, pointed at a fake server, with exploring allowed.
fn with_presets(rig: &Rig, server: &MockServer, rows: Vec<PresetRow>) {
    save_presets(&rig.db, rows).unwrap();
    let base = format!("{}/", server.uri());
    rig.db
        .write(move |connection| {
            connection.execute("UPDATE sources SET url = ?1 WHERE is_preset", [base])?;
            connection.execute("UPDATE source_access SET presets_unlocked = 1", [])?;
            Ok(())
        })
        .unwrap();
}

fn mount(server: &MockServer, mock: Mock) {
    runtime().block_on(mock.mount(server));
}

fn answer(results: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "headers": { "status": "success", "code": 0 },
        "results": results,
    }))
}

fn jamendo_track(id: u32, name: &str) -> Value {
    json!({
        "id": id.to_string(), "name": name, "artist_name": "Ana", "album_name": "Tides",
        "position": "1", "duration": 200, "releasedate": "2019-04-01",
        "audio": format!("https://audio.example.com/{id}.mp3"),
        "musicinfo": { "tags": { "genres": ["jazz"] } },
    })
}

fn serve_jamendo(server: &MockServer, results: Value) {
    mount(
        server,
        Mock::given(method("GET"))
            .and(path("/tracks/"))
            .and(query_param("client_id", "abc"))
            .respond_with(answer(results)),
    );
}

fn serve_archive(server: &MockServer) {
    mount(
        server,
        Mock::given(method("GET"))
            .and(path("/advancedsearch.php"))
            .and(query_param_contains(
                "q",
                "collection:netlabels OR collection:etree",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "response": { "docs": [{ "identifier": "show-1" }, { "identifier": "../bad" }] }
            }))),
    );
    mount(
        server,
        Mock::given(method("GET"))
            .and(path("/metadata/show-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "metadata": { "title": "Live at the Hall", "creator": "The Band",
                              "subject": "rock;live", "date": "1999-05-01" },
                "files": [
                    { "name": "set #1/02.flac", "format": "Flac", "title": "Second",
                      "track": "2", "length": "3:05" },
                    { "name": "set #1/02.mp3", "format": "VBR MP3",
                      "original": "set #1/02.flac" },
                    { "name": "set #1/01.flac", "format": "Flac", "title": "First", "track": "1" },
                    { "name": "set #1/01.mp3", "format": "VBR MP3", "original": "set #1/01.flac",
                      "private": "true" },
                    { "name": "notes.txt", "format": "Text" },
                ]
            }))),
    );
}

fn events(receiver: &mut Receiver<CoreEvent>) -> Vec<RemoteResults> {
    let mut results = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        if let CoreEvent::RemoteResults(found) = event {
            results.push(*found);
        }
    }
    results
}

fn search(rig: &Rig, query: &str, scopes: &[SearchScope]) -> Vec<RemoteResults> {
    let mut receiver = rig.events.subscribe();
    let targets = rig.sources.remote_sources(scopes).unwrap();
    runtime().block_on(rig.sources.search_remote(query, targets));
    events(&mut receiver)
}

fn titles(results: &RemoteResults) -> Vec<&str> {
    results
        .tracks
        .iter()
        .map(|track| track.title.as_str())
        .collect()
}

#[test]
fn presets_answer_a_search_without_joining_the_library() {
    let rig = Rig::new();
    let server = server();
    with_presets(&rig, &server, both());
    serve_jamendo(&server, json!([jamendo_track(7, "Blue Tide")]));
    serve_archive(&server);

    let mut results = search(&rig, "blue", &[SearchScope::Preset]);
    results.sort_by(|a, b| b.source.name.cmp(&a.source.name));
    assert_eq!(results.len(), 2);

    let jamendo = &results[0];
    assert_eq!(
        (jamendo.source.origin, jamendo.failed),
        (Origin::Preset, false)
    );
    let track = &jamendo.tracks[0];
    assert_eq!(
        (track.title.as_str(), track.origin, track.availability),
        ("Blue Tide", Origin::Preset, Availability::Available)
    );
    assert_eq!(track.duration_ms, Some(200_000));

    // In track order, without the private file standing in for a track.
    let archive = &results[1];
    assert_eq!(titles(archive), ["First", "Second"]);
    let urls: Vec<String> = rig
        .db
        .read(|connection| {
            let mut statement = connection.prepare(
                "SELECT stream_url FROM source_tracks WHERE source_id = ?1 ORDER BY item_id",
            )?;
            let rows = statement.query_map([ARCHIVE], |row| row.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .unwrap();
    assert!(
        urls[0].ends_with("/download/show-1/set%20%231/01.flac"),
        "{urls:?}"
    );
    assert!(
        urls[1].ends_with("/download/show-1/set%20%231/02.mp3"),
        "{urls:?}"
    );

    rig.db
        .read(|connection| {
            assert!(
                queries::tracks(connection, &TrackQuery::default())?
                    .items
                    .is_empty()
            );
            assert!(queries::artists(connection)?.is_empty());
            assert!(queries::albums(connection, &AlbumQuery::default())?.is_empty());
            assert!(queries::search(connection, "blue", Origin::Catalog)?.is_empty());
            assert!(queries::search(connection, "blue", Origin::Library)?.is_empty());
            // The album Melody knows only from a preset still has its page.
            let album = AlbumQuery {
                album_id: Some(track.album_id.clone()),
                ..AlbumQuery::default()
            };
            assert_eq!(queries::albums(connection, &album)?.len(), 1);
            let page = TrackQuery {
                album_id: Some(track.album_id.clone()),
                ..TrackQuery::default()
            };
            assert_eq!(queries::tracks(connection, &page)?.total, 1);
            Ok(())
        })
        .unwrap();
}

#[test]
fn one_source_failing_leaves_the_others_and_hidden_ones_are_not_asked() {
    let rig = Rig::new();
    let server = server();
    with_presets(&rig, &server, both());
    serve_archive(&server);
    mount(
        &server,
        Mock::given(method("GET"))
            .and(path("/tracks/"))
            .respond_with(answer(json!([])).set_delay(Duration::from_secs(10))),
    );

    let results = search(&rig, "blue", &[SearchScope::Preset]);
    let failed: Vec<(&str, bool)> = results
        .iter()
        .map(|found| (found.source.name.as_str(), found.failed))
        .collect();
    assert_eq!(failed, [("Internet Archive", false), ("Jamendo", true)]);
    // A preset is asked live, so it is not marked for failing.
    assert_eq!(rig.source(JAMENDO).status, SourceStatus::Online);

    rig.sources.set_preset_enabled(JAMENDO, false).unwrap();
    let asked = rig.sources.remote_sources(&[SearchScope::Preset]).unwrap();
    assert_eq!(asked.len(), 1);
    assert_eq!(rig.sources.presets().unwrap().len(), 2);
    assert!(rig.sources.list().unwrap().is_empty());
    assert!(rig.sources.remove(ARCHIVE).is_err());
}

#[test]
fn a_subsonic_server_answers_a_search_and_what_is_new_joins_the_library() {
    let rig = Rig::new();
    let server = server();
    mount(
        &server,
        Mock::given(method("GET"))
            .and(path("/rest/search3"))
            .and(query_param("query", "new"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "subsonic-response": { "status": "ok", "searchResult3": { "song": [
                    { "id": "s1", "title": "New Song", "artist": "Bo" }
                ] } }
            }))),
    );
    let id = rig
        .add(
            SourceKind::Subsonic,
            server.uri(),
            SourceAuth::ApiKey { key: "k".into() },
        )
        .id;

    let mut receiver = rig.events.subscribe();
    let targets = rig.sources.remote_sources(&[SearchScope::Catalog]).unwrap();
    assert_eq!(targets[0].source_id, id);
    runtime().block_on(rig.sources.search_remote("new", targets));
    let mut changed = false;
    let mut found = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        match event {
            CoreEvent::LibraryChanged => changed = true,
            CoreEvent::RemoteResults(results) => found = results.tracks,
            _ => {}
        }
    }
    assert!(changed);
    assert_eq!(found[0].origin, Origin::Catalog);
    assert_eq!(rig.column("title"), ["New Song"]);

    // Nothing new the second time, so the lists are not reloaded again.
    let targets = rig.sources.remote_sources(&[SearchScope::Catalog]).unwrap();
    let mut receiver = rig.events.subscribe();
    runtime().block_on(rig.sources.search_remote("new", targets));
    while let Ok(event) = receiver.try_recv() {
        assert_ne!(event, CoreEvent::LibraryChanged);
    }
}

#[test]
fn a_popular_listing_is_kept_for_six_hours_and_outlives_the_preset_going_away() {
    let rig = Rig::new();
    let server = server();
    with_presets(&rig, &server, both());
    mount(
        &server,
        Mock::given(method("GET"))
            .and(path("/tracks/"))
            .and(query_param("order", "popularity_week"))
            .respond_with(answer(json!([
                jamendo_track(2, "Top"),
                jamendo_track(1, "Next")
            ])))
            .expect(1),
    );

    for _ in 0..2 {
        let popular = runtime().block_on(rig.sources.popular(JAMENDO)).unwrap();
        let names: Vec<&str> = popular.tracks.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(names, ["Top", "Next"]);
        assert!(popular.unreachable.is_empty());
    }

    // Six hours on, with the server gone, the last answer stands.
    rig.db
        .write(|connection| {
            connection.execute(
                "UPDATE preset_listings SET fetched_at = fetched_at - 30000000",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    runtime().block_on(server.reset());
    let popular = runtime().block_on(rig.sources.popular(JAMENDO)).unwrap();
    assert_eq!(popular.tracks.len(), 2);
    assert_eq!(popular.unreachable, ["Jamendo"]);
}

#[test]
fn a_genre_lists_catalog_tracks_and_what_presets_answer() {
    let rig = Rig::new();
    let server = server();
    with_presets(&rig, &server, both());
    mount(
        &server,
        Mock::given(method("GET"))
            .and(path("/tracks/"))
            .and(query_param("tags", "Jazz"))
            .respond_with(answer(json!([jamendo_track(1, "Preset Jazz")]))),
    );
    mount(
        &server,
        Mock::given(method("GET"))
            .and(path("/m.json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "melodyManifest": 1,
                "tracks": [{ "id": "1", "url": "a.mp3", "title": "Own Jazz", "artist": "Cy",
                             "album": "Mine", "genres": ["Jazz", "Cool"] }]
            }))),
    );
    let id = rig
        .add(
            SourceKind::Manifest,
            format!("{}/m.json", server.uri()),
            SourceAuth::None,
        )
        .id;
    rig.refresh(&id).unwrap();

    let genres = rig.sources.genres(None).unwrap();
    assert!(genres.iter().any(|g| g == "Cool"));
    // One entry however the case is written, and the user's writing of it wins.
    assert_eq!(
        genres
            .iter()
            .filter(|g| g.eq_ignore_ascii_case("jazz"))
            .count(),
        1
    );
    assert_eq!(rig.sources.genres(Some(&id)).unwrap(), ["Cool", "Jazz"]);

    let found = runtime().block_on(rig.sources.genre("Jazz", None)).unwrap();
    let names: Vec<&str> = found.tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(names, ["Own Jazz", "Preset Jazz"]);
    // The archive is not served here.
    assert_eq!(found.unreachable, ["Internet Archive"]);

    let own = runtime()
        .block_on(rig.sources.genre("Jazz", Some(&id)))
        .unwrap();
    assert_eq!(own.tracks.len(), 1);
    let new = rig.sources.new_tracks(None).unwrap();
    assert_eq!(new.len(), 1);
    assert_eq!(rig.sources.recent_albums().unwrap()[0].name, "Mine");
}

#[test]
fn the_tier_decides_what_may_be_explored_and_played() {
    let rig = Rig::new();
    let server = server();
    with_presets(&rig, &server, both());
    serve_jamendo(&server, json!([jamendo_track(7, "Blue Tide")]));
    let id = search(&rig, "blue", &[SearchScope::Preset])
        .into_iter()
        .find_map(|found| found.tracks.first().map(|t| t.id.clone()))
        .unwrap();

    rig.db
        .write(|connection| {
            connection.execute("UPDATE source_access SET presets_unlocked = 0", [])?;
            Ok(())
        })
        .unwrap();
    let locked = rig.db.read(|c| queries::track_by_id(c, &id)).unwrap();
    assert_eq!(locked.availability, Availability::Locked);
    assert!(
        rig.sources
            .remote_sources(&[SearchScope::Preset])
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        rig.sources.new_tracks(None).unwrap_err().code,
        "GATE_DENIED"
    );
    let refused = runtime().block_on(rig.sources.popular(JAMENDO));
    assert_eq!(refused.unwrap_err().code, "GATE_DENIED");
}

#[test]
fn a_preset_that_is_not_set_up_or_no_longer_listed_is_not_asked() {
    let rig = Rig::new();
    let server = server();
    with_presets(&rig, &server, both());
    serve_jamendo(&server, json!([jamendo_track(7, "Blue Tide")]));
    let id = search(&rig, "blue", &[SearchScope::Preset])
        .into_iter()
        .find_map(|found| found.tracks.first().map(|t| t.id.clone()))
        .unwrap();

    // The administrator withdraws the archive's listing and Jamendo's id.
    save_presets(
        &rig.db,
        vec![row(JAMENDO, "jamendo", "Jamendo", json!({}), true)],
    )
    .unwrap();
    let listed = rig.sources.presets().unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, SourceStatus::Invalid);
    assert!(
        rig.sources
            .remote_sources(&[SearchScope::Preset])
            .unwrap()
            .is_empty()
    );

    // Its tracks are still named, though not playable while it is not listed.
    save_presets(&rig.db, Vec::new()).unwrap();
    let track = rig.db.read(|c| queries::track_by_id(c, &id)).unwrap();
    assert_eq!(track.availability, Availability::Unavailable);
}

#[test]
fn old_results_are_forgotten_unless_something_names_them() {
    let rig = Rig::new();
    let server = server();
    with_presets(&rig, &server, both());
    serve_jamendo(
        &server,
        json!([jamendo_track(1, "Kept"), jamendo_track(2, "Forgotten")]),
    );
    let tracks = search(&rig, "tide", &[SearchScope::Preset])
        .into_iter()
        .find(|found| !found.failed)
        .unwrap()
        .tracks;
    let kept = tracks.iter().find(|t| t.title == "Kept").unwrap();
    let playlists = Playlists::new(rig.db.clone(), rig.events.clone());
    let list = playlists.create("Mine", None).unwrap();
    playlists
        .add(
            &list.id,
            &crate::model::PlayScope::Tracks {
                ids: vec![kept.id.clone()],
            },
            false,
        )
        .unwrap();

    let day = 24 * 60 * 60 * 1000;
    presets::prune(&rig.db, crate::time::now_ms() + 29 * day).unwrap();
    assert_eq!(rig.column("title").len(), 2);
    presets::prune(&rig.db, crate::time::now_ms() + 31 * day).unwrap();
    assert_eq!(rig.column("title"), ["Kept"]);
    let items = playlists.get(&list.id).unwrap().items;
    assert_eq!(items[0].track.origin, Origin::Preset);
    assert_eq!(items[0].track.availability, Availability::Available);
}
