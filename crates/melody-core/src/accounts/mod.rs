//! Accounts, tiers and feature gates (SDS §6.14). The core is the only Supabase
//! client: the refresh token lives in the credential store, the access token in
//! memory, and the UI sees neither.

mod api;
mod avatar;
#[cfg(test)]
mod local_stack;
mod store;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;
use sha2::{Digest, Sha256};
use url::Url;

pub use api::Config;
pub(crate) use api::{Api, ApiError, DiscoveryRow};
pub use avatar::MAX_INPUT as MAX_AVATAR_FILE;

use crate::db::Database;
use crate::error::{AppError, Result};
use crate::events::{CoreEvent, EventBus};
use crate::identity::sha1_hex;
use crate::model::{AuthState, Feature, SignUpOutcome, Tier, UserSession};
use crate::platform::SecretStore;
use crate::time::now_ms;
use api::Tokens;
use store::CachedAccount;

const REFRESH_TOKEN: &str = "melody/session";
const VERIFIER: &str = "melody/pkce";

/// How long the cached tier applies while the backend cannot be reached.
const GRACE_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// A change made by an administrator arrives within this, well inside the hour.
const SYNC_EVERY_MS: i64 = 45 * 60 * 1000;
const RETRY_EVERY_MS: i64 = 5 * 60 * 1000;
/// An access token this close to expiring is replaced first.
const EXPIRY_MARGIN_MS: i64 = 60 * 1000;
const TICK: Duration = Duration::from_secs(60);
const MAX_NAME: usize = 80;

struct Access {
    token: String,
    expires_at: i64,
}

#[derive(Default)]
struct Memory {
    access: Option<Access>,
    unreachable: bool,
    session_ended: bool,
    synced_at: i64,
    published: Option<AuthState>,
}

struct Inner {
    /// `None` in a build with no backend.
    api: Option<Api>,
    db: Database,
    events: EventBus,
    secrets: Arc<dyn SecretStore>,
    avatars: PathBuf,
    /// Held for the length of anything that talks to the backend about the
    /// session, so a refresh token is never used twice.
    operation: tokio::sync::Mutex<()>,
    memory: Mutex<Memory>,
}

#[derive(Clone)]
pub struct Accounts {
    inner: Arc<Inner>,
}

fn not_configured() -> AppError {
    AppError::new(
        "AUTH_NOT_CONFIGURED",
        "Accounts are not set up in this build of Melody.",
    )
}

fn signed_out() -> AppError {
    AppError::new("AUTH_REQUIRED", "Sign in to do that.")
}

fn link_expired() -> AppError {
    AppError::new(
        "AUTH_LINK_EXPIRED",
        "That sign-in link has expired. Ask for a new one.",
    )
}

impl Accounts {
    pub fn new(
        config: Option<Config>,
        db: Database,
        events: EventBus,
        secrets: Arc<dyn SecretStore>,
        avatars: PathBuf,
    ) -> Result<Self> {
        let accounts = Self {
            inner: Arc::new(Inner {
                api: config.map(Api::new).transpose()?,
                db,
                events,
                secrets,
                avatars,
                operation: tokio::sync::Mutex::new(()),
                memory: Mutex::default(),
            }),
        };
        // A cached account is worth nothing without the token that renews it.
        if matches!(accounts.inner.secrets.get(REFRESH_TOKEN), Ok(None)) {
            store::clear_account(&accounts.inner.db)?;
        }
        // The last run's answer may be out of date.
        accounts.apply_access()?;
        Ok(accounts)
    }

    fn api(&self) -> Result<&Api> {
        self.inner.api.as_ref().ok_or_else(not_configured)
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.inner
            .memory
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn state(&self) -> Result<AuthState> {
        let account = match self.inner.api {
            Some(_) => store::account(&self.inner.db)?,
            None => None,
        };
        let tier = account.as_ref().map_or(Tier::Unregistered, |account| {
            if now_ms().saturating_sub(account.refreshed_at) <= GRACE_MS {
                account.tier
            } else {
                Tier::Unregistered
            }
        });
        let user = account.map(|account| {
            let avatar_id = account
                .avatar_url
                .map(|url| sha1_hex(url.as_bytes()))
                .filter(|id| self.avatar_path(id).is_file());
            UserSession {
                display_name: account
                    .display_name
                    .unwrap_or_else(|| account.email.clone()),
                user_id: account.user_id,
                email: account.email,
                avatar_id,
                tier: account.tier,
            }
        });
        let gates = store::gates(&self.inner.db)?;
        let memory = self.memory();
        Ok(AuthState {
            configured: self.inner.api.is_some(),
            user,
            tier,
            gates,
            reachable: !memory.unreachable,
            session_ended: memory.session_ended,
        })
    }

    /// Whether the tier that applies now is enough for `feature`.
    pub fn can_use(&self, feature: Feature) -> Result<bool> {
        let state = self.state()?;
        Ok(state
            .gates
            .iter()
            .any(|gate| gate.feature == feature && state.tier >= gate.min_tier))
    }

    /// Writes down whether catalog and preset sources may be used, which every
    /// query follows, and tells the views when that changes.
    fn apply_access(&self) -> Result<()> {
        let unlocked = self.can_use(Feature::CatalogSources)?;
        let presets = self.can_use(Feature::Explore)?;
        let changed = self.inner.db.write(move |connection| {
            Ok(connection.execute(
                "UPDATE source_access SET unlocked = ?1, presets_unlocked = ?2
                 WHERE unlocked <> ?1 OR presets_unlocked <> ?2",
                [unlocked, presets],
            )? > 0)
        })?;
        if changed {
            for event in [
                CoreEvent::LibraryChanged,
                CoreEvent::PlaylistsChanged,
                CoreEvent::QueueChanged,
                CoreEvent::SourcesChanged,
            ] {
                self.inner.events.emit(event);
            }
        }
        Ok(())
    }

    /// Announces the state if it differs from what was last announced.
    fn publish(&self) -> Result<()> {
        let state = self.state()?;
        let changed = {
            let mut memory = self.memory();
            let changed = memory.published.as_ref() != Some(&state);
            memory.published = Some(state.clone());
            changed
        };
        if changed {
            self.inner
                .events
                .emit(CoreEvent::AuthChanged(Box::new(state)));
        }
        // After the account, so the lists reload knowing who is signed in.
        self.apply_access()
    }

    /// The file behind the `melodyimg` name `avatar_<id>`.
    pub fn avatar_file(&self, id: &str) -> Option<PathBuf> {
        let valid = id.len() == 40 && id.bytes().all(|byte| byte.is_ascii_hexdigit());
        valid
            .then(|| self.avatar_path(id))
            .filter(|path| path.is_file())
    }

    fn avatar_path(&self, id: &str) -> PathBuf {
        self.inner.avatars.join(format!("{id}.jpg"))
    }

    /// Keeps the session and the gates current until the app closes.
    pub async fn run(self) {
        if self.inner.api.is_none() {
            return;
        }
        loop {
            if let Err(error) = self.sync_if_due().await {
                tracing::warn!(%error, "could not sync the account");
            }
            tokio::time::sleep(TICK).await;
        }
    }

    async fn sync_if_due(&self) -> Result<()> {
        let due = {
            let memory = self.memory();
            let every = if memory.unreachable {
                RETRY_EVERY_MS
            } else {
                SYNC_EVERY_MS
            };
            // Wall-clock time, so a machine that slept syncs on waking.
            now_ms().abs_diff(memory.synced_at) >= every as u64
        };
        if due {
            self.sync().await
        } else {
            // The offline grace period can run out between syncs.
            self.publish()
        }
    }

    /// Renews the session and fetches the gates.
    pub async fn sync(&self) -> Result<()> {
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        self.memory().synced_at = now_ms();
        if self.inner.secrets.get(REFRESH_TOKEN)?.is_some() {
            self.refresh().await?;
        }
        self.fetch_gates(api).await?;
        self.publish()
    }

    /// Fetches the gates and, when signed in, the preset sources.
    async fn fetch_gates(&self, api: &Api) -> Result<()> {
        let token = self.memory().access.as_ref().map(|a| a.token.clone());
        if let Some(token) = &token {
            // What was fetched before stands while this fails.
            match api.presets(token).await {
                Ok(rows) => {
                    crate::sources::save_presets(&self.inner.db, rows)?;
                    self.inner.events.emit(CoreEvent::SourcesChanged);
                }
                Err(error) => tracing::warn!(?error, "could not fetch the preset sources"),
            }
        }
        match api.gates(token.as_deref()).await {
            Ok(rows) => {
                store::save_gates(&self.inner.db, rows, now_ms())?;
                self.memory().unreachable = false;
            }
            Err(ApiError::Unreachable) => self.memory().unreachable = true,
            Err(error) => tracing::warn!(?error, "could not fetch the gates"),
        }
        Ok(())
    }

    /// Exchanges the refresh token. The caller holds `operation`.
    async fn refresh(&self) -> Result<()> {
        let api = self.api()?;
        let Some(token) = self.inner.secrets.get(REFRESH_TOKEN)? else {
            return Err(signed_out());
        };
        match api.refresh(&token).await {
            Ok(tokens) => self.adopt(tokens).await,
            Err(error) if error.ends_the_session() => {
                self.forget()?;
                self.memory().session_ended = true;
                Ok(())
            }
            Err(error) => {
                self.memory().unreachable = matches!(error, ApiError::Unreachable);
                Ok(())
            }
        }
    }

    /// Takes on a session the backend has just issued.
    async fn adopt(&self, tokens: Tokens) -> Result<()> {
        let api = self.api()?;
        // First, because the old token no longer works.
        self.inner
            .secrets
            .set(REFRESH_TOKEN, &tokens.refresh_token)?;
        let now = now_ms();
        {
            let mut memory = self.memory();
            memory.access = Some(Access {
                token: tokens.access_token.clone(),
                expires_at: now.saturating_add((tokens.expires_in as i64).saturating_mul(1000)),
            });
            memory.unreachable = false;
            memory.session_ended = false;
        }
        let previous = store::account(&self.inner.db)?.filter(|a| a.user_id == tokens.user.id);
        let profile = match api.profile(&tokens.access_token, &tokens.user.id).await {
            Ok(profile) => profile,
            Err(error) => {
                tracing::warn!(?error, "could not fetch the profile");
                None
            }
        };
        let claim = tokens.tier_claim();
        let mut account = previous.unwrap_or(CachedAccount {
            user_id: tokens.user.id.clone(),
            email: String::new(),
            display_name: None,
            avatar_url: None,
            tier: Tier::Registered,
            refreshed_at: now,
        });
        account.email = tokens.user.email.clone();
        account.refreshed_at = now;
        if let Some(tier) = claim {
            account.tier = tier;
        }
        if let Some(profile) = profile {
            account.display_name = profile.display_name;
            account.avatar_url = profile.avatar_url;
            account.tier = profile.tier;
        }
        let avatar = account.avatar_url.clone();
        // What another user left on this device is not for this one.
        crate::discoveries::clear_others(&self.inner.db, &account.user_id)?;
        store::save_account(&self.inner.db, account)?;
        if let Some(url) = avatar {
            self.fetch_avatar(api, &url).await;
        }
        Ok(())
    }

    /// Caches the avatar for showing offline. Only the backend's own storage is
    /// asked, whatever the profile says.
    async fn fetch_avatar(&self, api: &Api, url: &str) {
        let file = self.avatar_path(&sha1_hex(url.as_bytes()));
        let Some(path) = api.avatar_path(url) else {
            return;
        };
        if file.is_file() {
            return;
        }
        match api.avatar(path, avatar::MAX_STORED).await {
            Ok(bytes) => {
                let kept = avatar::prepare(&bytes).and_then(|jpeg| self.keep(&file, &jpeg));
                if let Err(error) = kept {
                    tracing::warn!(%error, "could not cache the avatar");
                }
            }
            Err(error) => tracing::warn!(?error, "could not fetch the avatar"),
        }
    }

    fn keep(&self, file: &Path, jpeg: &[u8]) -> Result<()> {
        std::fs::create_dir_all(&self.inner.avatars)?;
        std::fs::write(file, jpeg)?;
        Ok(())
    }

    /// Drops the session from this device. Local data is kept.
    fn forget(&self) -> Result<()> {
        self.inner.secrets.delete(REFRESH_TOKEN)?;
        self.inner.secrets.delete(VERIFIER)?;
        store::clear_account(&self.inner.db)?;
        self.memory().access = None;
        // Missing when no avatar was ever cached.
        let _ = std::fs::remove_dir_all(&self.inner.avatars);
        Ok(())
    }

    /// Completes a sign-in that came with tokens.
    async fn signed_in(&self, tokens: Tokens) -> Result<()> {
        self.adopt(tokens).await?;
        self.inner.secrets.delete(VERIFIER)?;
        self.fetch_gates(self.api()?).await?;
        self.publish()
    }

    /// The challenge for a sign-in that finishes through a link. One verifier
    /// serves every outstanding link until a sign-in succeeds.
    fn challenge(&self) -> Result<String> {
        let verifier = match self.inner.secrets.get(VERIFIER)? {
            Some(verifier) => verifier,
            None => {
                let mut bytes = [0; 32];
                getrandom::fill(&mut bytes).map_err(|error| {
                    tracing::error!(%error, "no random numbers");
                    AppError::new("INTERNAL", "Something went wrong.")
                })?;
                let verifier = URL_SAFE_NO_PAD.encode(bytes);
                self.inner.secrets.set(VERIFIER, &verifier)?;
                verifier
            }
        };
        Ok(URL_SAFE_NO_PAD.encode(Sha256::digest(verifier)))
    }

    pub async fn sign_up(&self, email: &str, password: &str) -> Result<SignUpOutcome> {
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let challenge = self.challenge()?;
        match api.sign_up(email.trim(), password, &challenge).await? {
            Some(tokens) => {
                self.signed_in(tokens).await?;
                Ok(SignUpOutcome::SignedIn)
            }
            None => Ok(SignUpOutcome::ConfirmEmail),
        }
    }

    pub async fn sign_in_password(&self, email: &str, password: &str) -> Result<()> {
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let tokens = api.password(email.trim(), password).await?;
        self.signed_in(tokens).await
    }

    pub async fn send_magic_link(&self, email: &str) -> Result<()> {
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let challenge = self.challenge()?;
        Ok(api.magic_link(email.trim(), &challenge).await?)
    }

    /// The address to open in the browser to sign in with Google.
    pub async fn google_url(&self) -> Result<String> {
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        Ok(api.google_url(&self.challenge()?))
    }

    /// Handles a `melody://` link. Anything but the sign-in callback is ignored.
    /// A link is untrusted: it can only finish a sign-in this app started,
    /// because the exchange needs the stored verifier.
    pub async fn open_link(&self, link: &str) -> Result<()> {
        let Ok(url) = Url::parse(link) else {
            return Ok(());
        };
        if url.scheme() != "melody" || url.host_str() != Some("auth") || url.path() != "/callback" {
            return Ok(());
        }
        let code = url
            .query_pairs()
            .find(|(key, _)| key == "code")
            .map(|(_, value)| value.into_owned());
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let verifier = self.inner.secrets.get(VERIFIER)?.ok_or_else(link_expired)?;
        // A link without a code reports a failure. Its text is not repeated,
        // because anything can put a link together.
        let code = code.ok_or_else(link_expired)?;
        match api.exchange(&code, &verifier).await {
            Ok(tokens) => self.signed_in(tokens).await,
            Err(ApiError::Rejected { .. }) => Err(link_expired()),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn sign_out(&self) -> Result<()> {
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let token = self.memory().access.as_ref().map(|a| a.token.clone());
        if let Some(token) = token
            && let Err(error) = api.sign_out(&token).await
        {
            // Signing out works offline; the token is dropped either way.
            tracing::warn!(?error, "could not end the session on the server");
        }
        self.forget()?;
        crate::discoveries::clear(&self.inner.db)?;
        self.memory().session_ended = false;
        self.publish()
    }

    /// A usable access token and the account it belongs to. The caller holds
    /// `operation`.
    async fn session(&self) -> Result<(String, CachedAccount)> {
        let current = || {
            self.memory()
                .access
                .as_ref()
                .filter(|access| access.expires_at - now_ms() > EXPIRY_MARGIN_MS)
                .map(|access| access.token.clone())
        };
        let mut token = current();
        if token.is_none() {
            self.refresh().await?;
            self.publish()?;
            token = current();
        }
        let account = store::account(&self.inner.db)?.ok_or_else(signed_out)?;
        let token = token.ok_or(ApiError::Unreachable)?;
        Ok((token, account))
    }

    /// What a request on behalf of the signed-in user needs: the backend, an
    /// access token and the user's id.
    pub(crate) async fn authorized(&self) -> Result<(Api, String, String)> {
        let api = self.api()?.clone();
        let _operation = self.inner.operation.lock().await;
        let (token, account) = self.session().await?;
        Ok((api, token, account.user_id))
    }

    pub async fn set_display_name(&self, name: &str) -> Result<()> {
        let name = name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_NAME {
            return Err(AppError::new(
                "ACCOUNT_BAD_NAME",
                format!("A display name has 1 to {MAX_NAME} characters."),
            ));
        }
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let (token, mut account) = self.session().await?;
        api.update_profile(&token, &account.user_id, json!({ "display_name": name }))
            .await?;
        account.display_name = Some(name);
        store::save_account(&self.inner.db, account)?;
        self.publish()
    }

    pub async fn set_avatar(&self, picture: &[u8]) -> Result<()> {
        let jpeg = avatar::prepare(picture)?;
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let (token, mut account) = self.session().await?;
        // A new name each time, so no cache can show the old picture.
        let path = format!("{}/{}.jpg", account.user_id, uuid::Uuid::new_v4());
        api.upload_avatar(&token, &path, jpeg.clone()).await?;
        let url = api.avatar_url(&path);
        api.update_profile(&token, &account.user_id, json!({ "avatar_url": url }))
            .await?;
        let old = account
            .avatar_url
            .as_deref()
            .and_then(|old| api.avatar_path(old));
        if let Some(old) = old
            && let Err(error) = api.remove_avatar(&token, old).await
        {
            tracing::warn!(?error, "could not remove the old avatar");
        }
        self.keep(&self.avatar_path(&sha1_hex(url.as_bytes())), &jpeg)?;
        account.avatar_url = Some(url);
        store::save_account(&self.inner.db, account)?;
        self.publish()
    }

    /// Deletes the account on the backend, then signs out here.
    pub async fn delete_account(&self) -> Result<()> {
        let api = self.api()?;
        let _operation = self.inner.operation.lock().await;
        let (token, _) = self.session().await?;
        api.delete_account(&token).await?;
        self.forget()?;
        crate::discoveries::clear(&self.inner.db)?;
        self.publish()
    }
}
