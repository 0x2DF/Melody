//! Benchmarks for the SRS §5.1 library targets. Run on an SSD with:
//! `cargo test -p melody --release -- --ignored --nocapture bench`

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use melody_core::db::Database;
use melody_core::events::EventBus;
use melody_core::library::Library;
use melody_core::model::{AlbumQuery, SearchScope, TrackQuery, TrackSort};
use melody_core::platform::FolderRef;

use crate::platform::DesktopFs;
use crate::watch_tests::silent_wav;

const FILES: usize = 100_000;
const PER_ALBUM: usize = 10;
const ALBUMS_PER_ARTIST: usize = 5;

const WORDS: &[&str] = &[
    "amber", "blue", "cedar", "dawn", "echo", "fern", "gold", "harbor", "iron", "jade", "kite",
    "lunar", "mist", "north", "ocean", "pine", "quartz", "river", "stone", "tide",
];

fn word(seed: usize) -> &'static str {
    WORDS[seed % WORDS.len()]
}

/// An ID3v2.4 text frame.
fn frame(id: &str, text: &str) -> Vec<u8> {
    let mut bytes = id.as_bytes().to_vec();
    bytes.extend(syncsafe(text.len() as u32 + 1));
    bytes.extend([0, 0, 3]);
    bytes.extend(text.as_bytes());
    bytes
}

fn syncsafe(value: u32) -> [u8; 4] {
    [21, 14, 7, 0].map(|shift| ((value >> shift) & 0x7f) as u8)
}

/// A short WAV carrying title, artist, album and track number.
fn tagged_wav(number: usize) -> Vec<u8> {
    let album = number / PER_ALBUM;
    let artist = album / ALBUMS_PER_ARTIST;
    let mut frames = frame(
        "TIT2",
        &format!("{} {} {number}", word(number), word(number / 7)),
    );
    frames.extend(frame("TPE1", &format!("{} artist {artist}", word(artist))));
    frames.extend(frame("TALB", &format!("{} album {album}", word(album / 3))));
    frames.extend(frame("TRCK", &(number % PER_ALBUM + 1).to_string()));
    let mut id3 = b"ID3\x04\x00\x00".to_vec();
    id3.extend(syncsafe(frames.len() as u32));
    id3.extend(frames);
    if id3.len() % 2 == 1 {
        id3.push(0);
    }

    let mut bytes = silent_wav();
    bytes.truncate(44 + 800);
    bytes[40..44].copy_from_slice(&800u32.to_le_bytes());
    bytes.extend(b"id3 ");
    bytes.extend((id3.len() as u32).to_le_bytes());
    bytes.extend(id3);
    let size = bytes.len() as u32 - 8;
    bytes[4..8].copy_from_slice(&size.to_le_bytes());
    bytes
}

fn generate(root: &Path) {
    for number in 0..FILES {
        let album = number / PER_ALBUM;
        let directory = root
            .join(format!("artist{}", album / ALBUMS_PER_ARTIST))
            .join(format!("album{album}"));
        if number % PER_ALBUM == 0 {
            std::fs::create_dir_all(&directory).unwrap();
        }
        std::fs::write(directory.join(format!("{number}.wav")), tagged_wav(number)).unwrap();
    }
}

fn timed<T>(job: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let result = job();
    (result, start.elapsed())
}

#[test]
#[ignore = "benchmark: writes 100,000 files"]
fn bench_library_at_100k() {
    let music = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let (_, generation) = timed(|| generate(music.path()));
    println!("generated {FILES} files in {generation:.1?}");

    let library = Library::new(
        Database::open(&data.path().join("melody.db")).unwrap(),
        EventBus::new(),
        Arc::new(DesktopFs),
        data.path().join("artwork"),
    );
    library
        .add_folder(&FolderRef(music.path().to_string_lossy().into_owned()))
        .unwrap();

    let (summary, initial) = timed(|| library.scan().unwrap());
    let rate = FILES as f64 / initial.as_secs_f64();
    println!("initial scan: {initial:.1?} ({rate:.0} files/s)");
    assert_eq!(summary.added as usize, FILES);
    let (summary, rescan) = timed(|| library.scan().unwrap());
    println!("rescan with no changes: {rescan:.2?}");
    assert_eq!(summary.added + summary.updated + summary.removed, 0);

    let queries = [
        "a",
        "am",
        "amber",
        "blue ri",
        "stone artist 7",
        "album 12",
        "gold gold 4",
        "zzz",
        "ocean artist",
        "ti",
    ];
    let mut slowest = Duration::ZERO;
    for query in queries {
        let (results, took) = timed(|| library.search(query, &[SearchScope::Library]).unwrap());
        println!(
            "search {query:?}: {} results in {took:.1?}",
            results.library.len()
        );
        slowest = slowest.max(took);
    }

    for sort in [TrackSort::Title, TrackSort::Artist, TrackSort::Album] {
        let query = TrackQuery {
            sort,
            offset: 90_000,
            limit: 200,
            ..TrackQuery::default()
        };
        let (_, took) = timed(|| library.tracks(&query).unwrap());
        println!("page at 90,000 by {sort:?}: {took:.1?}");
    }
    let (albums, took) = timed(|| library.albums(&AlbumQuery::default()).unwrap());
    println!("{} albums in {took:.1?}", albums.len());
    let (artists, took) = timed(|| library.artists().unwrap());
    println!("{} artists in {took:.1?}", artists.len());

    assert!(rate >= 200.0, "initial scan below 200 files/s");
    assert!(rescan <= Duration::from_secs(10), "rescan above 10 s");
    assert!(slowest <= Duration::from_millis(200), "search above 200 ms");
}
