//! Scanner, identity-over-moves and query tests over real fixture folders.

use std::collections::HashSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use lofty::config::WriteOptions;
use lofty::tag::{ItemKey, Tag, TagExt, TagType};

use super::artwork::png;
use super::*;
use crate::model::{Availability, TrackSort};
use crate::platform::{FileEntry, FileRef, FileStat, FsEvent, MediaSource, WatchHandle};

/// `std::fs` with switches to make parts of the disk unreachable.
#[derive(Default)]
struct TestFs {
    offline: Mutex<HashSet<String>>,
    unreadable_dirs: Mutex<HashSet<String>>,
}

impl LibraryFs for TestFs {
    fn canonical(&self, root: &FolderRef) -> Result<String> {
        if !self.is_reachable(root) {
            return Err(AppError::new("LIB_FOLDER_UNREACHABLE", "unreachable"));
        }
        let path = std::fs::canonicalize(&root.0)?;
        let path = path.to_string_lossy().replace(r"\\?\", "");
        Ok(path.replace('\\', "/").trim_end_matches('/').to_owned())
    }

    fn walk(&self, root: &FolderRef) -> Result<Box<dyn Iterator<Item = Result<FileEntry>>>> {
        let base = PathBuf::from(&root.0);
        let unreadable = self.unreadable_dirs.lock().unwrap().clone();
        let mut entries: Vec<Result<FileEntry>> = unreadable
            .iter()
            .map(|dir| Err(AppError::new("LIB_UNREADABLE", "no").with_details(dir.as_str())))
            .collect();
        for entry in walkdir::WalkDir::new(&base).sort_by_file_name() {
            let entry = entry.unwrap();
            if !entry.file_type().is_file() {
                continue;
            }
            let rel_path = entry
                .path()
                .strip_prefix(&base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if unreadable
                .iter()
                .any(|dir| rel_path.starts_with(&format!("{dir}/")))
            {
                continue;
            }
            let file = FileRef(entry.path().to_string_lossy().into_owned());
            entries.push(Ok(FileEntry {
                stat: self.stat(&file)?,
                file,
                rel_path,
            }));
        }
        Ok(Box::new(entries.into_iter()))
    }

    fn file(&self, root: &FolderRef, rel_path: &str) -> FileRef {
        let path = Path::new(&root.0).join(rel_path);
        FileRef(path.to_string_lossy().into_owned())
    }

    fn open(&self, file: &FileRef) -> Result<Box<dyn MediaSource>> {
        Ok(Box::new(File::open(&file.0)?))
    }

    fn stat(&self, file: &FileRef) -> Result<FileStat> {
        let metadata = std::fs::metadata(&file.0)?;
        let mtime = metadata.modified()?.duration_since(UNIX_EPOCH).unwrap();
        Ok(FileStat {
            size: metadata.len(),
            mtime: mtime.as_millis() as i64,
        })
    }

    fn watch(&self, _: &FolderRef, _: Sender<FsEvent>) -> Result<Option<WatchHandle>> {
        Ok(None)
    }

    fn is_reachable(&self, root: &FolderRef) -> bool {
        !self.offline.lock().unwrap().contains(&root.0) && Path::new(&root.0).is_dir()
    }
}

#[derive(Default)]
struct Meta<'a> {
    title: &'a str,
    artist: &'a str,
    album: &'a str,
    album_artist: &'a str,
    genre: &'a str,
    track: u32,
    disc: u32,
    seconds: u32,
}

/// A silent 8 kHz mono WAV, with an ID3v2 tag for whatever `meta` sets.
fn write_wav(path: &Path, meta: &Meta) {
    let data = vec![128u8; 8_000 * meta.seconds.max(1) as usize];
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes()); // PCM
    bytes.extend(1u16.to_le_bytes()); // mono
    bytes.extend(8_000u32.to_le_bytes());
    bytes.extend(8_000u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();

    let mut tag = Tag::new(TagType::Id3v2);
    let (track, disc) = (meta.track.to_string(), meta.disc.to_string());
    for (key, value) in [
        (ItemKey::TrackTitle, meta.title),
        (ItemKey::TrackArtist, meta.artist),
        (ItemKey::AlbumTitle, meta.album),
        (ItemKey::AlbumArtist, meta.album_artist),
        (ItemKey::Genre, meta.genre),
        (
            ItemKey::TrackNumber,
            if meta.track > 0 { &track } else { "" },
        ),
        (ItemKey::DiscNumber, if meta.disc > 0 { &disc } else { "" }),
    ] {
        if !value.is_empty() {
            tag.insert_text(key, value.to_owned());
        }
    }
    if tag.item_count() > 0 {
        tag.save_to_path(path, WriteOptions::default()).unwrap();
    }
}

fn song<'a>(title: &'a str, artist: &'a str, album: &'a str) -> Meta<'a> {
    Meta {
        title,
        artist,
        album,
        ..Meta::default()
    }
}

struct Fixture {
    music: tempfile::TempDir,
    _data: tempfile::TempDir,
    fs: Arc<TestFs>,
    events: EventBus,
    library: Library,
    artwork_dir: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let music = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let db = Database::open(&data.path().join("melody.db")).unwrap();
        let fs = Arc::new(TestFs::default());
        let events = EventBus::new();
        let artwork_dir = data.path().join("artwork");
        let library = Library::new(db, events.clone(), fs.clone(), artwork_dir.clone());
        Self {
            music,
            _data: data,
            fs,
            events,
            library,
            artwork_dir,
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.music.path().join(rel)
    }

    fn folder_ref(&self, rel: &str) -> FolderRef {
        let path = if rel.is_empty() {
            self.music.path().to_owned()
        } else {
            self.path(rel)
        };
        FolderRef(path.to_string_lossy().into_owned())
    }

    fn add(&self, rel: &str, meta: Meta) {
        write_wav(&self.path(rel), &meta);
    }

    fn add_folder(&self, rel: &str) -> ScanFolder {
        self.library.add_folder(&self.folder_ref(rel)).unwrap()
    }

    fn scan(&self) -> ScanSummary {
        self.library.scan().unwrap()
    }

    fn tracks(&self) -> Vec<Track> {
        let query = TrackQuery::default();
        self.library.tracks(&query).unwrap().items
    }

    fn by_title(&self, title: &str) -> Track {
        self.tracks()
            .into_iter()
            .find(|track| track.title == title)
            .unwrap_or_else(|| panic!("no track {title}"))
    }

    fn titles(&self, query: &str) -> Vec<String> {
        self.library
            .search(query, &[SearchScope::Library])
            .unwrap()
            .library
            .into_iter()
            .map(|track| track.title)
            .collect()
    }
}

fn added(added: u32) -> ScanSummary {
    ScanSummary {
        added,
        ..ScanSummary::default()
    }
}

#[test]
fn scans_valid_untagged_duplicate_and_nested_files_and_reports_bad_ones() {
    let fixture = Fixture::new();
    let tagged = Meta {
        genre: "Jazz; Modal",
        track: 1,
        seconds: 2,
        ..song("So What", "Miles Davis", "Kind of Blue")
    };
    fixture.add("miles/01.wav", tagged);
    fixture.add("Loose Ends/untitled demo.wav", Meta::default());
    fixture.add("a/same.wav", song("Same", "Twin", "Pair"));
    fixture.add("b/c/d/same.wav", song("Same", "Twin", "Pair"));
    std::fs::write(fixture.path("broken.mp3"), vec![1u8; 2_000]).unwrap();
    std::fs::write(fixture.path("notes.txt"), b"not audio").unwrap();
    fixture.add_folder("");

    let summary = fixture.scan();

    assert_eq!((summary.added, summary.skipped), (4, 1));
    let so_what = fixture.by_title("So What");
    assert_eq!(so_what.artist, "Miles Davis");
    assert_eq!(so_what.album.as_deref(), Some("Kind of Blue"));
    assert_eq!(so_what.track_no, Some(1));
    assert_eq!(so_what.genres, ["Jazz", "Modal"]);
    assert_eq!(so_what.duration_ms, Some(2_000));
    assert_eq!(so_what.availability, Availability::Available);
    let untagged = fixture.by_title("untitled demo");
    assert_eq!(untagged.artist, "Unknown Artist");
    assert_eq!(untagged.album.as_deref(), Some("Loose Ends"));
    let twins = fixture.tracks().into_iter().filter(|t| t.title == "Same");
    assert_eq!(twins.count(), 2);
    let report = fixture.library.scan_report().unwrap();
    assert_eq!(report.len(), 1);
    assert!(report[0].path.ends_with("/broken.mp3"));
    let folder = &fixture.library.folders().unwrap()[0];
    assert_eq!(folder.track_count, 4);
    assert!(folder.last_scan_at.is_some());
}

#[test]
fn rescans_pick_up_only_what_changed() {
    let fixture = Fixture::new();
    fixture.add("one.wav", song("One", "A", "X"));
    fixture.add("two.wav", song("Two", "A", "X"));
    fixture.add_folder("");
    assert_eq!(fixture.scan(), added(2));
    assert_eq!(fixture.scan(), ScanSummary::default());
    let one = fixture.by_title("One").id;

    fixture.add(
        "one.wav",
        Meta {
            seconds: 3,
            ..song("One again", "A", "X")
        },
    );
    std::fs::remove_file(fixture.path("two.wav")).unwrap();
    fixture.add("three.wav", song("Three", "A", "X"));
    let summary = fixture.scan();

    assert_eq!((summary.added, summary.updated, summary.removed), (1, 1, 1));
    assert_eq!(fixture.by_title("One again").id, one);
    assert_eq!(fixture.tracks().len(), 2);
    assert!(fixture.titles("two").is_empty());
}

#[test]
fn a_file_indexed_without_its_codec_is_read_again() {
    let fixture = Fixture::new();
    fixture.add("one.wav", song("One", "A", "X"));
    fixture.add_folder("");
    assert_eq!(fixture.scan(), added(1));
    let db = Database::open(&fixture._data.path().join("melody.db")).unwrap();
    db.write(|c| Ok(c.execute("UPDATE tracks SET codec = NULL, bitrate_kbps = NULL", [])?))
        .unwrap();

    assert_eq!(fixture.scan().updated, 1);
    let track = fixture.by_title("One");
    assert_eq!(track.codec.as_deref(), Some("WAV"));
    assert!(track.bitrate_kbps.is_some());
    assert_eq!(fixture.scan(), ScanSummary::default());
}

#[test]
fn a_restored_file_gets_its_old_id_back() {
    let fixture = Fixture::new();
    fixture.add("one.wav", song("One", "A", "X"));
    fixture.add_folder("");
    fixture.scan();
    let id = fixture.by_title("One").id;
    let bytes = std::fs::read(fixture.path("one.wav")).unwrap();
    std::fs::remove_file(fixture.path("one.wav")).unwrap();
    fixture.scan();
    std::fs::write(fixture.path("one.wav"), bytes).unwrap();
    fixture.scan();
    assert_eq!(fixture.by_title("One").id, id);
}

#[test]
fn a_moved_file_keeps_its_id() {
    let fixture = Fixture::new();
    fixture.add("old/one.wav", song("One", "A", "X"));
    fixture.add_folder("");
    fixture.scan();
    let id = fixture.by_title("One").id;

    std::fs::create_dir(fixture.path("new")).unwrap();
    std::fs::rename(fixture.path("old/one.wav"), fixture.path("new/1.wav")).unwrap();
    let summary = fixture.scan();

    assert_eq!((summary.moved, summary.added, summary.removed), (1, 0, 0));
    assert_eq!(fixture.by_title("One").id, id);
    // Back again, over the record left behind.
    std::fs::rename(fixture.path("new/1.wav"), fixture.path("old/one.wav")).unwrap();
    assert_eq!(fixture.scan().moved, 1);
    assert_eq!(fixture.by_title("One").id, id);
}

#[test]
fn an_ambiguous_move_is_not_guessed() {
    let fixture = Fixture::new();
    let modified = UNIX_EPOCH + Duration::from_secs(1_000_000);
    let touch = |rel: &str| {
        File::options()
            .write(true)
            .open(fixture.path(rel))
            .unwrap()
            .set_modified(modified)
            .unwrap();
    };
    for rel in ["a.wav", "b.wav"] {
        fixture.add(rel, song("Twin", "A", "X"));
        touch(rel);
    }
    fixture.add_folder("");
    fixture.scan();

    std::fs::rename(fixture.path("a.wav"), fixture.path("c.wav")).unwrap();
    std::fs::rename(fixture.path("b.wav"), fixture.path("d.wav")).unwrap();
    let summary = fixture.scan();

    assert_eq!((summary.moved, summary.added, summary.removed), (0, 2, 2));
}

#[test]
fn an_unreachable_folder_keeps_its_tracks_until_it_returns() {
    let fixture = Fixture::new();
    fixture.add("one.wav", song("One", "A", "X"));
    let folder = fixture.add_folder("");
    fixture.scan();
    let root = fixture.folder_ref("").0;

    fixture.fs.offline.lock().unwrap().insert(root.clone());
    assert_eq!(fixture.scan(), ScanSummary::default());
    assert_eq!(
        fixture.by_title("One").availability,
        Availability::Unavailable
    );
    assert!(!fixture.library.folders().unwrap()[0].reachable);

    fixture.fs.offline.lock().unwrap().remove(&root);
    assert_eq!(fixture.scan(), ScanSummary::default());
    assert_eq!(
        fixture.by_title("One").availability,
        Availability::Available
    );
    assert_eq!(fixture.library.folders().unwrap()[0].id, folder.id);
}

#[test]
fn an_unreadable_subfolder_removes_nothing() {
    let fixture = Fixture::new();
    fixture.add("locked/one.wav", song("One", "A", "X"));
    fixture.add_folder("");
    fixture.scan();

    fixture
        .fs
        .unreadable_dirs
        .lock()
        .unwrap()
        .insert("locked".into());
    let summary = fixture.scan();

    assert_eq!((summary.removed, summary.skipped), (0, 1));
    assert_eq!(fixture.tracks().len(), 1);
}

#[test]
fn nested_folders_index_each_file_once_and_survive_removal() {
    let fixture = Fixture::new();
    fixture.add("top.wav", song("Top", "A", "X"));
    fixture.add("inner/deep.wav", song("Deep", "A", "X"));
    let outer = fixture.add_folder("");
    let inner = fixture.add_folder("inner");
    assert_eq!(fixture.scan(), added(2));
    let counts: Vec<u32> = fixture
        .library
        .folders()
        .unwrap()
        .iter()
        .map(|folder| folder.track_count)
        .collect();
    assert_eq!(counts, [2, 1]);
    let listing = fixture.library.folder(&inner.id, "").unwrap();
    assert_eq!(listing.tracks.len(), 1);
    let deep = fixture.by_title("Deep").id;

    fixture.library.remove_folder(&outer.id).unwrap();

    assert_eq!(fixture.tracks().len(), 1);
    assert_eq!(fixture.by_title("Deep").id, deep);
    assert_eq!(fixture.scan(), ScanSummary::default());
    fixture.library.remove_folder(&inner.id).unwrap();
    assert!(fixture.tracks().is_empty());
}

#[test]
fn the_same_folder_is_not_added_twice() {
    let fixture = Fixture::new();
    fixture.add_folder("");
    let error = fixture
        .library
        .add_folder(&fixture.folder_ref(""))
        .unwrap_err();
    assert_eq!(error.code, "LIB_FOLDER_EXISTS");
}

#[test]
fn the_folder_tree_mirrors_the_directories() {
    let fixture = Fixture::new();
    fixture.add("root.wav", song("Root", "A", "X"));
    fixture.add("Jazz/b.wav", song("B", "A", "X"));
    fixture.add("Jazz/a.wav", song("A", "A", "X"));
    fixture.add("Jazz/Live/c.wav", song("C", "A", "X"));
    let folder = fixture.add_folder("");
    fixture.scan();

    let root = fixture.library.folder(&folder.id, "").unwrap();
    assert_eq!(root.tracks.len(), 1);
    assert_eq!(root.folders.len(), 1);
    assert_eq!(root.folders[0].track_count, 3);

    let jazz = fixture.library.folder(&folder.id, "Jazz").unwrap();
    let titles: Vec<&str> = jazz.tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, ["A", "B"]);
    assert_eq!(jazz.folders[0].path, "Jazz/Live");
}

#[test]
fn albums_group_by_album_artist_across_discs() {
    let fixture = Fixture::new();
    let compilation = |title, artist, disc| Meta {
        album_artist: "Various Artists",
        disc,
        ..song(title, artist, "Hits")
    };
    fixture.add("1.wav", compilation("One", "Ann", 1));
    fixture.add("2.wav", compilation("Two", "Bob", 2));
    fixture.add("3.wav", song("Solo", "Ann; Guest", "Alone"));
    fixture.add("4.wav", song("Other", "Cat", "Alone"));
    fixture.add_folder("");
    fixture.scan();

    let albums = fixture.library.albums(&AlbumQuery::default()).unwrap();
    let summary: Vec<_> = albums
        .iter()
        .map(|a| (a.name.as_str(), a.artist.as_str(), a.track_count))
        .collect();
    assert_eq!(summary.len(), 3);
    assert!(summary.contains(&("Hits", "Various Artists", 2)));
    assert!(summary.contains(&("Alone", "Ann", 1)));
    assert!(summary.contains(&("Alone", "Cat", 1)));
    let artists: Vec<String> = fixture
        .library
        .artists()
        .unwrap()
        .into_iter()
        .map(|artist| artist.name)
        .collect();
    assert_eq!(artists, ["Ann", "Cat", "Various Artists"]);

    let hits = albums.iter().find(|a| a.name == "Hits").unwrap();
    let query = TrackQuery {
        album_id: Some(hits.id.clone()),
        sort: TrackSort::Album,
        ..TrackQuery::default()
    };
    let page = fixture.library.tracks(&query).unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0].title, "One");
}

#[test]
fn track_lists_page_sort_and_filter() {
    let fixture = Fixture::new();
    for (rel, title) in [("1.wav", "beta"), ("2.wav", "Alpha"), ("3.wav", "Émile")] {
        fixture.add(rel, song(title, "A", "X"));
    }
    fixture.add_folder("");
    fixture.scan();

    let query = |filter: &str, descending, offset, limit| {
        let page = fixture
            .library
            .tracks(&TrackQuery {
                filter: Some(filter.into()),
                descending,
                offset,
                limit,
                ..TrackQuery::default()
            })
            .unwrap();
        let titles: Vec<String> = page.items.into_iter().map(|t| t.title).collect();
        (page.total, titles.join(","))
    };
    assert_eq!(query("", false, 0, 0), (3, "Alpha,beta,Émile".into()));
    assert_eq!(query("", true, 1, 1), (3, "beta".into()));
    assert_eq!(query("emi", false, 0, 0), (1, "Émile".into()));
}

#[test]
fn search_folds_accents_matches_prefixes_and_boosts_exact_names() {
    let fixture = Fixture::new();
    fixture.add("1.wav", song("Héroes", "David Bowie", "Heroes"));
    fixture.add(
        "2.wav",
        Meta {
            genre: "Shoegaze",
            ..song("Bowie tribute", "Nobody", "Odds")
        },
    );
    fixture.add("3.wav", song("Quiet", "Bowie", "Low"));
    fixture.add_folder("");
    fixture.scan();

    assert_eq!(fixture.titles("heroes"), ["Héroes"]);
    assert_eq!(fixture.titles("HÉRO"), ["Héroes"]);
    assert_eq!(fixture.titles("david her"), ["Héroes"]);
    assert_eq!(fixture.titles("shoeg"), ["Bowie tribute"]);
    // Only the last word is a prefix.
    assert!(fixture.titles("her david").is_empty());
    let bowie = fixture.titles("bowie");
    assert_eq!(bowie.len(), 3);
    assert_eq!(bowie[0], "Quiet", "exact artist comes first");
    assert!(fixture.titles("  \"*-( ").is_empty());
    assert!(fixture.titles("bowie\" OR \"nothing").is_empty());
    let none = fixture.library.search("heroes", &[]).unwrap();
    assert!(none.library.is_empty());
}

#[test]
fn folder_art_is_used_when_added_and_cleared_with_its_tracks() {
    let fixture = Fixture::new();
    fixture.add("album/1.wav", song("One", "A", "X"));
    let folder = fixture.add_folder("");
    fixture.scan();
    assert_eq!(fixture.by_title("One").artwork_id, None);

    std::fs::write(fixture.path("album/Cover.PNG"), png(80, 80, [200, 0, 0])).unwrap();
    fixture.scan();

    let artwork = fixture.by_title("One").artwork_id.unwrap();
    let file = fixture.library.artwork_file(&artwork, 300).unwrap();
    assert!(file.starts_with(&fixture.artwork_dir));
    assert_eq!(fixture.library.artwork_file(&artwork, 5), None);
    assert_eq!(fixture.library.artwork_file("../../melody", 64), None);
    let album = &fixture.library.albums(&AlbumQuery::default()).unwrap()[0];
    assert!(album.color.is_some());

    fixture.library.remove_folder(&folder.id).unwrap();
    assert!(!file.exists());
}

#[test]
fn a_scan_announces_progress_and_completion() {
    let fixture = Fixture::new();
    fixture.add("1.wav", song("One", "A", "X"));
    fixture.add_folder("");
    let mut events = fixture.events.subscribe();
    fixture.scan();

    let mut names = Vec::new();
    while let Ok(event) = events.try_recv() {
        names.push(event.name());
    }
    assert_eq!(names.first(), Some(&"scan:progress"));
    assert_eq!(names.last(), Some(&"scan:finished"));
    assert!(names.contains(&"library:changed"));
}

#[test]
fn recent_albums_follow_when_a_file_first_arrived_not_when_it_changed() {
    let fixture = Fixture::new();
    let newest = || -> Vec<String> {
        let albums = fixture.library.recent_albums().unwrap();
        albums.into_iter().map(|album| album.name).collect()
    };
    fixture.add("old/one.wav", song("One", "A", "Old"));
    fixture.add_folder("");
    fixture.scan();
    // The clock that dates an arrival counts in milliseconds.
    std::thread::sleep(std::time::Duration::from_millis(5));
    fixture.add("new/two.wav", song("Two", "B", "New"));
    fixture.scan();
    assert_eq!(newest(), ["New", "Old"]);

    std::thread::sleep(std::time::Duration::from_millis(5));
    fixture.add("old/one.wav", song("One again", "A", "Old"));
    fixture.scan();
    assert_eq!(newest(), ["New", "Old"]);
}

#[test]
fn a_generated_manifest_reads_back_as_a_source_naming_the_same_files() {
    use crate::model::{SourceAuth, SourceKind};
    use crate::net::runtime;
    use crate::sources::generate::{ManifestGenerator, ManifestRequest};
    use crate::sources::testing::{Rig, server};
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, ResponseTemplate};

    let fixture = Fixture::new();
    let names = ["Jazz/50% off.wav", "Jazz/No #1/a; b.wav", "Jazz/é.wav"];
    for (index, name) in names.iter().enumerate() {
        let title = format!("Song {index}");
        fixture.add(name, song(&title, "Ann", "Takes"));
    }
    std::fs::write(fixture.path("Jazz/é.lrc"), "[00:00.00]la").unwrap();
    let folder = fixture.add_folder("");
    fixture.scan();
    let generator = ManifestGenerator::new(
        fixture.library.inner.db.clone(),
        fixture.events.clone(),
        fixture.fs.clone(),
        fixture.artwork_dir.clone(),
    );
    let mut request = ManifestRequest {
        folder_id: folder.id,
        path: "Jazz".into(),
        out_dir: fixture.folder_ref(""),
        base_url: None,
        artwork: true,
    };
    let summary = generator.split(&request, 2).unwrap();
    assert_eq!((summary.tracks, summary.parts), (3, 2));

    let server = server();
    for name in ["melody-manifest.json", "melody-manifest.part-2.json"] {
        let body = std::fs::read(fixture.path(name)).unwrap();
        let mock = Mock::given(method("GET"))
            .and(path(format!("/{name}")))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(body));
        runtime().block_on(mock.mount(&server));
    }
    let rig = Rig::new();
    let address = format!("{}/melody-manifest.json", server.uri());
    let source = rig.add(SourceKind::Manifest, address, SourceAuth::None);
    rig.refresh(&source.id).unwrap();
    assert_eq!(rig.source(&source.id).message, None);
    assert_eq!(rig.column("title"), ["Song 0", "Song 1", "Song 2"]);

    let root = url::Url::from_directory_path(fixture.music.path()).unwrap();
    let addresses: Vec<(String, Option<String>)> = rig
        .db
        .read(|connection| {
            let mut statement =
                connection.prepare("SELECT stream_url, lyrics_url FROM source_tracks")?;
            let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .unwrap();
    assert_eq!(addresses.iter().filter(|(_, l)| l.is_some()).count(), 1);
    for (stream, lyrics) in addresses {
        for address in [Some(stream), lyrics].into_iter().flatten() {
            let relative = address.strip_prefix(&format!("{}/", server.uri())).unwrap();
            let file = root.join(relative).unwrap().to_file_path().unwrap();
            assert!(file.is_file(), "{address}");
        }
    }

    request.base_url = Some("https://music.example/shared".into());
    generator.generate(&request).unwrap();
    let written = std::fs::read_to_string(fixture.path("melody-manifest.json")).unwrap();
    assert!(written.contains("\"url\":\"https://music.example/shared/50%25%20off.wav\""));
}
