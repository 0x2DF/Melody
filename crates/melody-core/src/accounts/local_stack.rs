//! The whole account flow against `supabase start`, including the emailed
//! links. Run with `pnpm test:stack`.

use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;

const MAIL: &str = "http://127.0.0.1:54324/api/v1";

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

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set; use pnpm test:stack"))
}

fn device(secrets: &Arc<Secrets>) -> (tempfile::TempDir, Accounts) {
    let (dir, db) = crate::db::temporary();
    let config = Config::new(
        Some(&variable("MELODY_SUPABASE_URL")),
        Some(&variable("MELODY_SUPABASE_KEY")),
    );
    let accounts = Accounts::new(
        config,
        db,
        EventBus::new(),
        secrets.clone(),
        dir.path().join("avatars"),
    )
    .unwrap();
    (dir, accounts)
}

/// Follows the newest emailed link as a browser would, up to the app's own link.
async fn emailed_link(email: &str) -> String {
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    for _ in 0..50 {
        let search = format!("{MAIL}/search?query=to:{email}");
        let found: Value = http.get(search).send().await.unwrap().json().await.unwrap();
        if let Some(id) = found["messages"][0]["ID"].as_str() {
            let message = format!("{MAIL}/message/{id}");
            let body: Value = http
                .get(message)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let text = body["Text"].as_str().unwrap();
            let start = text.find("http").unwrap();
            let link: String = text[start..]
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != ')')
                .collect();
            let response = http.get(link).send().await.unwrap();
            let location = response.headers()["location"].to_str().unwrap().to_owned();
            let delete = format!("{MAIL}/messages");
            http.delete(delete)
                .json(&json!({ "IDs": [id] }))
                .send()
                .await
                .unwrap();
            return location;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    panic!("no email for {email}");
}

/// What an administrator does in the dashboard.
async fn set_tier(user_id: &str, tier: &str) {
    let key = variable("MELODY_TEST_SERVICE_KEY");
    let url = format!(
        "{}/rest/v1/profiles?id=eq.{user_id}",
        variable("MELODY_SUPABASE_URL")
    );
    let response = reqwest::Client::new()
        .patch(url)
        .header("apikey", &key)
        .bearer_auth(&key)
        .json(&json!({ "tier": tier }))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success(), "{}", response.status());
}

#[tokio::test]
#[ignore = "needs `supabase start`"]
async fn accounts_work_against_the_local_stack() {
    let email = format!("{}@example.test", uuid::Uuid::new_v4().simple());
    let secrets = Arc::new(Secrets::default());
    let (_dir, accounts) = device(&secrets);
    let user = |accounts: &Accounts| accounts.state().unwrap().user.expect("signed in");

    // Sign up, then confirm the address through the emailed link.
    let outcome = accounts.sign_up(&email, "password-1").await.unwrap();
    assert_eq!(outcome, SignUpOutcome::ConfirmEmail);
    let link = emailed_link(&email).await;
    assert!(link.starts_with("melody://auth/callback?code="), "{link}");
    accounts.open_link(&link).await.unwrap();
    assert_eq!(user(&accounts).tier, Tier::Registered);
    assert!(accounts.can_use(Feature::Radio).unwrap());

    // The profile.
    accounts.set_display_name("Ada Lovelace").await.unwrap();
    let mut png = Vec::new();
    image::DynamicImage::new_rgb8(300, 200)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    accounts.set_avatar(&png).await.unwrap();
    // A second picture replaces the first.
    accounts.set_avatar(&png).await.unwrap();

    // A tier set by an administrator arrives, and the session survives a restart.
    set_tier(&user(&accounts).user_id, "premium").await;
    accounts.sync().await.unwrap();
    assert_eq!(accounts.state().unwrap().tier, Tier::Premium);

    // Password, then magic link, on another device, which downloads the avatar.
    accounts.sign_out().await.unwrap();
    assert!(accounts.state().unwrap().user.is_none());
    let other = Arc::new(Secrets::default());
    let (_dir2, second) = device(&other);
    let error = second
        .sign_in_password(&email, "wrong-password")
        .await
        .unwrap_err();
    assert_eq!(error.code, "AUTH_REJECTED", "{error}");
    second.sign_in_password(&email, "password-1").await.unwrap();
    assert_eq!(user(&second).display_name, "Ada Lovelace");
    assert!(user(&second).avatar_id.is_some(), "avatar not downloaded");
    second.sign_out().await.unwrap();
    second.send_magic_link(&email).await.unwrap();
    second.open_link(&emailed_link(&email).await).await.unwrap();
    assert_eq!(user(&second).email, email);

    // Deletion removes the account and signs out.
    second.delete_account().await.unwrap();
    assert!(second.state().unwrap().user.is_none());
    let error = second
        .sign_in_password(&email, "password-1")
        .await
        .unwrap_err();
    assert_eq!(error.code, "AUTH_REJECTED", "{error}");
}
