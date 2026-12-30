//! The Supabase endpoints the app uses: Auth, REST, Storage and Functions.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode, redirect};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;

use crate::error::AppError;
use crate::model::{AddedVia, DiscoveryStatus, Tier};
use crate::sources::PresetRow;

pub const REDIRECT: &str = "melody://auth/callback";

const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_MESSAGE: usize = 200;

/// Where the backend is. The key is the publishable one, which is not a secret.
#[derive(Debug, Clone)]
pub struct Config {
    url: Url,
    key: String,
}

impl Config {
    /// `None` unless both are set and the URL is `https`, or `http` to this
    /// machine for the local stack.
    pub fn new(url: Option<&str>, key: Option<&str>) -> Option<Self> {
        let (url, key) = (url?.trim(), key?.trim());
        let url = Url::parse(url).ok()?;
        let local = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
        let allowed = url.scheme() == "https" || (url.scheme() == "http" && local);
        (allowed && !key.is_empty()).then(|| Self {
            url,
            key: key.to_owned(),
        })
    }
}

#[derive(Debug)]
pub enum ApiError {
    /// No answer, or one that says to try again later.
    Unreachable,
    RateLimited,
    Rejected {
        status: u16,
        message: String,
    },
}

impl ApiError {
    /// Whether a refresh answered this way means the session is over.
    pub fn ends_the_session(&self) -> bool {
        matches!(self, ApiError::Rejected { status, .. } if matches!(status, 400 | 401 | 403))
    }
}

impl From<ApiError> for AppError {
    fn from(error: ApiError) -> Self {
        match error {
            ApiError::Unreachable => AppError::new(
                "NET_OFFLINE",
                "Melody's servers can't be reached. Check your connection and try again.",
            )
            .retryable(),
            ApiError::RateLimited => AppError::new(
                "AUTH_RATE_LIMITED",
                "Too many attempts. Wait a little and try again.",
            )
            .retryable(),
            ApiError::Rejected { message, .. } => AppError::new("AUTH_REJECTED", message),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct AuthUser {
    pub id: String,
    #[serde(default)]
    pub email: String,
}

#[derive(Deserialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    /// Seconds the access token lasts.
    pub expires_in: u64,
    pub user: AuthUser,
}

impl Tokens {
    /// The tier claim of the access token. It is only read, never trusted for
    /// anything the server does, so its signature is not checked.
    pub fn tier_claim(&self) -> Option<Tier> {
        let payload = self.access_token.split('.').nth(1)?;
        let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
        serde_json::from_value(claims.get("tier")?.clone()).ok()
    }
}

#[derive(Debug, Deserialize)]
pub struct Profile {
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub tier: Tier,
}

#[derive(Debug, Deserialize)]
pub struct GateRow {
    pub feature: String,
    pub min_tier: String,
}

/// A discovery as the backend holds it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DiscoveryRow {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub genre: Option<String>,
    pub reference_url: Option<String>,
    pub note: Option<String>,
    pub video_id: Option<String>,
    pub status: DiscoveryStatus,
    pub favorite: bool,
    pub added_via: AddedVia,
    pub track_key: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
}

#[derive(Clone)]
pub struct Api {
    config: Config,
    client: Client,
}

impl Api {
    pub fn new(config: Config) -> Result<Self, AppError> {
        let client = Client::builder()
            .timeout(TIMEOUT)
            // None of these endpoints redirect, and a credential must not follow one.
            .redirect(redirect::Policy::none())
            .user_agent(concat!("Melody/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| {
                tracing::error!(%error, "could not set up the HTTP client");
                AppError::new("INTERNAL", "Something went wrong.")
            })?;
        Ok(Self { config, client })
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.config.url.as_str().trim_end_matches('/'))
    }

    fn request(&self, method: Method, path: &str, token: Option<&str>) -> RequestBuilder {
        let request = self
            .client
            .request(method, self.url(path))
            .header("apikey", &self.config.key);
        match token {
            Some(token) => request.bearer_auth(token),
            None => request,
        }
    }

    /// The address of an auth endpoint that sends the user back to the app.
    fn redirecting(&self, path: &str, query: &[(&str, &str)]) -> String {
        let mut url = url::form_urlencoded::Serializer::new(String::new());
        url.extend_pairs(query);
        url.append_pair("redirect_to", REDIRECT);
        format!("{}?{}", self.url(path), url.finish())
    }

    /// The address that starts a sign-in with Google in the browser.
    pub fn google_url(&self, challenge: &str) -> String {
        self.redirecting(
            "/auth/v1/authorize",
            &[
                ("provider", "google"),
                ("code_challenge", challenge),
                ("code_challenge_method", "s256"),
            ],
        )
    }

    async fn token(&self, grant: &str, body: Value) -> Result<Tokens, ApiError> {
        let path = format!("/auth/v1/token?grant_type={grant}");
        decode(send(self.request(Method::POST, &path, None).json(&body)).await?).await
    }

    pub async fn password(&self, email: &str, password: &str) -> Result<Tokens, ApiError> {
        self.token("password", json!({ "email": email, "password": password }))
            .await
    }

    pub async fn refresh(&self, refresh_token: &str) -> Result<Tokens, ApiError> {
        self.token("refresh_token", json!({ "refresh_token": refresh_token }))
            .await
    }

    pub async fn exchange(&self, code: &str, verifier: &str) -> Result<Tokens, ApiError> {
        self.token(
            "pkce",
            json!({ "auth_code": code, "code_verifier": verifier }),
        )
        .await
    }

    fn emailed(&self, path: &str, body: Value) -> RequestBuilder {
        self.client
            .post(self.redirecting(path, &[]))
            .header("apikey", &self.config.key)
            .json(&body)
    }

    /// The tokens, or `None` when the address has to be confirmed first.
    pub async fn sign_up(
        &self,
        email: &str,
        password: &str,
        challenge: &str,
    ) -> Result<Option<Tokens>, ApiError> {
        let request = self.emailed(
            "/auth/v1/signup",
            json!({
                "email": email,
                "password": password,
                "code_challenge": challenge,
                "code_challenge_method": "s256",
            }),
        );
        let body: Value = decode(send(request).await?).await?;
        if body.get("access_token").is_none() {
            return Ok(None);
        }
        serde_json::from_value(body)
            .map(Some)
            .map_err(|_| ApiError::Unreachable)
    }

    pub async fn magic_link(&self, email: &str, challenge: &str) -> Result<(), ApiError> {
        let request = self.emailed(
            "/auth/v1/otp",
            json!({
                "email": email,
                "create_user": true,
                "code_challenge": challenge,
                "code_challenge_method": "s256",
            }),
        );
        send(request).await.map(drop)
    }

    pub async fn sign_out(&self, token: &str) -> Result<(), ApiError> {
        send(self.request(Method::POST, "/auth/v1/logout?scope=local", Some(token)))
            .await
            .map(drop)
    }

    pub async fn profile(&self, token: &str, user_id: &str) -> Result<Option<Profile>, ApiError> {
        let path = format!("/rest/v1/profiles?id=eq.{user_id}&select=display_name,avatar_url,tier");
        let rows: Vec<Profile> =
            decode(send(self.request(Method::GET, &path, Some(token))).await?).await?;
        Ok(rows.into_iter().next())
    }

    pub async fn update_profile(
        &self,
        token: &str,
        user_id: &str,
        changes: Value,
    ) -> Result<(), ApiError> {
        let path = format!("/rest/v1/profiles?id=eq.{user_id}");
        send(
            self.request(Method::PATCH, &path, Some(token))
                .json(&changes),
        )
        .await
        .map(drop)
    }

    pub async fn gates(&self, token: Option<&str>) -> Result<Vec<GateRow>, ApiError> {
        let path = "/rest/v1/feature_gates?select=feature,min_tier";
        decode(send(self.request(Method::GET, path, token)).await?).await
    }

    /// The preset sources, which only a caller who meets the `explore` gate
    /// is shown.
    pub(crate) async fn presets(&self, token: &str) -> Result<Vec<PresetRow>, ApiError> {
        let path = "/rest/v1/preset_sources?select=id,kind,name,config,enabled,sort";
        decode(send(self.request(Method::GET, path, Some(token))).await?).await
    }

    /// Adds discoveries. One whose id is there already was sent before, and is
    /// left as it is.
    pub async fn add_discoveries(&self, token: &str, rows: &[Value]) -> Result<(), ApiError> {
        let path = "/rest/v1/discoveries?on_conflict=id";
        let request = self
            .request(Method::POST, path, Some(token))
            .header("prefer", "resolution=ignore-duplicates,return=minimal")
            .json(rows);
        send(request).await.map(drop)
    }

    pub async fn change_discovery(
        &self,
        token: &str,
        id: &str,
        fields: &Value,
    ) -> Result<(), ApiError> {
        let path = format!("/rest/v1/discoveries?id=eq.{id}");
        let request = self
            .request(Method::PATCH, &path, Some(token))
            .header("prefer", "return=minimal")
            .json(fields);
        send(request).await.map(drop)
    }

    /// One page of the discoveries changed since `since`, or of all that are
    /// not deleted.
    pub async fn discoveries(
        &self,
        token: &str,
        since: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<Vec<DiscoveryRow>, ApiError> {
        let filter = match since {
            Some(since) => format!("updated_at=gte.{since}"),
            None => "deleted_at=is.null".to_owned(),
        };
        let path = format!(
            "/rest/v1/discoveries?select=id,title,artist,album,genre,reference_url,note,video_id,\
             status,favorite,added_via,track_key,created_at,updated_at,deleted_at\
             &{filter}&order=updated_at,id&offset={offset}&limit={limit}"
        );
        decode(send(self.request(Method::GET, &path, Some(token))).await?).await
    }

    /// Where an object in the avatars bucket is read from.
    pub fn avatar_url(&self, path: &str) -> String {
        self.url(&format!("/storage/v1/object/public/avatars/{path}"))
    }

    /// The path in the avatars bucket of a URL that points into it.
    pub fn avatar_path<'a>(&self, url: &'a str) -> Option<&'a str> {
        let path = url.strip_prefix(&self.avatar_url(""))?;
        let plain = !path.contains(['?', '#', '%', '\\'])
            && path.split('/').all(|part| !matches!(part, "" | "." | ".."));
        plain.then_some(path)
    }

    pub async fn upload_avatar(
        &self,
        token: &str,
        path: &str,
        jpeg: Vec<u8>,
    ) -> Result<(), ApiError> {
        let request = self
            .request(
                Method::POST,
                &format!("/storage/v1/object/avatars/{path}"),
                Some(token),
            )
            .header("content-type", "image/jpeg")
            .body(jpeg);
        send(request).await.map(drop)
    }

    pub async fn remove_avatar(&self, token: &str, path: &str) -> Result<(), ApiError> {
        let request = self
            .request(Method::DELETE, "/storage/v1/object/avatars", Some(token))
            .json(&json!({ "prefixes": [path] }));
        send(request).await.map(drop)
    }

    /// Fetches a public avatar, refusing anything above `limit` bytes.
    pub async fn avatar(&self, path: &str, limit: usize) -> Result<Vec<u8>, ApiError> {
        let mut response = send(self.client.get(self.avatar_url(path))).await?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| ApiError::Unreachable)? {
            if bytes.len() + chunk.len() > limit {
                return Err(ApiError::Unreachable);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    pub async fn delete_account(&self, token: &str) -> Result<(), ApiError> {
        send(self.request(Method::DELETE, "/functions/v1/account", Some(token)))
            .await
            .map(drop)
    }
}

async fn send(request: RequestBuilder) -> Result<Response, ApiError> {
    let response = request.send().await.map_err(|error| {
        tracing::warn!(error = %error.without_url(), "request to the backend failed");
        ApiError::Unreachable
    })?;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    tracing::warn!(status = status.as_u16(), "the backend refused a request");
    if status == StatusCode::TOO_MANY_REQUESTS {
        return Err(ApiError::RateLimited);
    }
    if status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT {
        return Err(ApiError::Unreachable);
    }
    let body: Value = response.json().await.unwrap_or_default();
    Err(ApiError::Rejected {
        status: status.as_u16(),
        message: message_of(&body),
    })
}

/// The reason the server gave, which the user is shown (SRS Requirement 18).
fn message_of(body: &Value) -> String {
    ["msg", "error_description", "message"]
        .iter()
        .find_map(|key| body.get(key)?.as_str())
        .filter(|message| !message.is_empty())
        .map_or_else(
            || "The request was refused.".to_owned(),
            |message| message.chars().take(MAX_MESSAGE).collect(),
        )
}

async fn decode<T: DeserializeOwned>(response: Response) -> Result<T, ApiError> {
    response.json().await.map_err(|error| {
        tracing::warn!(error = %error.without_url(), "unexpected answer from the backend");
        ApiError::Unreachable
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_https_or_the_local_stack_only() {
        let ok = |url| Config::new(Some(url), Some("key")).is_some();
        assert!(ok("https://abc.supabase.co"));
        assert!(ok("http://127.0.0.1:54321"));
        assert!(!ok("http://abc.supabase.co"));
        assert!(!ok("ftp://localhost"));
        assert!(!ok("nonsense"));
        assert!(Config::new(Some("https://a.example"), Some(" ")).is_none());
        assert!(Config::new(None, Some("key")).is_none());
    }

    #[test]
    fn recognises_only_its_own_avatar_addresses() {
        let api = Api::new(Config::new(Some("https://a.example/"), Some("k")).unwrap()).unwrap();
        let own = "https://a.example/storage/v1/object/public/avatars/u/1.jpg";
        assert_eq!(api.avatar_path(own), Some("u/1.jpg"));
        for other in [
            "https://evil.example/storage/v1/object/public/avatars/u/1.jpg",
            "https://a.example.evil/storage/v1/object/public/avatars/u/1.jpg",
            "https://a.example/storage/v1/object/public/avatars/../secret",
            "https://a.example/storage/v1/object/public/avatars/u/%2e%2e",
            "https://a.example/storage/v1/object/public/avatars/u/1.jpg?x=1",
        ] {
            assert_eq!(api.avatar_path(other), None, "{other}");
        }
    }
}
