//! Local SQLite database (SDS §8.1) and its embedded migrations.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::Connection;

use crate::error::{AppError, Result};

/// Applied in order; `PRAGMA user_version` records how many have run.
const MIGRATIONS: &[&str] = &[include_str!("../migrations/0001_init.sql")];

#[derive(Clone)]
pub struct Database {
    connection: Arc<Mutex<Connection>>,
}

impl Database {
    /// Opens (creating if needed) the database and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let connection = Connection::open(path)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Self::init(connection)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut connection: Connection) -> Result<Self> {
        connection.pragma_update(None, "foreign_keys", true)?;
        connection.busy_timeout(Duration::from_secs(5))?;
        migrate(&mut connection, MIGRATIONS)?;
        Ok(Self {
            connection: Arc::new(Mutex::new(connection)),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock rolls its transaction back, so the
        // connection is still usable.
        self.connection
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn migrate(connection: &mut Connection, migrations: &[&str]) -> Result<()> {
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let applied = version as usize;
    if applied > migrations.len() {
        return Err(AppError::new(
            "DB_TOO_NEW",
            "This library was created by a newer version of Melody.",
        ));
    }
    for (index, sql) in migrations.iter().enumerate().skip(applied) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
        tracing::info!(version = index + 1, "applied database migration");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(db: &Database, kind: &str) -> Vec<String> {
        let connection = db.lock();
        let mut statement = connection
            .prepare("SELECT name FROM sqlite_master WHERE type = ?1")
            .unwrap();
        statement
            .query_map([kind], |row| row.get(0))
            .unwrap()
            .map(|name| name.unwrap())
            .collect()
    }

    #[test]
    fn first_migration_creates_every_table_and_index() {
        let db = Database::open_in_memory().unwrap();
        let tables = names(&db, "table");
        for table in [
            "scan_folders",
            "files",
            "tracks",
            "tracks_fts",
            "artwork",
            "sources",
            "source_tracks",
            "playlists",
            "playlist_entries",
            "queue_entries",
            "player_state",
            "play_history",
            "offline_cache",
            "lyrics_cache",
            "similarity_cache",
            "radio_favorites",
            "scan_report",
            "settings",
            "gates_cache",
        ] {
            assert!(tables.iter().any(|name| name == table), "missing {table}");
        }
        let indexes = names(&db, "index");
        for index in [
            "idx_tracks_track_key",
            "idx_tracks_mbid",
            "idx_tracks_artist_album",
            "idx_files_folder_path",
            "idx_playlist_entries_position",
            "idx_play_history_track_key",
            "idx_play_history_played_at",
        ] {
            assert!(indexes.iter().any(|name| name == index), "missing {index}");
        }
    }

    #[test]
    fn fts_index_follows_the_tracks_table() {
        let db = Database::open_in_memory().unwrap();
        let connection = db.lock();
        let matches = |query: &str| -> i64 {
            connection
                .query_row(
                    "SELECT count(*) FROM tracks_fts WHERE tracks_fts MATCH ?1",
                    [query],
                    |row| row.get(0),
                )
                .unwrap()
        };
        connection
            .execute(
                "INSERT INTO tracks (id, origin, title, artist, track_key)
                 VALUES ('1', 'library', 'Héroes', 'Bowie', 'k')",
                [],
            )
            .unwrap();
        assert_eq!(matches("heroes"), 1);
        connection
            .execute("UPDATE tracks SET title = 'Low' WHERE id = '1'", [])
            .unwrap();
        assert_eq!((matches("heroes"), matches("low")), (0, 1));
        connection.execute("DELETE FROM tracks", []).unwrap();
        assert_eq!(matches("low"), 0);
    }

    #[test]
    fn reopening_keeps_data_and_uses_wal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("melody.db");
        Database::open(&path)
            .unwrap()
            .lock()
            .execute("INSERT INTO settings VALUES ('k', '1', 0)", [])
            .unwrap();

        let db = Database::open(&path).unwrap();
        let connection = db.lock();
        let rows: i64 = connection
            .query_row("SELECT count(*) FROM settings", [], |row| row.get(0))
            .unwrap();
        let mode: String = connection
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!((rows, mode.as_str()), (1, "wal"));
    }

    #[test]
    fn failed_migration_is_rolled_back() {
        let mut connection = Connection::open_in_memory().unwrap();
        let result = migrate(
            &mut connection,
            &["CREATE TABLE a (x);", "CREATE TABLE b (x); NOT SQL;"],
        );
        assert!(result.is_err());
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        let tables: i64 = connection
            .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))
            .unwrap();
        assert_eq!((version, tables), (1, 1));
    }

    #[test]
    fn refuses_a_newer_schema() {
        let mut connection = Connection::open_in_memory().unwrap();
        connection.pragma_update(None, "user_version", 99).unwrap();
        let error = migrate(&mut connection, MIGRATIONS).unwrap_err();
        assert_eq!(error.code, "DB_TOO_NEW");
    }
}
