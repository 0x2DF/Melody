use std::collections::HashMap;

use serde_json::{Value, json};
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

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

struct Fixture {
    server: MockServer,
    accounts: Accounts,
    secrets: Arc<Secrets>,
    events: EventBus,
    db: Database,
    dir: tempfile::TempDir,
}

impl Fixture {
    async fn new() -> Self {
        let server = MockServer::start().await;
        let (dir, db) = crate::db::temporary();
        let secrets = Arc::new(Secrets::default());
        let events = EventBus::new();
        let accounts = open(&server, &db, &events, &secrets, dir.path());
        Self {
            server,
            accounts,
            secrets,
            events,
            db,
            dir,
        }
    }

    /// The same data opened again, as after a restart.
    fn reopen(&self) -> Accounts {
        open(
            &self.server,
            &self.db,
            &self.events,
            &self.secrets,
            self.dir.path(),
        )
    }

    fn secret(&self, key: &str) -> Option<String> {
        self.secrets.get(key).unwrap()
    }

    /// Makes the cached session look `days` old.
    fn age(&self, days: i64) {
        let at = now_ms() - days * 24 * 60 * 60 * 1000;
        self.db
            .write(move |connection| {
                Ok(connection.execute("UPDATE account_cache SET refreshed_at = ?1", [at])?)
            })
            .unwrap();
    }

    async fn respond(&self, verb: &str, route: &str, status: u16, body: Value) {
        Mock::given(method(verb))
            .and(path(route))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&self.server)
            .await;
    }

    async fn serve_account(&self, tier: &str) {
        self.respond("POST", "/auth/v1/token", 200, tokens("refresh-1"))
            .await;
        self.respond(
            "GET",
            "/rest/v1/profiles",
            200,
            json!([{ "display_name": "Ada", "avatar_url": null, "tier": tier }]),
        )
        .await;
        self.respond(
            "GET",
            "/rest/v1/feature_gates",
            200,
            json!([{ "feature": "jam", "min_tier": "premium" }, { "feature": "unknown", "min_tier": "x" }]),
        )
        .await;
    }

    async fn sign_in(&self) {
        self.serve_account("registered").await;
        self.accounts
            .sign_in_password(" ada@example.test ", "password1")
            .await
            .unwrap();
    }
}

fn open(
    server: &MockServer,
    db: &Database,
    events: &EventBus,
    secrets: &Arc<Secrets>,
    dir: &Path,
) -> Accounts {
    Accounts::new(
        Config::new(Some(&server.uri()), Some("publishable")),
        db.clone(),
        events.clone(),
        secrets.clone(),
        dir.join("avatars"),
    )
    .unwrap()
}

fn tokens(refresh: &str) -> Value {
    json!({
        "access_token": "access",
        "refresh_token": refresh,
        "expires_in": 3600,
        "user": { "id": "user-1", "email": "ada@example.test" },
    })
}

#[tokio::test]
async fn signed_out_by_default_with_every_feature_gated() {
    let fixture = Fixture::new().await;
    let state = fixture.accounts.state().unwrap();
    assert!(state.configured && state.user.is_none() && state.reachable);
    assert_eq!(state.tier, Tier::Unregistered);
    assert_eq!(state.gates.len(), Feature::ALL.len());
    assert!(state.gates.iter().all(|g| g.min_tier == Tier::Registered));
    assert!(!fixture.accounts.can_use(Feature::Radio).unwrap());
}

#[tokio::test]
async fn a_build_without_a_backend_cannot_sign_in() {
    let (dir, db) = crate::db::temporary();
    let accounts = Accounts::new(
        None,
        db,
        EventBus::new(),
        Arc::new(Secrets::default()),
        dir.path().into(),
    )
    .unwrap();
    assert!(!accounts.state().unwrap().configured);
    let error = accounts.sign_in_password("a@b.c", "p").await.unwrap_err();
    assert_eq!(error.code, "AUTH_NOT_CONFIGURED");
}

#[tokio::test]
async fn signing_in_keeps_the_token_in_the_secret_store_only() {
    let fixture = Fixture::new().await;
    let mut events = fixture.events.subscribe();
    fixture.sign_in().await;

    let state = fixture.accounts.state().unwrap();
    let user = state.user.clone().unwrap();
    assert_eq!(
        (user.display_name.as_str(), user.email.as_str(), user.tier),
        ("Ada", "ada@example.test", Tier::Registered)
    );
    assert_eq!(fixture.secret(REFRESH_TOKEN).as_deref(), Some("refresh-1"));
    assert!(fixture.accounts.can_use(Feature::Radio).unwrap());
    assert!(!fixture.accounts.can_use(Feature::Jam).unwrap());
    let CoreEvent::AuthChanged(announced) = events.try_recv().unwrap() else {
        panic!("no auth:changed");
    };
    assert_eq!(*announced, state);
    assert!(!serde_json::to_string(&state).unwrap().contains("refresh"));
}

#[tokio::test]
async fn a_wrong_password_shows_the_servers_reason() {
    let fixture = Fixture::new().await;
    fixture
        .respond(
            "POST",
            "/auth/v1/token",
            400,
            json!({ "msg": "Invalid login credentials" }),
        )
        .await;
    let error = fixture
        .accounts
        .sign_in_password("ada@example.test", "nope")
        .await
        .unwrap_err();
    assert_eq!(
        (error.code.as_str(), error.message.as_str()),
        ("AUTH_REJECTED", "Invalid login credentials")
    );
    assert!(fixture.secret(REFRESH_TOKEN).is_none());
}

#[tokio::test]
async fn sign_up_may_need_the_address_confirmed() {
    let fixture = Fixture::new().await;
    Mock::given(method("POST"))
        .and(path("/auth/v1/signup"))
        .and(query_param("redirect_to", "melody://auth/callback"))
        .and(header("apikey", "publishable"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "id": "user-1" })))
        .mount(&fixture.server)
        .await;
    let outcome = fixture
        .accounts
        .sign_up("ada@example.test", "password1")
        .await
        .unwrap();
    assert_eq!(outcome, SignUpOutcome::ConfirmEmail);
    assert!(fixture.accounts.state().unwrap().user.is_none());
}

#[tokio::test]
async fn a_link_finishes_only_a_sign_in_this_app_started() {
    let fixture = Fixture::new().await;
    let link = "melody://auth/callback?code=abc";
    let error = fixture.accounts.open_link(link).await.unwrap_err();
    assert_eq!(error.code, "AUTH_LINK_EXPIRED");

    fixture
        .respond("POST", "/auth/v1/otp", 200, json!({}))
        .await;
    fixture
        .accounts
        .send_magic_link("ada@example.test")
        .await
        .unwrap();
    fixture.serve_account("registered").await;
    // Links that are not the callback are ignored.
    for other in [
        "melody://play?code=abc",
        "https://auth/callback?code=abc",
        "?",
    ] {
        fixture.accounts.open_link(other).await.unwrap();
    }
    assert!(fixture.accounts.state().unwrap().user.is_none());
    fixture.accounts.open_link(link).await.unwrap();
    assert!(fixture.accounts.state().unwrap().user.is_some());
    assert!(fixture.secret(VERIFIER).is_none());

    // The exchange carried the verifier that matches the challenge sent.
    let requests = fixture.server.received_requests().await.unwrap();
    let body = |route: &str| -> Value {
        let request = requests.iter().find(|r| r.url.path() == route).unwrap();
        serde_json::from_slice(&request.body).unwrap()
    };
    let verifier = body("/auth/v1/token")["code_verifier"].clone();
    assert_eq!(
        body("/auth/v1/otp")["code_challenge"],
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_str().unwrap()))
    );
}

#[tokio::test]
async fn the_google_address_carries_the_challenge() {
    let fixture = Fixture::new().await;
    let url = Url::parse(&fixture.accounts.google_url().await.unwrap()).unwrap();
    let query: HashMap<_, _> = url.query_pairs().into_owned().collect();
    assert_eq!(url.path(), "/auth/v1/authorize");
    assert_eq!(query["provider"], "google");
    assert_eq!(query["redirect_to"], "melody://auth/callback");
    assert_eq!(query["code_challenge_method"], "s256");
    let verifier = fixture.secret(VERIFIER).unwrap();
    assert_eq!(
        query["code_challenge"],
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier))
    );
}

#[tokio::test]
async fn offline_the_cached_tier_lasts_thirty_days() {
    let fixture = Fixture::new().await;
    fixture.sign_in().await;
    fixture.server.reset().await;
    fixture
        .respond("POST", "/auth/v1/token", 503, json!({}))
        .await;
    fixture
        .respond("GET", "/rest/v1/feature_gates", 503, json!({}))
        .await;

    let restarted = fixture.reopen();
    fixture.age(29);
    restarted.sync().await.unwrap();
    let state = restarted.state().unwrap();
    assert!(!state.reachable && !state.session_ended);
    assert_eq!(state.tier, Tier::Registered);
    // The gates fetched before are kept.
    assert!(!restarted.can_use(Feature::Jam).unwrap());

    fixture.age(31);
    let state = restarted.state().unwrap();
    assert_eq!(state.tier, Tier::Unregistered);
    assert!(state.user.is_some());
    assert!(fixture.secret(REFRESH_TOKEN).is_some());
}

#[tokio::test]
async fn a_rejected_refresh_signs_out() {
    let fixture = Fixture::new().await;
    fixture.sign_in().await;
    fixture.server.reset().await;
    fixture
        .respond(
            "POST",
            "/auth/v1/token",
            400,
            json!({ "msg": "Invalid Refresh Token" }),
        )
        .await;
    fixture
        .respond("GET", "/rest/v1/feature_gates", 200, json!([]))
        .await;

    let restarted = fixture.reopen();
    restarted.sync().await.unwrap();
    let state = restarted.state().unwrap();
    assert!(state.user.is_none() && state.session_ended);
    assert_eq!(state.tier, Tier::Unregistered);
    assert!(fixture.secret(REFRESH_TOKEN).is_none());
}

#[tokio::test]
async fn a_tier_change_arrives_with_the_next_sync() {
    let fixture = Fixture::new().await;
    fixture.sign_in().await;
    fixture.server.reset().await;
    fixture.serve_account("premium").await;
    fixture.accounts.sync().await.unwrap();
    assert_eq!(fixture.accounts.state().unwrap().tier, Tier::Premium);
    assert!(fixture.accounts.can_use(Feature::Jam).unwrap());
}

#[tokio::test]
async fn signing_out_works_offline_and_clears_the_session() {
    let fixture = Fixture::new().await;
    fixture.sign_in().await;
    fixture.server.reset().await;
    fixture.accounts.sign_out().await.unwrap();
    let state = fixture.accounts.state().unwrap();
    assert!(state.user.is_none() && !state.session_ended);
    assert!(fixture.secret(REFRESH_TOKEN).is_none());
}

#[tokio::test]
async fn a_cached_account_without_its_token_is_dropped() {
    let fixture = Fixture::new().await;
    fixture.sign_in().await;
    fixture.secrets.delete(REFRESH_TOKEN).unwrap();
    assert!(fixture.reopen().state().unwrap().user.is_none());
}

#[tokio::test]
async fn the_profile_is_edited_and_the_account_deleted() {
    let fixture = Fixture::new().await;
    fixture.sign_in().await;
    fixture
        .respond("PATCH", "/rest/v1/profiles", 204, json!(null))
        .await;
    fixture.accounts.set_display_name(" Grace ").await.unwrap();
    let state = fixture.accounts.state().unwrap();
    assert_eq!(state.user.unwrap().display_name, "Grace");
    let error = fixture.accounts.set_display_name("  ").await.unwrap_err();
    assert_eq!(error.code, "ACCOUNT_BAD_NAME");

    let error = fixture.accounts.delete_account().await.unwrap_err();
    assert_eq!(error.code, "AUTH_REJECTED", "the function is not there yet");
    assert!(fixture.accounts.state().unwrap().user.is_some());

    fixture
        .respond("DELETE", "/functions/v1/account", 200, json!({}))
        .await;
    fixture.accounts.delete_account().await.unwrap();
    assert!(fixture.accounts.state().unwrap().user.is_none());
}

#[tokio::test]
async fn an_avatar_is_uploaded_and_cached() {
    let fixture = Fixture::new().await;
    fixture.sign_in().await;
    Mock::given(method("POST"))
        .and(wiremock::matchers::path_regex(
            r"^/storage/v1/object/avatars/user-1/.+\.jpg$",
        ))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&fixture.server)
        .await;
    fixture
        .respond("PATCH", "/rest/v1/profiles", 204, json!(null))
        .await;
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(8, 8)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    fixture.accounts.set_avatar(&png).await.unwrap();
    let id = fixture
        .accounts
        .state()
        .unwrap()
        .user
        .unwrap()
        .avatar_id
        .unwrap();
    assert!(fixture.accounts.avatar_file(&id).is_some());
    assert!(fixture.accounts.avatar_file("../melody").is_none());

    fixture.accounts.sign_out().await.unwrap();
    assert!(fixture.accounts.avatar_file(&id).is_none());
}

#[tokio::test]
async fn signing_in_brings_the_preset_sources_and_unlocks_them() {
    let fixture = Fixture::new().await;
    fixture.serve_account("registered").await;
    let row = json!({ "id": "11111111-1111-1111-1111-111111111111", "kind": "internet_archive",
                      "name": "Internet Archive", "config": {}, "enabled": true, "sort": 2 });
    fixture
        .respond("GET", "/rest/v1/preset_sources", 200, json!([row]))
        .await;

    fixture
        .accounts
        .sign_in_password("a@example.com", "password")
        .await
        .unwrap();

    let (name, unlocked): (String, bool) = fixture
        .db
        .read(|connection| {
            Ok(connection.query_row(
                "SELECT name, (SELECT presets_unlocked FROM source_access)
                 FROM sources WHERE is_preset",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?)
        })
        .unwrap();
    assert_eq!((name.as_str(), unlocked), ("Internet Archive", true));

    fixture.accounts.sign_out().await.unwrap();
    let unlocked: bool = fixture
        .db
        .read(|connection| {
            Ok(
                connection.query_row("SELECT presets_unlocked FROM source_access", [], |row| {
                    row.get(0)
                })?,
            )
        })
        .unwrap();
    assert!(!unlocked);
}
