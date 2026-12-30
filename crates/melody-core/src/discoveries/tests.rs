use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::*;
use crate::accounts::Config;
use crate::platform::SecretStore;

const TABLE: &str = "/rest/v1/discoveries";

#[derive(Default)]
struct Secrets(Mutex<HashMap<String, String>>);

impl SecretStore for Secrets {
    fn get(&self, key: &str) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }

    fn delete(&self, key: &str) -> Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

struct Rig {
    server: MockServer,
    accounts: Accounts,
    discoveries: Discoveries,
    _dir: tempfile::TempDir,
}

impl Rig {
    async fn signed_out() -> Self {
        let server = MockServer::start().await;
        let (dir, db) = crate::db::temporary();
        let events = EventBus::new();
        let accounts = Accounts::new(
            Config::new(Some(&server.uri()), Some("key")),
            db.clone(),
            events.clone(),
            Arc::new(Secrets::default()),
            dir.path().join("avatars"),
        )
        .unwrap();
        let youtube = YouTube::at(&format!("{}/results", server.uri())).unwrap();
        let discoveries = Discoveries::with_youtube(accounts.clone(), db, events, youtube).unwrap();
        Self {
            server,
            accounts,
            discoveries,
            _dir: dir,
        }
    }

    async fn new() -> Self {
        let rig = Self::signed_out().await;
        rig.sign_in("user-1").await;
        rig
    }

    async fn sign_in(&self, user: &str) {
        self.server.reset().await;
        let tokens = json!({
            "access_token": "access",
            "refresh_token": "refresh",
            "expires_in": 3600,
            "user": { "id": user, "email": "ada@example.test" },
        });
        self.answer("POST", "/auth/v1/token", 200, tokens).await;
        self.answer("POST", "/auth/v1/logout", 204, json!(null))
            .await;
        self.answer("GET", "/rest/v1/profiles", 200, json!([]))
            .await;
        self.answer("GET", "/rest/v1/preset_sources", 200, json!([]))
            .await;
        self.answer("GET", "/rest/v1/feature_gates", 200, json!([]))
            .await;
        self.accounts
            .sign_in_password("ada@example.test", "password")
            .await
            .unwrap();
    }

    async fn answer(&self, verb: &str, route: &str, status: u16, body: Value) {
        Mock::given(method(verb))
            .and(path(route))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&self.server)
            .await;
    }

    /// What the backend accepts, and answers a pull with.
    async fn backend(&self, rows: Value) {
        self.answer("POST", TABLE, 201, json!(null)).await;
        self.answer("PATCH", TABLE, 204, json!(null)).await;
        self.answer("GET", TABLE, 200, rows).await;
    }

    async fn sent(&self, verb: &str) -> Vec<Request> {
        let all = self.server.received_requests().await.unwrap();
        all.into_iter()
            .filter(|r| r.method.as_str() == verb && r.url.path() == TABLE)
            .collect()
    }

    fn titles(&self) -> Vec<String> {
        let list = self.discoveries.list().unwrap();
        list.into_iter().map(|d| d.title).collect()
    }
}

fn song(artist: &str, title: &str) -> DiscoveryChange {
    DiscoveryChange {
        artist: Some(artist.into()),
        title: Some(title.into()),
        ..Default::default()
    }
}

fn row(id: &str, title: &str) -> Value {
    json!({
        "id": id, "title": title, "artist": "Artist", "album": null, "genre": "Pop",
        "reference_url": null, "note": null, "video_id": null, "status": "to_listen",
        "favorite": false, "added_via": "assistant", "track_key": null,
        "created_at": "2026-12-30T10:00:00.123456+00:00",
        "updated_at": "2026-12-30T10:00:00.123456+00:00", "deleted_at": null,
    })
}

#[tokio::test]
async fn needs_a_signed_in_user() {
    let rig = Rig::signed_out().await;
    assert_eq!(rig.discoveries.list().unwrap_err().code, "GATE_DENIED");
    let refused = rig.discoveries.add(song("a", "b")).unwrap_err();
    assert_eq!(refused.code, "GATE_DENIED");
    assert_eq!(rig.discoveries.unsent().unwrap(), 0);
}

#[tokio::test]
async fn adds_edits_and_deletes() {
    let rig = Rig::new().await;
    let list = &rig.discoveries;
    let added = list
        .add(DiscoveryChange {
            album: Some("  The Art\nof Loving ".into()),
            video: Some("https://youtu.be/3sur4BmjQt8?t=4".into()),
            ..song(" Olivia Dean ", "So Easy")
        })
        .unwrap();
    assert_eq!(added.artist, "Olivia Dean");
    assert_eq!(added.album.as_deref(), Some("The Art of Loving"));
    assert_eq!(added.video_id.as_deref(), Some("3sur4BmjQt8"));
    assert_eq!(list.list().unwrap(), std::slice::from_ref(&added));

    let changed = list
        .update(
            &added.id,
            DiscoveryChange {
                status: Some(DiscoveryStatus::Added),
                favorite: Some(true),
                album: Some(String::new()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(changed.status, DiscoveryStatus::Added);
    assert!(changed.favorite && changed.album.is_none());
    assert_eq!(changed.title, "So Easy");

    list.delete(&added.id).unwrap();
    assert!(list.list().unwrap().is_empty());
    assert_eq!(
        list.delete(&added.id).unwrap_err().code,
        "DISCOVERY_NOT_FOUND"
    );
}

#[tokio::test]
async fn refuses_what_is_listed_or_not_valid() {
    let rig = Rig::new().await;
    let list = &rig.discoveries;
    let first = list.add(song("Beyoncé", "Halo")).unwrap();
    let refused = list.add(song("beyonce", "HALO (Remastered)")).unwrap_err();
    assert_eq!(refused.code, "DISCOVERY_EXISTS");
    assert!(refused.message.contains("To listen"), "{}", refused.message);
    // A song that lacks a name is never a duplicate.
    list.add(song("", "Halo")).unwrap();
    let other = list.add(song("", "Halo")).unwrap();
    // Unless completing it makes it one.
    let refused = list.update(&other.id, song("Beyoncé", "Halo")).unwrap_err();
    assert_eq!(refused.code, "DISCOVERY_EXISTS");
    list.update(&first.id, song("Beyoncé", "Halo")).unwrap();

    let with = |change: fn(&mut DiscoveryChange)| {
        let mut new = song("x", "y");
        change(&mut new);
        list.add(new).unwrap_err().code
    };
    assert_eq!(
        list.add(song(" ", "")).unwrap_err().code,
        "DISCOVERY_INVALID"
    );
    for refused in [
        with(|new| new.title = Some("x".repeat(301))),
        with(|new| new.reference_url = Some("http://a.example".into())),
        with(|new| new.reference_url = Some("javascript:alert(1)".into())),
        with(|new| new.video = Some("https://evil.example/watch?v=3sur4BmjQt8".into())),
    ] {
        assert_eq!(refused, "DISCOVERY_INVALID");
    }
}

#[tokio::test]
async fn sends_additions_and_only_the_changed_fields() {
    let rig = Rig::new().await;
    rig.backend(json!([])).await;
    let added = rig.discoveries.add(song("Artist", "One")).unwrap();
    assert_eq!(rig.discoveries.unsent().unwrap(), 1);
    // The answer to the pull lacks the new row, as if it had been removed.
    rig.discoveries.sync().await.unwrap();
    assert_eq!(rig.discoveries.unsent().unwrap(), 0);
    let sent: Value = rig.sent("POST").await[0].body_json().unwrap();
    assert_eq!(sent[0]["id"], json!(added.id));
    assert_eq!(sent[0]["added_via"], "user");
    assert_eq!(sent[0]["track_key"], json!(track_key("Artist", "One")));
    assert!(sent[0].get("user_id").is_none());

    let kept = rig.discoveries.add(song("Artist", "Two")).unwrap();
    rig.server.reset().await;
    let mut there = row(&kept.id, "Two");
    there["genre"] = json!(null);
    rig.backend(json!([there])).await;
    rig.discoveries.sync().await.unwrap();
    let favorite = DiscoveryChange {
        favorite: Some(true),
        ..Default::default()
    };
    rig.discoveries.update(&kept.id, favorite).unwrap();
    rig.discoveries.sync().await.unwrap();
    let patches = rig.sent("PATCH").await;
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].url.query(), Some(&*format!("id=eq.{}", kept.id)));
    assert_eq!(
        patches[0].body_json::<Value>().unwrap(),
        json!({ "favorite": true })
    );
}

#[tokio::test]
async fn takes_in_changes_and_keeps_unsent_ones() {
    let rig = Rig::new().await;
    rig.backend(json!([row("a", "One"), row("b", "Two")])).await;
    rig.discoveries.sync().await.unwrap();
    let list = rig.discoveries.list().unwrap();
    assert_eq!(rig.titles(), ["One", "Two"]);
    assert_eq!(list[0].added_via, AddedVia::Assistant);
    assert_eq!(list[0].created_at, 1_798_624_800_123);

    // Offline: the change is kept.
    rig.server.reset().await;
    rig.answer("PATCH", TABLE, 503, json!({})).await;
    rig.discoveries.update("a", song("Artist", "Mine")).unwrap();
    let error = rig.discoveries.sync().await.unwrap_err();
    assert_eq!(error.code, "NET_OFFLINE");
    assert_eq!(rig.discoveries.unsent().unwrap(), 1);

    // Back: another device renamed one and deleted the other.
    rig.server.reset().await;
    let mut gone = row("b", "Two");
    gone["deleted_at"] = json!("2026-12-30T11:00:00+00:00");
    let mut theirs = row("a", "Mine");
    theirs["note"] = json!("from the phone");
    rig.answer("PATCH", TABLE, 204, json!(null)).await;
    Mock::given(method("GET"))
        .and(path(TABLE))
        .and(query_param("updated_at", "gte.2026-12-30T09:55:00.123Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([gone, theirs])))
        .mount(&rig.server)
        .await;
    rig.discoveries.sync().await.unwrap();
    assert_eq!(rig.titles(), ["Mine"]);
    let list = rig.discoveries.list().unwrap();
    assert_eq!(list[0].note.as_deref(), Some("from the phone"));
    assert_eq!(rig.discoveries.unsent().unwrap(), 0);
}

#[tokio::test]
async fn gives_way_to_a_song_another_device_added_first() {
    let rig = Rig::new().await;
    rig.discoveries.add(song("Artist", "One")).unwrap();
    rig.answer("POST", TABLE, 409, json!({ "code": "23505" }))
        .await;
    rig.answer("GET", TABLE, 200, json!([row("theirs", "One")]))
        .await;
    rig.discoveries.sync().await.unwrap();
    let list = rig.discoveries.list().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, "theirs");
    assert_eq!(rig.discoveries.unsent().unwrap(), 0);
}

#[tokio::test]
async fn signing_out_or_changing_user_leaves_nothing_behind() {
    let rig = Rig::new().await;
    rig.discoveries.add(song("Artist", "One")).unwrap();
    rig.accounts.sign_out().await.unwrap();
    rig.sign_in("user-1").await;
    assert!(rig.titles().is_empty());
    assert_eq!(rig.discoveries.unsent().unwrap(), 0);

    rig.discoveries.add(song("Artist", "Two")).unwrap();
    rig.sign_in("user-2").await;
    assert!(rig.titles().is_empty());
    rig.sign_in("user-1").await;
    assert!(rig.titles().is_empty());
}

#[tokio::test]
async fn a_session_the_backend_ends_keeps_the_list_for_the_same_user() {
    let rig = Rig::new().await;
    rig.discoveries.add(song("Artist", "One")).unwrap();
    rig.server.reset().await;
    rig.answer("POST", "/auth/v1/token", 400, json!({})).await;
    rig.accounts.sync().await.unwrap();
    assert_eq!(rig.discoveries.list().unwrap_err().code, "GATE_DENIED");
    rig.sign_in("user-1").await;
    assert_eq!(rig.titles(), ["One"]);
    assert_eq!(rig.discoveries.unsent().unwrap(), 1);
}

#[tokio::test]
async fn an_answer_for_a_user_who_left_is_dropped() {
    let rig = Rig::new().await;
    let rows: Vec<_> = serde_json::from_value(json!([row("a", "One")])).unwrap();
    let db = &rig.discoveries.inner.db;
    assert!(!store::take(db, "someone-else", rows, true, now_ms()).unwrap());
    assert!(rig.titles().is_empty());
}

const LIST: &str = r#"[
  { "artist": "Olivia Dean", "song": "So Easy", "album": "", "genre": "Pop", "disc": "",
    "reference": "https://music.apple.com/us/album/1?i=2", "source": "itunes" },
  { "artist": "Leon Bogod", "song": "Memories", "album": "Memories", "genre": "Trance",
    "disc": "Yeiskomp Records (YR1461)", "reference": "YR1461" },
  { "artist": "", "song": "Rasputin", "genre": "Misc" },
  { "artist": "", "song": "", "genre": "Cumbia villera" },
  { "artist": "OLIVIA DEAN", "song": "So easy" }
]"#;
const PLAYER: &str = r#"{
  "prefs": { "olivia dean|so easy": "fav", "|rasputin": "dislike" },
  "videos": {
    "olivia dean|so easy": { "results": [{ "id": "3sur4BmjQt8" }, { "id": "loCyhbe8IFs" }] },
    "leon bogod|memories": { "chosen": "abcdefghijk", "results": [{ "id": "3sur4BmjQt8" }] },
    "|rasputin": { "results": [{ "id": "not an id" }] }
  }
}"#;

#[tokio::test]
async fn imports_the_explore_music_list_once() {
    let rig = Rig::new().await;
    let list = &rig.discoveries;
    let with_bom = [b"\xef\xbb\xbf", LIST.as_bytes()].concat();
    let result = list.import(&with_bom, Some(PLAYER.as_bytes())).unwrap();
    assert_eq!((result.imported, result.skipped), (3, 2));
    assert_eq!(rig.titles(), ["So Easy", "Memories", "Rasputin"]);
    let songs = list.list().unwrap();
    assert!(songs[0].favorite);
    assert_eq!(songs[0].video_id.as_deref(), Some("3sur4BmjQt8"));
    assert_eq!(
        songs[0].reference_url.as_deref(),
        Some("https://music.apple.com/us/album/1?i=2")
    );
    assert_eq!(songs[1].video_id.as_deref(), Some("abcdefghijk"));
    assert_eq!(
        songs[1].note.as_deref(),
        Some("Disc: Yeiskomp Records (YR1461)\nReference: YR1461")
    );
    assert_eq!(songs[2].status, DiscoveryStatus::Dismissed);
    assert_eq!(songs[2].video_id, None);
    assert!(songs.iter().all(|song| song.added_via == AddedVia::Import));

    let again = list.import(LIST.as_bytes(), None).unwrap();
    assert_eq!((again.imported, again.skipped), (0, 5));
}

#[tokio::test]
async fn reads_back_what_it_exports_and_refuses_other_files() {
    let rig = Rig::new().await;
    let list = &rig.discoveries;
    list.import(LIST.as_bytes(), Some(PLAYER.as_bytes()))
        .unwrap();
    let before = list.list().unwrap();
    let file = list.export().unwrap();
    for song in &before {
        list.delete(&song.id).unwrap();
    }
    assert_eq!(list.import(&file, None).unwrap().imported, 3);
    let after = list.list().unwrap();
    for (mut old, new) in before.into_iter().zip(after) {
        old.id = new.id.clone();
        assert_eq!(old, new);
    }
    for file in ["", "{}", "[1]", r#"{ "melodyDiscoveries": 2 }"#, "3"] {
        let refused = list.import(file.as_bytes(), None).unwrap_err();
        assert_eq!(refused.code, "DISCOVERY_INVALID", "{file}");
    }
}

fn results_page(videos: &Value) -> String {
    let data = json!({ "contents": [{ "list": videos }] });
    format!("<html><script>var ytInitialData = {data};</script><p>rest</p></html>")
}

#[tokio::test]
async fn finds_videos_and_keeps_the_first() {
    let rig = Rig::new().await;
    let added = rig.discoveries.add(song("Ada & Bob", "Déjà vu")).unwrap();
    let page = results_page(&json!([
        { "videoRenderer": { "videoId": "liveliveliv", "title": { "simpleText": "Live now" } } },
        { "videoRenderer": { "videoId": "3sur4BmjQt8",
            "title": { "runs": [{ "text": "Déjà " }, { "text": "vu" }] },
            "ownerText": { "runs": [{ "text": "Ada" }] },
            "lengthText": { "simpleText": "3:17" } } },
        { "videoRenderer": { "videoId": "\"><script>", "lengthText": { "simpleText": "1:00" } } },
        { "videoRenderer": { "videoId": "loCyhbe8IFs", "lengthText": { "simpleText": "2:00" } } }
    ]));
    Mock::given(method("GET"))
        .and(path("/results"))
        .and(query_param("search_query", "Ada & Bob Déjà vu"))
        .respond_with(ResponseTemplate::new(200).set_body_string(page))
        .mount(&rig.server)
        .await;
    let found = rig.discoveries.videos(&added.id).await.unwrap();
    let ids: Vec<_> = found.iter().map(|video| &*video.video_id).collect();
    assert_eq!(ids, ["3sur4BmjQt8", "loCyhbe8IFs"]);
    assert_eq!(
        (&*found[0].title, &*found[0].channel, &*found[0].length),
        ("Déjà vu", "Ada", "3:17")
    );
    let kept = &rig.discoveries.list().unwrap()[0];
    assert_eq!(kept.video_id.as_deref(), Some("3sur4BmjQt8"));

    // Looking again leaves the user's choice alone.
    let choice = DiscoveryChange {
        video: Some("loCyhbe8IFs".into()),
        ..Default::default()
    };
    rig.discoveries.update(&added.id, choice).unwrap();
    rig.discoveries.videos(&added.id).await.unwrap();
    let page = rig.discoveries.page(&added.id, DiscoveryPage::Video);
    assert_eq!(page.unwrap(), "https://www.youtube.com/watch?v=loCyhbe8IFs");
}

#[tokio::test]
async fn says_when_videos_cannot_be_searched() {
    let rig = Rig::new().await;
    let added = rig.discoveries.add(song("a", "b")).unwrap();
    let error = rig.discoveries.videos(&added.id).await.unwrap_err();
    assert_eq!(error.code, "VIDEO_SEARCH_FAILED");
    let page = ResponseTemplate::new(200).set_body_string("<html>changed</html>");
    Mock::given(path("/results"))
        .respond_with(page)
        .mount(&rig.server)
        .await;
    let error = rig.discoveries.videos(&added.id).await.unwrap_err();
    assert_eq!(error.code, "VIDEO_SEARCH_FAILED");
    assert_eq!(rig.discoveries.list().unwrap()[0].video_id, None);
}

#[test]
fn reads_only_youtube_links() {
    for link in [
        "3sur4BmjQt8",
        " https://www.youtube.com/watch?list=x&v=3sur4BmjQt8 ",
        "youtube.com/watch?v=3sur4BmjQt8",
        "https://youtu.be/3sur4BmjQt8?si=abc",
        "https://m.youtube.com/shorts/3sur4BmjQt8",
        "https://music.youtube.com/watch?v=3sur4BmjQt8",
    ] {
        assert_eq!(
            youtube::video_id(link).as_deref(),
            Some("3sur4BmjQt8"),
            "{link}"
        );
    }
    for link in [
        "",
        "https://youtube.com.evil.example/watch?v=3sur4BmjQt8",
        "https://www.youtube.com/watch?v=short",
        "https://www.youtube.com/@channel",
        "https://vimeo.com/12345678901",
    ] {
        assert_eq!(youtube::video_id(link), None, "{link}");
    }
}

/// Asks YouTube itself. Run it when lookups stop working.
#[tokio::test]
#[ignore = "needs the internet"]
async fn youtube_still_answers_in_the_known_shape() {
    let found = YouTube::live().search("Olivia Dean So Easy").await.unwrap();
    assert!(!found.is_empty());
    println!("{found:#?}");
}
