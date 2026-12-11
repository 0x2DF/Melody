//! The library worker with the real file system and watcher.

use std::sync::Arc;
use std::time::{Duration, Instant};

use melody_core::db::Database;
use melody_core::events::EventBus;
use melody_core::library::Library;
use melody_core::model::TrackQuery;
use melody_core::platform::FolderRef;

use crate::platform::DesktopFs;

/// A tagless, silent 8 kHz mono WAV lasting one second.
pub fn silent_wav() -> Vec<u8> {
    let data = 8_000u32;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8_000u32.to_le_bytes());
    bytes.extend(8_000u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    bytes.resize(bytes.len() + data as usize, 128);
    bytes
}

fn wait_for(library: &Library, tracks: u32) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let total = library.tracks(&TrackQuery::default()).unwrap().total;
        if total == tracks {
            return;
        }
        assert!(Instant::now() < deadline, "{total} tracks, not {tracks}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn file_changes_reach_the_library_without_a_restart() {
    let music = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    std::fs::write(music.path().join("one.wav"), silent_wav()).unwrap();
    let library = Library::new(
        Database::open(&data.path().join("melody.db")).unwrap(),
        EventBus::new(),
        Arc::new(DesktopFs),
        data.path().join("artwork"),
    );
    library.start().unwrap();
    library
        .add_folder(&FolderRef(music.path().to_string_lossy().into_owned()))
        .unwrap();
    wait_for(&library, 1);

    std::fs::create_dir(music.path().join("album")).unwrap();
    std::fs::write(music.path().join("album").join("two.wav"), silent_wav()).unwrap();
    wait_for(&library, 2);

    std::fs::remove_file(music.path().join("one.wav")).unwrap();
    wait_for(&library, 1);
    library.stop();
}
