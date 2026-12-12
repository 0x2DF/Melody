use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::testing::{Rig, server};
use crate::library::artwork::png;
use crate::library::queries;
use crate::model::{
    AlbumQuery, Availability, Origin, SourceAuth, SourceChange, SourceKind, SourceStatus,
    TrackQuery,
};
use crate::net::runtime;

fn serve(server: &MockServer, at: &str, response: ResponseTemplate) {
    let mock = Mock::given(method("GET"))
        .and(path(at))
        .respond_with(response);
    runtime().block_on(mock.mount(server));
}

fn entry(id: &str, title: &str, url: &str) -> Value {
    json!({ "id": id, "url": url, "title": title, "artist": "Miles Davis",
            "album": "Kind of Blue", "durationMs": 562000, "genres": ["Jazz"] })
}

fn manifest(tracks: Vec<Value>) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(json!({ "melodyManifest": 1, "name": "Home NAS", "tracks": tracks }))
}

fn add_manifest(rig: &Rig, server: &MockServer) -> String {
    let url = format!("{}/music/melody-manifest.json", server.uri());
    rig.add(SourceKind::Manifest, url, SourceAuth::None).id
}

#[test]
fn a_manifest_is_mirrored_with_its_covers_and_bad_entries_reported() {
    let rig = Rig::new();
    let server = server();
    let mut first = entry("1", "So What", "Kind%20of%20Blue/01%20%231.flac");
    first["artwork"] = json!("art/cover.png");
    serve(
        &server,
        "/music/melody-manifest.json",
        manifest(vec![
            first,
            entry("2", "Freddie", "two.mp3"),
            json!({ "id": "3", "url": "three.mp3", "artist": "No title" }),
            entry("4", "Ftp", "ftp://example.com/four.mp3"),
            entry("5", "Public http", "http://8.8.8.8/five.mp3"),
            entry("1", "Again", "six.mp3"),
        ]),
    );
    serve(
        &server,
        "/music/art/cover.png",
        ResponseTemplate::new(200).set_body_bytes(png(80, 80, [200, 0, 0])),
    );
    let id = add_manifest(&rig, &server);
    rig.refresh(&id).unwrap();

    let source = rig.source(&id);
    assert_eq!(source.name, "Home NAS");
    assert_eq!(
        (source.status, source.track_count),
        (SourceStatus::Online, 2)
    );
    assert!(
        source
            .message
            .unwrap()
            .starts_with("4 entries were skipped")
    );
    assert_eq!(rig.column("title"), ["Freddie", "So What"]);
    // One cover serves the album.
    let artwork = rig.column("artwork_id");
    assert!(artwork[0].len() == 40 && artwork[0] == artwork[1]);

    let urls: Vec<String> = rig
        .db
        .read(|connection| {
            let mut statement =
                connection.prepare("SELECT stream_url FROM source_tracks ORDER BY item_id")?;
            let rows = statement.query_map([], |row| row.get(0))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .unwrap();
    assert!(urls[0].ends_with("/music/Kind%20of%20Blue/01%20%231.flac"));

    let page = rig
        .db
        .read(|connection| queries::tracks(connection, &TrackQuery::default()))
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].availability, Availability::Available);
    assert_eq!(page.items[0].source_id.as_deref(), Some(id.as_str()));
    let found = rig
        .db
        .read(|connection| queries::search(connection, "freddie", Origin::Catalog))
        .unwrap();
    assert_eq!(found.len(), 1);
}

#[test]
fn signed_out_hides_source_tracks_and_locks_them() {
    let rig = Rig::new();
    let server = server();
    serve(
        &server,
        "/music/melody-manifest.json",
        manifest(vec![entry("1", "So What", "a.mp3")]),
    );
    let id = add_manifest(&rig, &server);
    rig.refresh(&id).unwrap();
    rig.unlock(false);

    rig.db
        .read(|connection| {
            assert_eq!(
                queries::tracks(connection, &TrackQuery::default())?.total,
                0
            );
            assert!(queries::albums(connection, &AlbumQuery::default())?.is_empty());
            assert!(queries::artists(connection)?.is_empty());
            assert!(queries::search(connection, "miles", Origin::Catalog)?.is_empty());
            Ok(())
        })
        .unwrap();
    let track = rig
        .db
        .read(|connection| {
            queries::track_by_id(connection, &crate::identity::source_track_id(&id, "1"))
        })
        .unwrap();
    assert_eq!(track.availability, Availability::Locked);
    assert_eq!(rig.refresh(&id).unwrap_err().code, "GATE_DENIED");
}

#[test]
fn credentials_are_kept_apart_and_a_refusal_marks_the_source() {
    let rig = Rig::new();
    let server = server();
    let accepted = Mock::given(method("GET"))
        .and(header("authorization", "Basic YW5uOmh1bnRlcjI="))
        .respond_with(manifest(vec![entry("1", "So What", "a.mp3")]));
    runtime().block_on(accepted.mount(&server));
    serve(
        &server,
        "/music/melody-manifest.json",
        ResponseTemplate::new(401),
    );

    let auth = SourceAuth::Basic {
        username: "ann".into(),
        password: "hunter2".into(),
    };
    let url = format!("{}/music/melody-manifest.json", server.uri());
    let id = rig.add(SourceKind::Manifest, url, auth).id;
    rig.refresh(&id).unwrap();
    assert_eq!(rig.source(&id).track_count, 1);
    let kept = rig.secrets.0.lock().unwrap()[&format!("melody/source/{id}")].clone();
    assert!(kept.contains("hunter2"));
    let stored: String = rig
        .db
        .read(|connection| {
            Ok(
                connection.query_row("SELECT url || config_json FROM sources", [], |row| {
                    row.get(0)
                })?,
            )
        })
        .unwrap();
    assert!(!stored.contains("hunter2"));

    let change = SourceChange {
        auth: Some(SourceAuth::Bearer {
            token: "wrong".into(),
        }),
        ..SourceChange::default()
    };
    runtime().block_on(rig.sources.update(&id, change)).unwrap();
    assert_eq!(rig.refresh(&id).unwrap_err().code, "SRC_AUTH_FAILED");
    let source = rig.source(&id);
    assert_eq!(source.status, SourceStatus::AuthFailed);
    // The tracks stay listed, unavailable.
    let page = rig
        .db
        .read(|connection| queries::tracks(connection, &TrackQuery::default()))
        .unwrap();
    assert_eq!(page.items[0].availability, Availability::Unavailable);

    rig.sources.remove(&id).unwrap();
    assert!(rig.secrets.0.lock().unwrap().is_empty());
    assert!(rig.column("title").is_empty());
}

#[test]
fn parts_are_read_and_an_unchanged_manifest_is_not_reread() {
    let rig = Rig::new();
    let server = server();
    let fresh = Mock::given(method("GET"))
        .and(path("/m.json"))
        .and(header("if-none-match", "\"v1\""))
        .respond_with(ResponseTemplate::new(304))
        .with_priority(1);
    runtime().block_on(fresh.mount(&server));
    serve(
        &server,
        "/m.json",
        ResponseTemplate::new(200)
            .insert_header("etag", "\"v1\"")
            .set_body_json(json!({
                "melodyManifest": 1,
                "parts": ["m.part-2.json"],
                "tracks": [entry("1", "One", "one.mp3")],
            })),
    );
    serve(
        &server,
        "/m.part-2.json",
        ResponseTemplate::new(200)
            .set_body_json(json!({ "tracks": [entry("2", "Two", "two.mp3")] })),
    );
    let url = format!("{}/m.json", server.uri());
    let id = rig.add(SourceKind::Manifest, url, SourceAuth::None).id;
    rig.refresh(&id).unwrap();
    rig.refresh(&id).unwrap();
    assert_eq!(rig.column("title"), ["One", "Two"]);
    let requests = runtime().block_on(server.received_requests()).unwrap();
    assert_eq!(requests.len(), 3);
}

#[test]
fn what_a_source_drops_goes_unless_it_is_cached() {
    let rig = Rig::new();
    let server = server();
    let both = vec![entry("1", "One", "1.mp3"), entry("2", "Two", "2.mp3")];
    let first = Mock::given(method("GET"))
        .and(path("/music/melody-manifest.json"))
        .respond_with(manifest(both))
        .up_to_n_times(1)
        .with_priority(1);
    runtime().block_on(first.mount(&server));
    serve(&server, "/music/melody-manifest.json", manifest(Vec::new()));
    let id = add_manifest(&rig, &server);
    rig.refresh(&id).unwrap();

    let kept = crate::identity::source_track_id(&id, "2");
    let key = kept.clone();
    rig.db
        .write(move |connection| {
            connection.execute(
                "INSERT INTO offline_cache (ref_key, source_id, path, complete)
                 VALUES (?1, 's', 'p', 1)",
                [key],
            )?;
            Ok(())
        })
        .unwrap();
    rig.refresh(&id).unwrap();
    assert_eq!(rig.column("title"), ["Two"]);
    let track = rig
        .db
        .read(|connection| queries::track_by_id(connection, &kept))
        .unwrap();
    assert_eq!(track.availability, Availability::Cached);
}

#[test]
fn refuses_addresses_and_sign_ins_that_are_not_allowed() {
    let rig = Rig::new();
    let add = |url: &str, kind, auth| {
        runtime()
            .block_on(rig.sources.add(crate::model::NewSource {
                kind,
                name: None,
                url: url.into(),
                auth,
            }))
            .unwrap_err()
            .code
    };
    for url in ["ftp://example.com/m.json", "not a url"] {
        assert_eq!(
            add(url, SourceKind::Manifest, SourceAuth::None),
            "SRC_URL_NOT_ALLOWED"
        );
    }
    assert_eq!(
        add(
            "http://8.8.8.8/m.json",
            SourceKind::Manifest,
            SourceAuth::None
        ),
        "SRC_URL_NOT_ALLOWED"
    );
    assert_eq!(
        add("http://127.0.0.1/", SourceKind::Subsonic, SourceAuth::None),
        "SRC_AUTH_INVALID"
    );
    assert!(rig.sources.list().unwrap().is_empty());
}

fn subsonic(body: Value) -> ResponseTemplate {
    let mut answer = body;
    answer["status"] = json!("ok");
    ResponseTemplate::new(200).set_body_json(json!({ "subsonic-response": answer }))
}

#[test]
fn a_subsonic_server_is_indexed_through_search() {
    let rig = Rig::new();
    let server = server();
    serve(&server, "/rest/ping", subsonic(json!({})));
    serve(
        &server,
        "/rest/search3",
        subsonic(json!({ "searchResult3": { "song": [
            { "id": "s1", "title": "So What", "artist": "Miles Davis", "album": "Kind of Blue",
              "duration": 562, "suffix": "flac", "genre": "Jazz", "track": 1 },
            { "id": "v1", "title": "A film", "isVideo": true },
        ] } })),
    );
    serve(
        &server,
        "/rest/getAlbumList2",
        subsonic(json!({ "albumList2": { "album": [
            { "id": "al1", "created": "2026-01-01T00:00:00Z" }
        ] } })),
    );
    let auth = SourceAuth::Basic {
        username: "ann".into(),
        password: "hunter2".into(),
    };
    let id = rig.add(SourceKind::Subsonic, server.uri(), auth).id;
    rig.refresh(&id).unwrap();

    assert_eq!(rig.column("title"), ["So What"]);
    assert_eq!(rig.column("CAST(duration_ms AS TEXT)"), ["562000"]);
    let url: String = rig
        .db
        .read(|connection| {
            Ok(connection
                .query_row("SELECT stream_url FROM source_tracks", [], |row| row.get(0))?)
        })
        .unwrap();
    // The stored address carries no sign-in.
    assert!(url.ends_with("/rest/stream?id=s1&format=raw"), "{url}");

    // Only what is newer is asked for the next time.
    rig.refresh(&id).unwrap();
    assert_eq!(rig.column("title"), ["So What"]);
    let searches = runtime()
        .block_on(server.received_requests())
        .unwrap()
        .iter()
        .filter(|request| request.url.path() == "/rest/search3")
        .count();
    assert_eq!(searches, 1);
}

#[test]
fn a_subsonic_refusal_is_an_auth_failure() {
    let rig = Rig::new();
    let server = server();
    let refused = Mock::given(method("GET"))
        .and(path("/rest/ping"))
        .and(query_param("apiKey", "old"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "subsonic-response": { "status": "failed", "error": { "code": 44 } }
        })));
    runtime().block_on(refused.mount(&server));
    let auth = SourceAuth::ApiKey { key: "old".into() };
    let id = rig.add(SourceKind::Subsonic, server.uri(), auth).id;
    assert_eq!(rig.refresh(&id).unwrap_err().code, "SRC_AUTH_FAILED");
    assert_eq!(rig.source(&id).status, SourceStatus::AuthFailed);
}
