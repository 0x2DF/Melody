//! A core with sources and an offline cache over a temporary database, and
//! fake servers to point them at.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use wiremock::{MockServer, Request, Respond, ResponseTemplate};

use super::Sources;
use crate::cache::Cache;
use crate::db::Database;
use crate::error::Result;
use crate::events::EventBus;
use crate::model::{NewSource, Source, SourceAuth, SourceKind};
use crate::net::runtime;
use crate::platform::SecretStore;
use crate::settings::Settings;

#[derive(Default)]
pub(crate) struct Secrets(pub Mutex<HashMap<String, String>>);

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

pub(crate) struct Rig {
    pub db: Database,
    pub events: EventBus,
    pub secrets: Arc<Secrets>,
    pub sources: Sources,
    pub cache: Cache,
    pub settings: Settings,
    pub dir: tempfile::TempDir,
}

impl Rig {
    /// Signed in, so sources may be used.
    pub fn new() -> Self {
        let (dir, db) = crate::db::temporary();
        let events = EventBus::new();
        let secrets = Arc::new(Secrets::default());
        let settings = Settings::new(db.clone(), events.clone());
        let sources = Sources::new(
            db.clone(),
            events.clone(),
            secrets.clone(),
            dir.path().join("artwork"),
        );
        let cache = Cache::new(
            db.clone(),
            events.clone(),
            sources.clone(),
            settings.clone(),
            dir.path().join("cache"),
        );
        let rig = Self {
            db,
            events,
            secrets,
            sources,
            cache,
            settings,
            dir,
        };
        rig.unlock(true);
        rig
    }

    pub fn unlock(&self, unlocked: bool) {
        self.db
            .write(move |connection| {
                connection.execute("UPDATE source_access SET unlocked = ?1", [unlocked])?;
                Ok(())
            })
            .unwrap();
    }

    pub fn add(&self, kind: SourceKind, url: String, auth: SourceAuth) -> Source {
        runtime()
            .block_on(self.sources.add(NewSource {
                kind,
                name: None,
                url,
                auth,
            }))
            .unwrap()
    }

    pub fn refresh(&self, id: &str) -> Result<()> {
        runtime().block_on(self.sources.refresh(id, false))
    }

    pub fn source(&self, id: &str) -> Source {
        self.sources.get(id).unwrap()
    }

    /// One column of the tracks, in title order.
    pub fn column(&self, column: &str) -> Vec<String> {
        let sql = format!("SELECT coalesce({column}, '') FROM tracks ORDER BY title");
        self.db
            .read(|connection| {
                let mut statement = connection.prepare(&sql)?;
                let rows = statement.query_map([], |row| row.get(0))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            })
            .unwrap()
    }
}

pub(crate) fn server() -> MockServer {
    runtime().block_on(MockServer::start())
}

/// Serves a body with range requests, or without them.
pub(crate) struct File {
    pub bytes: Vec<u8>,
    pub ranges: bool,
}

impl Respond for File {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let start = request
            .headers
            .get("range")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("bytes="))
            .and_then(|value| value.strip_suffix('-'))
            .and_then(|value| value.parse::<usize>().ok());
        match start {
            Some(start) if self.ranges && start < self.bytes.len() => ResponseTemplate::new(206)
                .insert_header(
                    "content-range",
                    format!(
                        "bytes {start}-{}/{}",
                        self.bytes.len() - 1,
                        self.bytes.len()
                    )
                    .as_str(),
                )
                .set_body_bytes(self.bytes[start..].to_vec()),
            _ => ResponseTemplate::new(200).set_body_bytes(self.bytes.clone()),
        }
    }
}
