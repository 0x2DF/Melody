//! Where Melody keeps its data, and moving it there (SDS §8.3).
//!
//! Data lives in the `data` folder beside the installed app. A pointer file in
//! the per-user app data folder records where it was last, so a reinstall
//! elsewhere finds it. A folder whose database is named `melody.db` holds a
//! live library; a move renames the database it leaves behind.

#[cfg(test)]
mod tests;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::backup::Backup;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use crate::cache;
use crate::error::{AppError, Result};
use crate::model::DataNotice;
use crate::time::now_ms;

pub const DATABASE: &str = "melody.db";
/// The database left behind by a move, kept as a backup.
const BACKUP: &str = "melody.db.moved";
const POINTER: &str = "location.json";
const FOLDER: &str = "data";
const STAGING: &str = "data.moving";

pub struct Places<'a> {
    /// The per-user app data folder, where data was kept before and where the
    /// pointer file is.
    pub home: &'a Path,
    /// The folder the app is installed in. `None` keeps the data in `home`.
    pub install: Option<&'a Path>,
    /// Folders that need administrator rights to write to.
    pub protected: &'a [PathBuf],
}

#[derive(Debug)]
pub struct Located {
    pub dir: PathBuf,
    /// Why the data is not beside the app.
    pub notice: Option<DataNotice>,
    /// What went wrong, for the log.
    pub problem: Option<String>,
}

fn at(dir: PathBuf) -> Located {
    Located {
        dir,
        notice: None,
        problem: None,
    }
}

/// Decides which folder holds the data, moving it beside the app when it can.
///
/// Fails rather than let the app start with an empty library when an existing
/// one cannot be found.
pub fn locate(places: &Places) -> Result<Located> {
    let home = places.home;
    let Some(install) = places.install else {
        return Ok(at(home.to_owned()));
    };
    let target = install.join(FOLDER);
    let recorded = read_pointer(home)?;
    let source = match &recorded {
        Some(dir) if holds_library(dir) => Some(dir.clone()),
        // The install folder, data and all, was itself moved or renamed.
        Some(_) if holds_library(&target) => None,
        Some(dir) => return Err(missing(home, dir)),
        None if holds_library(&target) => None,
        None if holds_library(home) => Some(home.to_owned()),
        None if home.join(BACKUP).is_file() => return Err(missing(home, &target)),
        None => None,
    };
    let writable = !places.protected.iter().any(|dir| install.starts_with(dir)) && probe(install);

    let located = match source {
        Some(source) if same(&source, &target) => at(target.clone()),
        Some(source) if !writable => Located {
            notice: Some(DataNotice::NotWritable),
            ..at(source)
        },
        Some(source) => match relocate(&source, &target, home) {
            Ok(()) => return Ok(at(target)),
            Err(error) => Located {
                dir: source,
                notice: Some(DataNotice::MoveFailed),
                problem: Some(error.to_string()),
            },
        },
        None if writable || holds_library(&target) => at(target.clone()),
        None => Located {
            notice: Some(DataNotice::NotWritable),
            ..at(home.to_owned())
        },
    };
    if located.dir == target
        && recorded.as_ref() != Some(&target)
        && let Err(error) = write_pointer(home, &target)
    {
        return Ok(Located {
            problem: Some(error.to_string()),
            ..located
        });
    }
    Ok(located)
}

fn holds_library(dir: &Path) -> bool {
    dir.join(DATABASE).is_file()
}

/// Whether two paths name one folder, however they are spelled.
fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn missing(home: &Path, expected: &Path) -> AppError {
    AppError::new(
        "DATA_MISSING",
        format!(
            "Your library was last in\n{}\nbut it is not there. Reconnect the drive or put the \
             folder back, then start Melody again. Nothing has been changed.\n\n\
             To go back to the copy made before the data was moved, rename {BACKUP} to \
             {DATABASE} and delete {POINTER} in\n{}",
            expected.display(),
            home.display()
        ),
    )
}

/// Whether files can be created in `dir`.
fn probe(dir: &Path) -> bool {
    let file = dir.join(".melody-write-test");
    let written = fs::write(&file, b"").is_ok();
    let _ = fs::remove_file(&file);
    written
}

fn read_pointer(home: &Path) -> Result<Option<PathBuf>> {
    let file = home.join(POINTER);
    let damaged = || {
        AppError::new(
            "DATA_POINTER_DAMAGED",
            format!(
                "Melody could not read where your library is from\n{}",
                file.display()
            ),
        )
    };
    let text = match fs::read_to_string(&file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(damaged()),
    };
    let value: Value = serde_json::from_str(&text).map_err(|_| damaged())?;
    let dir = value["dataDir"].as_str().ok_or_else(damaged)?;
    Ok(Some(PathBuf::from(dir)))
}

fn write_pointer(home: &Path, dir: &Path) -> io::Result<()> {
    fs::create_dir_all(home)?;
    let partial = home.join(format!("{POINTER}.tmp"));
    fs::write(&partial, json!({ "dataDir": dir }).to_string())?;
    fs::rename(&partial, home.join(POINTER))
}

/// A move keeps the underlying error, to be logged.
type Move<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Copies the data to `target`, records it there and marks what is left in
/// `source` as a backup. On failure `source` is untouched and still in use.
fn relocate(source: &Path, target: &Path, home: &Path) -> Move {
    if target.starts_with(source) {
        return Err("the new data folder is inside the old one".into());
    }
    let staging = target.with_file_name(STAGING);
    let result = copy_and_swap(source, target, &staging, home);
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    } else if let Err(error) = retire(source) {
        // The pointer already names the new folder, so this is only tidiness.
        tracing::warn!(%error, "could not mark the old database as a backup");
    }
    result
}

fn copy_and_swap(source: &Path, target: &Path, staging: &Path, home: &Path) -> Move {
    // Left by a move that was interrupted.
    if staging.exists() {
        fs::remove_dir_all(staging)?;
    }
    copy_tree(source, staging, true)?;
    let copy = copy_database(&source.join(DATABASE), &staging.join(DATABASE))?;
    rebase(&copy, source, target)?;
    drop(copy);

    // Whatever is already there is set aside, never overwritten.
    if target.exists() && fs::remove_dir(target).is_err() {
        fs::rename(
            target,
            target.with_file_name(format!("{FOLDER}.previous-{}", now_ms())),
        )?;
    }
    fs::rename(staging, target)?;
    if let Err(error) = write_pointer(home, target) {
        fs::rename(target, staging)?;
        return Err(error.into());
    }
    Ok(())
}

/// Copies everything but the database, the pointer and half-streamed files.
fn copy_tree(from: &Path, to: &Path, top: bool) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if top && (name.starts_with(DATABASE) || name.starts_with(POINTER)) {
            continue;
        }
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            if name == "stream" && from.ends_with("cache") {
                continue;
            }
            copy_tree(&source, &target, false)?;
        } else {
            let copied = fs::copy(&source, &target)?;
            if copied != entry.metadata()?.len() {
                return Err(io::Error::other("a file was copied only in part"));
            }
        }
    }
    Ok(())
}

/// A consistent copy of the database, including what is still in its log.
fn copy_database(from: &Path, to: &Path) -> Move<Connection> {
    let source = Connection::open(from)?;
    let mut copy = Connection::open(to)?;
    Backup::new(&source, &mut copy)?.run_to_completion(1024, Default::default(), None)?;
    let check: String = copy.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    if check != "ok" {
        return Err(format!("the copy of the library is damaged: {check}").into());
    }
    Ok(copy)
}

/// `path` as it will be once `source` has become `target`.
fn moved(path: &str, source: &Path, target: &Path) -> Option<String> {
    let rest = Path::new(path).strip_prefix(source).ok()?;
    let path = if rest.as_os_str().is_empty() {
        target.to_owned()
    } else {
        target.join(rest)
    };
    Some(path.to_string_lossy().into_owned())
}

/// Rewrites the absolute paths that point into the old folder.
fn rebase(db: &Connection, source: &Path, target: &Path) -> Move {
    let table = |name: &str| -> Move<bool> {
        Ok(db.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [name],
            |row| row.get(0),
        )?)
    };
    if table("offline_cache")? {
        let mut statement = db.prepare("SELECT ref_key, path FROM offline_cache")?;
        let rows: Vec<(String, String)> = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let default = source.join("cache");
        for (key, path) in rows {
            // Copies in the default cache are kept relative to it.
            let new = match Path::new(&path).strip_prefix(&default) {
                Ok(rest) => Some(rest.to_string_lossy().into_owned()),
                Err(_) => moved(&path, source, target),
            };
            if let Some(new) = new {
                db.execute(
                    "UPDATE offline_cache SET path = ?2 WHERE ref_key = ?1",
                    [&key, &new],
                )?;
            }
        }
    }
    if table("settings")? {
        let location: Option<String> = db
            .query_row(
                "SELECT value_json FROM settings WHERE key = ?1",
                [cache::LOCATION],
                |row| row.get(0),
            )
            .optional()?;
        let new = location
            .and_then(|text| serde_json::from_str::<String>(&text).ok())
            .filter(|path| !path.is_empty())
            .and_then(|path| moved(&path, source, target));
        if let Some(new) = new {
            db.execute(
                "UPDATE settings SET value_json = ?2 WHERE key = ?1",
                [cache::LOCATION, &json!(new).to_string()],
            )?;
        }
    }
    Ok(())
}

/// Renames the database a move leaves behind, so it is not taken for a live one.
fn retire(dir: &Path) -> Move {
    let database = dir.join(DATABASE);
    // Folds the log into the database, which closing then removes.
    Connection::open(&database)?.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    let backup = dir.join(BACKUP);
    if backup.exists() {
        fs::rename(&backup, dir.join(format!("{BACKUP}-{}", now_ms())))?;
    }
    fs::rename(database, backup)?;
    Ok(())
}
