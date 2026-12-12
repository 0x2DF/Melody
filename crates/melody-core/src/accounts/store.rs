//! The `account_cache` and `gates_cache` tables.

use rusqlite::{OptionalExtension, params};
use serde_json::Value;

use super::api::GateRow;
use crate::db::Database;
use crate::error::Result;
use crate::model::{Feature, FeatureGate, Tier};

/// The last thing known about the signed-in account.
#[derive(Debug, Clone, PartialEq)]
pub struct CachedAccount {
    pub user_id: String,
    pub email: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub tier: Tier,
    /// When the backend last confirmed the session.
    pub refreshed_at: i64,
}

/// Tiers and features are stored by their IPC names.
fn name<T: serde::Serialize>(value: T) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(name)) => name,
        _ => String::new(),
    }
}

fn parse<T: serde::de::DeserializeOwned>(text: String) -> Option<T> {
    serde_json::from_value(Value::String(text)).ok()
}

pub fn account(db: &Database) -> Result<Option<CachedAccount>> {
    db.read(|connection| {
        Ok(connection
            .query_row(
                "SELECT user_id, email, display_name, avatar_url, tier, refreshed_at
                 FROM account_cache",
                [],
                |row| {
                    Ok(CachedAccount {
                        user_id: row.get(0)?,
                        email: row.get(1)?,
                        display_name: row.get(2)?,
                        avatar_url: row.get(3)?,
                        tier: parse(row.get(4)?).unwrap_or(Tier::Registered),
                        refreshed_at: row.get(5)?,
                    })
                },
            )
            .optional()?)
    })
}

pub fn save_account(db: &Database, account: CachedAccount) -> Result<()> {
    db.write(move |connection| {
        connection.execute(
            "INSERT OR REPLACE INTO account_cache VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                account.user_id,
                account.email,
                account.display_name,
                account.avatar_url,
                name(account.tier),
                account.refreshed_at,
            ],
        )?;
        Ok(())
    })
}

pub fn clear_account(db: &Database) -> Result<()> {
    db.write(|connection| {
        connection.execute("DELETE FROM account_cache", [])?;
        Ok(())
    })
}

/// Every feature's minimum tier. One never fetched needs a registered user.
pub fn gates(db: &Database) -> Result<Vec<FeatureGate>> {
    let rows: Vec<(String, String)> = db.read(|connection| {
        let mut statement = connection.prepare("SELECT feature, min_tier FROM gates_cache")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    })?;
    let cached: Vec<(Feature, Tier)> = rows
        .into_iter()
        .filter_map(|(feature, tier)| Some((parse(feature)?, parse(tier)?)))
        .collect();
    Ok(Feature::ALL
        .into_iter()
        .map(|feature| FeatureGate {
            feature,
            min_tier: cached
                .iter()
                .find(|(known, _)| *known == feature)
                .map_or(Tier::Registered, |(_, tier)| *tier),
        })
        .collect())
}

pub fn save_gates(db: &Database, rows: Vec<GateRow>, now: i64) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        transaction.execute("DELETE FROM gates_cache", [])?;
        for row in rows {
            transaction.execute(
                "INSERT OR REPLACE INTO gates_cache VALUES (?1, ?2, ?3)",
                params![row.feature, row.min_tier, now],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })
}
