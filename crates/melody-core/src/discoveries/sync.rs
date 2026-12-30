//! Keeping the copy and the backend in step: what changed here is sent, then
//! what changed there is fetched.

use serde_json::Value;

use super::{Discoveries, store};
use crate::accounts::{Api, ApiError};
use crate::error::{AppError, Result};
use crate::events::CoreEvent;
use crate::time::now_ms;

const PUSH_BATCH: usize = 200;
/// The backend answers with 1,000 rows at most.
const PULL_PAGE: usize = 1_000;
/// A row can become visible after one with a later `updated_at`, so a pull
/// reaches back over this many minutes.
const OVERLAP_MINUTES: u32 = 5;
/// The backend forgets deletions after 90 days. A copy near that old is
/// replaced.
const FULL_PULL_AFTER_MS: i64 = 85 * 24 * 60 * 60 * 1000;

/// Whether the backend will never accept this, whatever the time.
fn is_final(error: &ApiError) -> bool {
    matches!(error, ApiError::Rejected { status, .. } if matches!(status, 400 | 409 | 422))
}

fn failed(error: ApiError) -> AppError {
    match error {
        ApiError::Rejected { .. } => AppError::new(
            "DISCOVERIES_SYNC",
            "Your discoveries could not be synced. Try again later.",
        )
        .retryable(),
        error => error.into(),
    }
}

impl Discoveries {
    /// Sends and fetches what changed since the last time.
    pub async fn sync(&self) -> Result<()> {
        let _syncing = self.inner.syncing.lock().await;
        self.user()?;
        let (api, token, user) = self.inner.accounts.authorized().await?;
        self.push(&api, &token, &user).await?;
        self.pull(&api, &token, &user).await
    }

    async fn push(&self, api: &Api, token: &str, user: &str) -> Result<()> {
        let db = &self.inner.db;
        let (new, changed): (Vec<_>, Vec<_>) = store::pending(db, user)?
            .into_iter()
            .partition(|pending| pending.is_new);
        for batch in new.chunks(PUSH_BATCH) {
            let rows: Vec<Value> = batch
                .iter()
                .map(|pending| Value::Object(pending.fields.clone()))
                .collect();
            match api.add_discoveries(token, &rows).await {
                Ok(()) => {
                    let sent = batch.iter().map(|p| (p.id.clone(), p.version)).collect();
                    store::sent(db, sent)?;
                }
                // One of them is refused, such as a song another device added
                // first. Which one shows when they are sent one by one.
                Err(error) if is_final(&error) => {
                    for (pending, row) in batch.iter().zip(&rows) {
                        let one = api.add_discoveries(token, std::slice::from_ref(row)).await;
                        self.settle(user, pending, one)?;
                    }
                }
                Err(error) => return Err(failed(error)),
            }
        }
        for pending in &changed {
            let fields = Value::Object(pending.fields.clone());
            let answer = api.change_discovery(token, &pending.id, &fields).await;
            self.settle(user, pending, answer)?;
        }
        Ok(())
    }

    fn settle(
        &self,
        user: &str,
        pending: &store::Pending,
        answer: Result<(), ApiError>,
    ) -> Result<()> {
        match answer {
            Ok(()) => store::sent(&self.inner.db, vec![(pending.id.clone(), pending.version)]),
            Err(error) if is_final(&error) => {
                tracing::warn!(?error, "the backend refused a discovery");
                store::refused(&self.inner.db, user, pending.id.clone())?;
                self.inner.events.emit(CoreEvent::DiscoveriesChanged);
                Ok(())
            }
            Err(error) => Err(failed(error)),
        }
    }

    async fn pull(&self, api: &Api, token: &str, user: &str) -> Result<()> {
        let db = &self.inner.db;
        let now = now_ms();
        let since = store::since(db, user, OVERLAP_MINUTES, now - FULL_PULL_AFTER_MS)?;
        let mut rows = Vec::new();
        loop {
            let page = api
                .discoveries(token, since.as_deref(), rows.len(), PULL_PAGE)
                .await
                .map_err(failed)?;
            let last = page.len() < PULL_PAGE;
            rows.extend(page);
            if last {
                break;
            }
        }
        if store::take(db, user, rows, since.is_none(), now)? {
            self.inner.events.emit(CoreEvent::DiscoveriesChanged);
        }
        Ok(())
    }
}
