//! Local SQLite database (SDS §8.1) and its embedded migrations.
//!
//! One writer thread owns the only writing connection; reads use a pool of
//! read-only connections.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::mpsc::{Sender, channel, sync_channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use crate::error::{AppError, Result};

/// Applied in order; `PRAGMA user_version` records how many have run.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_init.sql"),
    include_str!("../migrations/0002_library.sql"),
    include_str!("../migrations/0003_playback.sql"),
    include_str!("../migrations/0004_playlists.sql"),
    include_str!("../migrations/0005_added_at.sql"),
    include_str!("../migrations/0006_accounts.sql"),
    include_str!("../migrations/0007_sources.sql"),
    include_str!("../migrations/0008_presets.sql"),
    include_str!("../migrations/0009_quality.sql"),
    include_str!("../migrations/0010_playlist_matching.sql"),
    include_str!("../migrations/0011_discoveries.sql"),
];

const READERS: usize = 4;
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

#[derive(Clone)]
pub struct Database {
    inner: Arc<Inner>,
}

struct Inner {
    jobs: Option<Sender<Job>>,
    writer: Option<JoinHandle<()>>,
    readers: Mutex<Vec<Connection>>,
    reader_returned: Condvar,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Closing the channel ends the writer, which then closes its connection.
        self.jobs.take();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

fn stopped() -> AppError {
    AppError::new("DB_ERROR", "The local database could not be accessed.")
}

impl Database {
    /// Opens (creating if needed) the database and brings its schema up to date.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut writer = Connection::open(path)?;
        writer.pragma_update(None, "journal_mode", "WAL")?;
        // Safe with WAL: a crash can lose the last commits but never corrupt.
        writer.pragma_update(None, "synchronous", "NORMAL")?;
        writer.pragma_update(None, "foreign_keys", true)?;
        writer.busy_timeout(BUSY_TIMEOUT)?;
        migrate(&mut writer, MIGRATIONS)?;

        let mut readers = Vec::with_capacity(READERS);
        for _ in 0..READERS {
            let reader = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            reader.busy_timeout(BUSY_TIMEOUT)?;
            readers.push(reader);
        }

        let (jobs, queue) = channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("melody-db-writer".into())
            .spawn(move || {
                for job in queue {
                    // A panicking job rolls its transaction back; keep serving.
                    let _ = catch_unwind(AssertUnwindSafe(|| job(&mut writer)));
                }
            })?;
        Ok(Self {
            inner: Arc::new(Inner {
                jobs: Some(jobs),
                writer: Some(thread),
                readers: Mutex::new(readers),
                reader_returned: Condvar::new(),
            }),
        })
    }

    /// Runs `job` on the writer thread and waits for its result. A job must not
    /// call `write` again.
    pub fn write<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (sender, receiver) = sync_channel(1);
        self.inner
            .jobs
            .as_ref()
            .ok_or_else(stopped)?
            .send(Box::new(move |connection| {
                let _ = sender.send(job(connection));
            }))
            .map_err(|_| stopped())?;
        receiver.recv().map_err(|_| stopped())?
    }

    /// Runs `job` on a read-only connection, seeing one consistent snapshot.
    pub fn read<T>(&self, job: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let connection = {
            let mut idle = self.idle_readers();
            loop {
                if let Some(connection) = idle.pop() {
                    break connection;
                }
                idle = self
                    .inner
                    .reader_returned
                    .wait(idle)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            let snapshot = connection.unchecked_transaction()?;
            job(&snapshot)
        }));
        self.idle_readers().push(connection);
        self.inner.reader_returned.notify_one();
        result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    fn idle_readers(&self) -> std::sync::MutexGuard<'_, Vec<Connection>> {
        self.inner
            .readers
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
pub(crate) fn temporary() -> (tempfile::TempDir, Database) {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("melody.db")).unwrap();
    (dir, db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(db: &Database, kind: &'static str) -> Vec<String> {
        db.read(|connection| {
            let mut statement =
                connection.prepare("SELECT name FROM sqlite_master WHERE type = ?1")?;
            let names = statement.query_map([kind], |row| row.get(0))?;
            Ok(names.collect::<rusqlite::Result<_>>()?)
        })
        .unwrap()
    }

    #[test]
    fn migrations_create_the_tables_in_use() {
        let (_dir, db) = temporary();
        let tables = names(&db, "table");
        for table in [
            "settings",
            "scan_folders",
            "files",
            "tracks",
            "tracks_fts",
            "artwork",
            "scan_report",
            "queue_entries",
            "player_state",
            "play_history",
            "playlists",
            "playlist_entries",
            "lyrics_cache",
            "gates_cache",
            "account_cache",
            "sources",
            "source_tracks",
            "offline_cache",
            "offline_pins",
            "source_access",
            "preset_listings",
            "discoveries",
            "discovery_changes",
            "discovery_sync",
        ] {
            assert!(tables.iter().any(|name| name == table), "missing {table}");
        }
    }

    #[test]
    fn fts_index_follows_the_tracks_table() {
        let (_dir, db) = temporary();
        let matches = |query: &'static str| -> i64 {
            db.read(|connection| {
                Ok(connection.query_row(
                    "SELECT count(*) FROM tracks_fts WHERE tracks_fts MATCH ?1",
                    [query],
                    |row| row.get(0),
                )?)
            })
            .unwrap()
        };
        let run = |sql: &'static str| {
            db.write(move |connection| Ok(connection.execute(sql, [])?))
                .unwrap()
        };
        run(
            "INSERT INTO tracks (id, origin, title, artist, listed_artist, album_id,
                                 artist_id, title_fold, artist_fold, album_fold, track_key)
             VALUES ('1', 'library', 'Héroes', 'Bowie', 'Bowie', 'a', 'b', '', '', '', 'k')",
        );
        assert_eq!(matches("heroes"), 1);
        run("UPDATE tracks SET title = 'Low' WHERE id = '1'");
        assert_eq!((matches("heroes"), matches("low")), (0, 1));
        run("DELETE FROM tracks");
        assert_eq!(matches("low"), 0);
    }

    #[test]
    fn reopening_keeps_data_and_uses_wal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("melody.db");
        Database::open(&path)
            .unwrap()
            .write(|connection| {
                Ok(connection.execute("INSERT INTO settings VALUES ('k', '1', 0)", [])?)
            })
            .unwrap();

        let db = Database::open(&path).unwrap();
        let (rows, mode): (i64, String) = db
            .read(|connection| {
                Ok((
                    connection.query_row("SELECT count(*) FROM settings", [], |r| r.get(0))?,
                    connection.query_row("PRAGMA journal_mode", [], |r| r.get(0))?,
                ))
            })
            .unwrap();
        assert_eq!((rows, mode.as_str()), (1, "wal"));
    }

    #[test]
    fn readers_cannot_write_and_the_writer_survives_a_panic() {
        let (_dir, db) = temporary();
        let error = db.read(|connection| Ok(connection.execute("DELETE FROM settings", [])?));
        assert!(error.is_err());
        let panicked: Result<()> = db.write(|_| panic!("boom"));
        assert!(panicked.is_err());
        assert!(db.write(|_| Ok(())).is_ok());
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
