use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::db::Database;

struct Rig {
    _root: TempDir,
    home: PathBuf,
    install: PathBuf,
}

impl Rig {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let install = root.path().join("install");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&install).unwrap();
        Self {
            _root: root,
            home,
            install,
        }
    }

    fn locate(&self) -> Result<Located> {
        self.locate_in(&self.install, &[])
    }

    fn locate_in(&self, install: &Path, protected: &[PathBuf]) -> Result<Located> {
        locate(&Places {
            home: &self.home,
            install: Some(install),
            protected,
        })
    }

    fn data(&self) -> PathBuf {
        self.install.join("data")
    }
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// A library with a playlist, a setting, history and a cached track, as a
/// version that kept absolute paths left it.
fn library(dir: &Path) {
    let db = Database::open(&dir.join(DATABASE)).unwrap();
    let cached = text(&dir.join("cache").join("tracks").join("key"));
    let elsewhere = text(&dir.join("Mine").join("Melody cache"));
    db.write(move |connection| {
        connection.execute(
            "INSERT INTO playlists (id, name, kind, created_at, updated_at)
             VALUES ('p', 'Road trip', 'user', 0, 0)",
            [],
        )?;
        connection.execute(
            "INSERT INTO play_history (track_key, ref_json, played_at, ms_played)
             VALUES ('k', '{}', 1, 2)",
            [],
        )?;
        connection.execute(
            "INSERT INTO settings VALUES ('cache.location', ?1, 0)",
            [json!(elsewhere).to_string()],
        )?;
        connection.execute(
            "INSERT INTO offline_cache (ref_key, source_id, path, complete)
             VALUES ('key', 's', ?1, 1)",
            [cached],
        )?;
        Ok(())
    })
    .unwrap();
    for (file, bytes) in [
        ("cache/tracks/key", "audio"),
        ("cache/stream/half", "gone"),
        ("artwork/a-64.jpg", "art"),
        ("avatars/me.jpg", "face"),
        ("logs/melody.log", "log"),
    ] {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

fn read(dir: &Path, sql: &str) -> String {
    let connection = Connection::open(dir.join(DATABASE)).unwrap();
    connection.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn playlist(dir: &Path) -> String {
    read(dir, "SELECT name FROM playlists WHERE id = 'p'")
}

#[test]
fn a_new_install_keeps_its_data_beside_the_app_and_finds_it_again() {
    let rig = Rig::new();
    for _ in 0..2 {
        let located = rig.locate().unwrap();
        assert_eq!((located.dir, located.notice), (rig.data(), None));
        Database::open(&rig.data().join(DATABASE)).unwrap();
    }
}

#[test]
fn a_development_build_stays_in_the_app_data_folder() {
    let rig = Rig::new();
    library(&rig.home);
    let located = locate(&Places {
        home: &rig.home,
        install: None,
        protected: &[],
    })
    .unwrap();
    assert_eq!(located.dir, rig.home);
    assert!(!rig.data().exists());
}

#[test]
fn an_existing_library_moves_whole_and_leaves_a_backup() {
    let rig = Rig::new();
    library(&rig.home);

    let located = rig.locate().unwrap();
    assert_eq!((located.dir, located.notice), (rig.data(), None));

    let data = rig.data();
    assert_eq!(playlist(&data), "Road trip");
    assert_eq!(read(&data, "SELECT track_key FROM play_history"), "k");
    for file in ["artwork/a-64.jpg", "avatars/me.jpg", "logs/melody.log"] {
        assert!(data.join(file).is_file(), "{file}");
    }
    assert!(!data.join("cache/stream").exists());

    // Default cache paths become relative, others follow the folder.
    let recorded = read(&data, "SELECT path FROM offline_cache");
    assert_eq!(
        Path::new(&recorded),
        Path::new("tracks").join("key"),
        "{recorded}"
    );
    assert_eq!(
        fs::read(data.join("cache").join(recorded)).unwrap(),
        b"audio"
    );
    let location: String =
        serde_json::from_str(&read(&data, "SELECT value_json FROM settings")).unwrap();
    assert_eq!(Path::new(&location), data.join("Mine").join("Melody cache"));

    assert!(!rig.home.join(DATABASE).exists());
    assert!(rig.home.join(BACKUP).is_file());
    assert_eq!(rig.locate().unwrap().dir, data);
}

#[test]
fn what_is_still_in_the_write_ahead_log_moves_too() {
    let rig = Rig::new();
    library(&rig.home);
    // Held open, so the change below stays in the log.
    let open = Connection::open(rig.home.join(DATABASE)).unwrap();
    open.execute("UPDATE playlists SET name = 'Latest'", [])
        .unwrap();

    assert_eq!(rig.locate().unwrap().dir, rig.data());
    assert_eq!(playlist(&rig.data()), "Latest");
    drop(open);
}

#[test]
fn a_failed_move_keeps_the_old_data_in_use_and_says_so() {
    let rig = Rig::new();
    library(&rig.home);
    // A file where the staging folder has to go.
    fs::write(rig.install.join(STAGING), b"").unwrap();

    let located = rig.locate().unwrap();
    assert_eq!(located.dir, rig.home);
    assert_eq!(located.notice, Some(DataNotice::MoveFailed));
    assert!(located.problem.is_some());
    assert_eq!(playlist(&rig.home), "Road trip");
    assert!(!rig.data().exists());

    fs::remove_file(rig.install.join(STAGING)).unwrap();
    assert_eq!(rig.locate().unwrap().dir, rig.data());
}

#[test]
fn a_damaged_database_is_not_moved() {
    let rig = Rig::new();
    fs::write(rig.home.join(DATABASE), b"not a database").unwrap();
    let located = rig.locate().unwrap();
    assert_eq!(located.notice, Some(DataNotice::MoveFailed));
    assert_eq!(
        fs::read(rig.home.join(DATABASE)).unwrap(),
        b"not a database"
    );
    assert!(!rig.data().exists() && !rig.install.join(STAGING).exists());
}

#[test]
fn a_protected_install_folder_leaves_the_data_where_it_is() {
    let rig = Rig::new();
    let protected = vec![rig.install.clone()];
    for _ in 0..2 {
        let located = rig.locate_in(&rig.install, &protected).unwrap();
        assert_eq!(located.dir, rig.home);
        assert_eq!(located.notice, Some(DataNotice::NotWritable));
        Database::open(&rig.home.join(DATABASE)).unwrap();
    }
    assert!(!rig.data().exists());
}

#[test]
fn installing_elsewhere_brings_the_library_along() {
    let rig = Rig::new();
    library(&rig.home);
    rig.locate().unwrap();

    let next = rig.install.with_file_name("next");
    fs::create_dir_all(&next).unwrap();
    let located = rig.locate_in(&next, &[]).unwrap();
    assert_eq!(located.dir, next.join("data"));
    assert_eq!(playlist(&located.dir), "Road trip");
    assert!(rig.data().join(BACKUP).is_file());
}

#[test]
fn a_stale_folder_in_the_way_is_set_aside() {
    let rig = Rig::new();
    library(&rig.home);
    fs::create_dir_all(rig.data()).unwrap();
    fs::write(rig.data().join("keep"), b"x").unwrap();

    assert_eq!(rig.locate().unwrap().dir, rig.data());
    let aside = fs::read_dir(&rig.install)
        .unwrap()
        .flatten()
        .find(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("data.previous-")
        })
        .unwrap();
    assert!(aside.path().join("keep").is_file());
}

#[test]
fn a_missing_library_is_never_replaced_by_an_empty_one() {
    let rig = Rig::new();
    library(&rig.home);
    rig.locate().unwrap();

    // The drive holding the old install is gone, and Melody is now elsewhere.
    let gone = rig.install.with_file_name("gone");
    fs::rename(&rig.install, &gone).unwrap();
    let next = rig.install.with_file_name("next");
    fs::create_dir_all(&next).unwrap();

    let error = rig.locate_in(&next, &[]).unwrap_err();
    assert_eq!(error.code, "DATA_MISSING");
    assert!(!next.join("data").exists());
    assert!(rig.home.join(BACKUP).is_file());

    // Without the pointer, the backup still shows there was a library.
    fs::remove_file(rig.home.join(POINTER)).unwrap();
    let error = rig.locate_in(&next, &[]).unwrap_err();
    assert_eq!(error.code, "DATA_MISSING");

    fs::rename(&gone, &rig.install).unwrap();
}

#[test]
fn a_renamed_install_folder_keeps_its_library() {
    let rig = Rig::new();
    library(&rig.home);
    rig.locate().unwrap();

    let renamed = rig.install.with_file_name("renamed");
    fs::rename(&rig.install, &renamed).unwrap();
    let located = rig.locate_in(&renamed, &[]).unwrap();
    assert_eq!(located.dir, renamed.join("data"));
    assert_eq!(playlist(&located.dir), "Road trip");
}

#[test]
fn a_damaged_pointer_stops_the_start() {
    let rig = Rig::new();
    fs::write(rig.home.join(POINTER), b"{").unwrap();
    assert_eq!(rig.locate().unwrap_err().code, "DATA_POINTER_DAMAGED");
}
