//! The incremental scanner (SDS §6.1). It only ever reads from scan folders.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

use super::artwork::{Artwork, ArtworkCache, SIZES, file_name};
use super::tags::{self, AUDIO_EXTENSIONS, Skip, Tags};
use crate::db::Database;
use crate::error::Result;
use crate::events::{CoreEvent, EventBus};
use crate::identity;
use crate::model::{ScanProgress, ScanSummary};
use crate::platform::{FileRef, FolderRef, LibraryFs};
use crate::time::now_ms;

pub(crate) const BATCH: usize = 500;
const MAX_THREADS: usize = 8;
const COVER_NAMES: [&str; 3] = ["cover", "folder", "front"];

pub(crate) struct Context<'a> {
    pub db: &'a Database,
    pub events: &'a EventBus,
    pub fs: &'a dyn LibraryFs,
    pub artwork_dir: &'a Path,
}

struct Folder {
    id: String,
    folder_ref: FolderRef,
    reachable: bool,
}

#[derive(Clone)]
struct Cover {
    file: FileRef,
    stamp: i64,
}

struct Found {
    folder_id: String,
    folder_name: String,
    rel_path: String,
    canonical: String,
    file: FileRef,
    size: i64,
    mtime: i64,
    cover: Option<Cover>,
}

impl Found {
    fn cover_stamp(&self) -> i64 {
        self.cover.as_ref().map_or(0, |cover| cover.stamp)
    }
}

/// A file as the index last saw it.
struct Indexed {
    id: String,
    folder_id: String,
    rel_path: String,
    size: i64,
    mtime: i64,
    cover_stamp: i64,
    status: String,
    track_key: Option<String>,
    duration_ms: Option<u64>,
    /// Whether the codec has been read. Files indexed without it are read again.
    probed: bool,
}

#[derive(Clone)]
enum Change {
    Added,
    Updated,
    /// Keeps the id of the file that vanished.
    Moved(String),
}

struct Parsed {
    found: Found,
    tags: Result<Tags, Skip>,
    artwork: Option<Artwork>,
}

struct Skipped {
    path: String,
    reason: &'static str,
}

fn extension(name: &str) -> String {
    name.rsplit_once('.')
        .map_or_else(String::new, |(_, ext)| ext.to_ascii_lowercase())
}

fn split_dir(rel_path: &str) -> (&str, &str) {
    rel_path.rsplit_once('/').unwrap_or(("", rel_path))
}

/// The folder image's rank, if the file is one.
fn cover_rank(name: &str) -> Option<usize> {
    let (stem, ext) = name.rsplit_once('.')?;
    if !ext.eq_ignore_ascii_case("jpg") && !ext.eq_ignore_ascii_case("png") {
        return None;
    }
    COVER_NAMES
        .iter()
        .position(|cover| stem.eq_ignore_ascii_case(cover))
}

fn stamp_of(name: &str, size: u64, mtime: i64) -> i64 {
    let digest = identity::sha1_hex(format!("{name}|{size}|{mtime}").as_bytes());
    // Fifteen hex digits always fit; never zero, which means "no cover".
    i64::from_str_radix(&digest[..15], 16).unwrap_or(1).max(1)
}

fn load_folders(db: &Database) -> Result<Vec<Folder>> {
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT id, folder_ref, reachable FROM scan_folders ORDER BY added_at, rowid",
        )?;
        let folders = statement.query_map([], |row| {
            Ok(Folder {
                id: row.get(0)?,
                folder_ref: FolderRef(row.get(1)?),
                reachable: row.get(2)?,
            })
        })?;
        Ok(folders.collect::<rusqlite::Result<_>>()?)
    })
}

/// Every indexed file, by canonical path.
fn load_indexed(db: &Database) -> Result<HashMap<String, Indexed>> {
    db.read(|connection| {
        let mut statement = connection.prepare(
            "SELECT f.canonical_path, f.id, f.folder_id, f.rel_path, f.size, f.mtime,
                    f.cover_stamp, f.status, t.track_key, t.duration_ms,
                    t.id IS NULL OR t.codec IS NOT NULL
             FROM files f LEFT JOIN tracks t ON t.file_id = f.id",
        )?;
        let files = statement.query_map([], |row| {
            Ok((
                row.get(0)?,
                Indexed {
                    id: row.get(1)?,
                    folder_id: row.get(2)?,
                    rel_path: row.get(3)?,
                    size: row.get(4)?,
                    mtime: row.get(5)?,
                    cover_stamp: row.get(6)?,
                    status: row.get(7)?,
                    track_key: row.get(8)?,
                    duration_ms: row.get(9)?,
                    probed: row.get(10)?,
                },
            ))
        })?;
        Ok(files.collect::<rusqlite::Result<_>>()?)
    })
}

/// What a walk of one folder produced.
struct Walk {
    files: Vec<Found>,
    /// Relative paths that could not be read; nothing under them is removed.
    unreadable: Vec<String>,
}

fn walk(fs: &dyn LibraryFs, folder: &Folder, canonical: &str) -> Result<Walk> {
    let folder_name = canonical.rsplit('/').next().unwrap_or(canonical);
    let mut files = Vec::new();
    let mut unreadable = Vec::new();
    // Directory → the best folder image in it.
    let mut covers: HashMap<String, (usize, Cover)> = HashMap::new();
    for entry in fs.walk(&folder.folder_ref)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                let path = error.details.as_ref().and_then(|d| d.as_str());
                unreadable.push(path.unwrap_or_default().to_owned());
                continue;
            }
        };
        let (dir, name) = split_dir(&entry.rel_path);
        if let Some(rank) = cover_rank(name) {
            if covers.get(dir).is_none_or(|(best, _)| rank < *best) {
                let cover = Cover {
                    stamp: stamp_of(name, entry.stat.size, entry.stat.mtime),
                    file: entry.file,
                };
                covers.insert(dir.to_owned(), (rank, cover));
            }
        } else if AUDIO_EXTENSIONS.contains(&extension(name).as_str()) {
            files.push(Found {
                folder_id: folder.id.clone(),
                folder_name: folder_name.to_owned(),
                canonical: format!("{canonical}/{}", entry.rel_path),
                rel_path: entry.rel_path,
                file: entry.file,
                size: entry.stat.size as i64,
                mtime: entry.stat.mtime,
                cover: None,
            });
        }
    }
    for found in &mut files {
        found.cover = covers
            .get(split_dir(&found.rel_path).0)
            .map(|(_, cover)| cover.clone());
    }
    Ok(Walk { files, unreadable })
}

fn read_file(fs: &dyn LibraryFs, cache: &ArtworkCache, found: Found) -> Parsed {
    let (dir, name) = split_dir(&found.rel_path);
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let parent = match dir.rsplit('/').next() {
        Some(parent) if !parent.is_empty() => parent,
        _ => &found.folder_name,
    };
    // A drive root has no folder name worth showing.
    let parent = (!parent.ends_with(':')).then_some(parent);
    let tags = match fs.open(&found.file) {
        Ok(source) => tags::read(source, &extension(name), stem, parent),
        Err(_) => Err(Skip::Unreadable),
    };
    let artwork = tags.as_ref().ok().and_then(|tags| {
        let embedded = tags.picture.as_deref().and_then(|bytes| cache.store(bytes));
        embedded.or_else(|| {
            let source = fs.open(&found.cover.as_ref()?.file).ok()?;
            let mut bytes = Vec::new();
            // One byte over the limit is enough for the cache to refuse it.
            source
                .take(super::artwork::MAX_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            cache.store(&bytes)
        })
    });
    Parsed {
        found,
        tags,
        artwork,
    }
}

/// Reads files on several threads.
fn read_all(fs: &dyn LibraryFs, cache: &ArtworkCache, files: Vec<Found>) -> Vec<Parsed> {
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(MAX_THREADS);
    let share = files.len().div_ceil(threads).max(1);
    let mut files = files.into_iter();
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        loop {
            let chunk: Vec<Found> = files.by_ref().take(share).collect();
            if chunk.is_empty() {
                break;
            }
            handles.push(scope.spawn(move || {
                chunk
                    .into_iter()
                    .map(|found| read_file(fs, cache, found))
                    .collect::<Vec<_>>()
            }));
        }
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

fn write_track(connection: &Connection, file_id: &str, parsed: &Parsed, tags: &Tags) -> Result<()> {
    if let Some(artwork) = &parsed.artwork {
        connection
            .prepare_cached(
                "INSERT INTO artwork (id, w64_path, w300_path, w640_path, dominant_color)
                 VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (id) DO NOTHING",
            )?
            .execute(params![
                artwork.id,
                file_name(&artwork.id, SIZES[0]),
                file_name(&artwork.id, SIZES[1]),
                file_name(&artwork.id, SIZES[2]),
                artwork.dominant_color,
            ])?;
    }
    // The Artists view and album identity follow the album artist.
    let listed_artist = tags
        .album_artist
        .as_deref()
        .unwrap_or_else(|| identity::primary_artist(&tags.artist));
    let (dir, name) = split_dir(&parsed.found.rel_path);
    let path_tail = match dir.rsplit('/').next() {
        Some(parent) if !parent.is_empty() => format!("{parent}/{name}"),
        _ => name.to_owned(),
    };
    connection
        .prepare_cached(
            "INSERT INTO tracks (id, file_id, origin, title, artist, album, album_artist,
                 album_id, artist_id, title_fold, artist_fold, album_fold, track_no, disc_no,
                 year, genres_json, genre, path_tail, duration_ms, mbid, track_key,
                 artwork_id, replaygain_json, listed_artist, codec, bitrate_kbps)
             VALUES (?1, ?1, 'library', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                 ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)
             ON CONFLICT (id) DO UPDATE SET
                 title = ?2, artist = ?3, album = ?4, album_artist = ?5, album_id = ?6,
                 artist_id = ?7, title_fold = ?8, artist_fold = ?9, album_fold = ?10,
                 track_no = ?11, disc_no = ?12, year = ?13, genres_json = ?14, genre = ?15,
                 path_tail = ?16, duration_ms = ?17, mbid = ?18, track_key = ?19,
                 artwork_id = ?20, replaygain_json = ?21, listed_artist = ?22, codec = ?23,
                 bitrate_kbps = ?24",
        )?
        .execute(params![
            file_id,
            tags.title,
            tags.artist,
            tags.album,
            tags.album_artist,
            identity::album_id(listed_artist, &tags.album),
            identity::artist_id(listed_artist),
            identity::fold(&tags.title),
            identity::fold(&tags.artist),
            identity::fold(&tags.album),
            tags.track_no,
            tags.disc_no,
            tags.year,
            serde_json::Value::from(tags.genres.clone()).to_string(),
            tags.genres.join(" "),
            path_tail,
            tags.duration_ms,
            tags.mbid,
            identity::track_key(&tags.artist, &tags.title),
            parsed.artwork.as_ref().map(|artwork| &artwork.id),
            tags.replaygain_json,
            listed_artist,
            tags.codec,
            tags.bitrate_kbps,
        ])?;
    Ok(())
}

fn folder_exists(connection: &Connection, id: &str) -> Result<bool> {
    Ok(connection
        .prepare_cached("SELECT 1 FROM scan_folders WHERE id = ?1")?
        .exists([id])?)
}

fn remove_file(connection: &Connection, id: &str) -> Result<()> {
    connection
        .prepare_cached("DELETE FROM tracks WHERE file_id = ?1")?
        .execute([id])?;
    connection
        .prepare_cached("UPDATE files SET status = 'removed' WHERE id = ?1")?
        .execute([id])?;
    Ok(())
}

/// Writes one batch of read files in one transaction.
fn write_batch(
    db: &Database,
    batch: Vec<(Parsed, Change)>,
    added_at: i64,
) -> Result<(ScanSummary, Vec<Skipped>)> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        let mut summary = ScanSummary::default();
        let mut skipped = Vec::new();
        for (parsed, change) in &batch {
            let found = &parsed.found;
            // The folder may have been removed since it was walked.
            if !folder_exists(&transaction, &found.folder_id)? {
                continue;
            }
            let existing: Option<String> = transaction
                .prepare_cached("SELECT id FROM files WHERE canonical_path = ?1")?
                .query_row([&found.canonical], |row| row.get(0))
                .optional()?;
            let tags = match &parsed.tags {
                Ok(tags) => tags,
                Err(skip) => {
                    skipped.push(Skipped {
                        path: found.canonical.clone(),
                        reason: skip.reason(),
                    });
                    // A file that is momentarily unreadable keeps its entry; one
                    // whose content is now bad leaves the library.
                    if let (Some(id), false) = (&existing, *skip == Skip::Unreadable) {
                        remove_file(&transaction, id)?;
                    }
                    continue;
                }
            };
            let file_id = match change {
                Change::Moved(id) => {
                    // Something once indexed at the destination gives way.
                    transaction.execute(
                        "DELETE FROM files WHERE canonical_path = ?1 AND id <> ?2",
                        params![found.canonical, id],
                    )?;
                    transaction.execute(
                        "UPDATE files SET canonical_path = ?2 WHERE id = ?1",
                        params![id, found.canonical],
                    )?;
                    summary.moved += 1;
                    id.clone()
                }
                Change::Added | Change::Updated => {
                    if matches!(change, Change::Added) {
                        summary.added += 1;
                    } else {
                        summary.updated += 1;
                    }
                    // A path indexed before keeps its id.
                    existing.unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
                }
            };
            transaction
                .prepare_cached(
                    "INSERT INTO files (id, folder_id, rel_path, canonical_path, size, mtime,
                         cover_stamp, status, indexed_at, added_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'present', ?8, ?9)
                     ON CONFLICT (id) DO UPDATE SET folder_id = ?2, rel_path = ?3, size = ?5,
                         mtime = ?6, cover_stamp = ?7, status = 'present', indexed_at = ?8",
                )?
                .execute(params![
                    file_id,
                    found.folder_id,
                    found.rel_path,
                    found.canonical,
                    found.size,
                    found.mtime,
                    found.cover_stamp(),
                    now_ms(),
                    added_at,
                ])?;
            write_track(&transaction, &file_id, parsed, tags)?;
        }
        transaction.commit()?;
        Ok((summary, skipped))
    })
}

/// Marks folders that cannot be reached, and their files, unavailable.
fn mark_unreachable(db: &Database, ids: Vec<String>) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for id in ids {
            transaction.execute("UPDATE scan_folders SET reachable = 0 WHERE id = ?1", [&id])?;
            transaction.execute(
                "UPDATE files SET status = 'unavailable'
                 WHERE folder_id = ?1 AND status = 'present'",
                [&id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })
}

/// Deletes artwork no track refers to any more.
pub(crate) fn collect_garbage(db: &Database, artwork_dir: &Path) -> Result<()> {
    let unused: Vec<String> = db.write(|connection| {
        let mut statement = connection.prepare(
            "DELETE FROM artwork WHERE NOT EXISTS
                 (SELECT 1 FROM tracks WHERE tracks.artwork_id = artwork.id)
             RETURNING id",
        )?;
        let ids = statement.query_map([], |row| row.get(0))?;
        Ok(ids.collect::<rusqlite::Result<_>>()?)
    })?;
    for id in unused {
        for size in SIZES {
            let _ = std::fs::remove_file(artwork_dir.join(file_name(&id, size)));
        }
    }
    Ok(())
}

/// Everything the walk of all folders found.
#[derive(Default)]
struct Walked {
    files: Vec<Found>,
    /// Reachable folder id → its canonical path and unreadable relative paths.
    folders: HashMap<String, (String, Vec<String>)>,
    unreachable: Vec<String>,
    skipped: Vec<Skipped>,
    availability_changed: bool,
}

fn walk_all(fs: &dyn LibraryFs, folders: &[Folder]) -> Walked {
    let mut walked = Walked::default();
    let mut seen = HashSet::new();
    for folder in folders {
        let result = fs
            .canonical(&folder.folder_ref)
            .and_then(|canonical| Ok((walk(fs, folder, &canonical)?, canonical)));
        match result {
            // A drive pulled mid-walk must not look like deleted files.
            Ok((walk, canonical)) if fs.is_reachable(&folder.folder_ref) => {
                for path in &walk.unreadable {
                    walked.skipped.push(Skipped {
                        path: format!("{canonical}/{path}"),
                        reason: Skip::Unreadable.reason(),
                    });
                }
                // Nested scan folders index each file once.
                walked.files.extend(
                    walk.files
                        .into_iter()
                        .filter(|file| seen.insert(file.canonical.clone())),
                );
                walked.availability_changed |= !folder.reachable;
                walked
                    .folders
                    .insert(folder.id.clone(), (canonical, walk.unreadable));
            }
            _ => {
                walked.availability_changed |= folder.reachable;
                walked.unreachable.push(folder.id.clone());
            }
        }
    }
    walked
}

/// How the walk differs from the index.
struct Diff {
    new: Vec<Found>,
    changed: Vec<Found>,
    /// Unchanged files whose status or folder needs updating: id, folder, path.
    restored: Vec<(String, String, String)>,
    vanished: Vec<Indexed>,
}

fn diff(
    files: Vec<Found>,
    mut indexed: HashMap<String, Indexed>,
    folders: &HashMap<String, (String, Vec<String>)>,
) -> Diff {
    let mut new = Vec::new();
    let mut changed = Vec::new();
    let mut restored = Vec::new();
    for file in files {
        match indexed.remove(&file.canonical) {
            Some(known) if known.status == "removed" => new.push(file),
            Some(known)
                if known.size == file.size
                    && known.mtime == file.mtime
                    && known.cover_stamp == file.cover_stamp()
                    && known.probed =>
            {
                if known.status != "present"
                    || known.folder_id != file.folder_id
                    || known.rel_path != file.rel_path
                {
                    restored.push((known.id, file.folder_id, file.rel_path));
                }
            }
            Some(_) => changed.push(file),
            None => new.push(file),
        }
    }
    // What is left was not seen. Only a walked folder can lose files, and not
    // from the parts of it that could not be read.
    let vanished = indexed
        .into_values()
        .filter(|known| known.status != "removed")
        .filter(|known| {
            folders
                .get(&known.folder_id)
                .is_some_and(|(_, unreadable)| {
                    !unreadable.iter().any(|path| {
                        path.is_empty()
                            || known.rel_path == *path
                            || known.rel_path.starts_with(&format!("{path}/"))
                    })
                })
        })
        .collect();
    Diff {
        new,
        changed,
        restored,
        vanished,
    }
}

/// Pairs each read file with how it should be written. A move is accepted only
/// when a new and a vanished file match each other one to one.
fn match_moves(parsed: Vec<Parsed>, vanished: &[Indexed]) -> (Vec<(Parsed, Change)>, Vec<usize>) {
    let mut candidates: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (index, known) in vanished.iter().enumerate() {
        candidates
            .entry((known.size, known.mtime))
            .or_default()
            .push(index);
    }
    let matches: Vec<Vec<usize>> = parsed
        .iter()
        .map(|parsed| {
            let Ok(tags) = &parsed.tags else {
                return Vec::new();
            };
            let key = identity::track_key(&tags.artist, &tags.title);
            let same = |&index: &usize| {
                vanished[index].track_key.as_deref() == Some(key.as_str())
                    && identity::durations_match(vanished[index].duration_ms, tags.duration_ms)
            };
            candidates
                .get(&(parsed.found.size, parsed.found.mtime))
                .map_or_else(Vec::new, |found| {
                    found.iter().copied().filter(same).collect()
                })
        })
        .collect();
    let mut claims: HashMap<usize, u32> = HashMap::new();
    for &index in matches.iter().flatten() {
        *claims.entry(index).or_default() += 1;
    }
    let mut moved = Vec::new();
    let changes = parsed
        .into_iter()
        .zip(matches)
        .map(|(parsed, matched)| match matched[..] {
            [index] if claims[&index] == 1 => {
                moved.push(index);
                (parsed, Change::Moved(vanished[index].id.clone()))
            }
            _ => (parsed, Change::Added),
        })
        .collect();
    (changes, moved)
}

fn chunks<T>(items: Vec<T>) -> impl Iterator<Item = Vec<T>> {
    let mut items = items.into_iter();
    std::iter::from_fn(move || {
        let chunk: Vec<T> = items.by_ref().take(BATCH).collect();
        (!chunk.is_empty()).then_some(chunk)
    })
}

/// Counts what has been written and announces it.
struct Writer<'a> {
    context: &'a Context<'a>,
    /// Shared by everything one scan adds, so it dates a whole arrival.
    started_at: i64,
    total: u32,
    processed: u32,
    summary: ScanSummary,
    skipped: Vec<Skipped>,
}

impl Writer<'_> {
    fn commit(&mut self, batch: Vec<(Parsed, Change)>) -> Result<()> {
        self.processed += batch.len() as u32;
        let (written, skipped) = write_batch(self.context.db, batch, self.started_at)?;
        self.summary.added += written.added;
        self.summary.updated += written.updated;
        self.summary.moved += written.moved;
        self.skipped.extend(skipped);
        self.context
            .events
            .emit(CoreEvent::ScanProgress(ScanProgress {
                processed: self.processed,
                total: self.total,
            }));
        self.context.events.emit(CoreEvent::LibraryChanged);
        Ok(())
    }
}

fn restore(db: &Database, files: Vec<(String, String, String)>) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for (id, folder_id, rel_path) in files {
            if folder_exists(&transaction, &folder_id)? {
                transaction
                    .prepare_cached(
                        "UPDATE files SET status = 'present', folder_id = ?2, rel_path = ?3
                         WHERE id = ?1",
                    )?
                    .execute(params![id, folder_id, rel_path])?;
            }
        }
        transaction.commit()?;
        Ok(())
    })
}

/// Removes vanished files, replaces the report and records the scan.
fn finish(
    db: &Database,
    removed: Vec<String>,
    skipped: Vec<Skipped>,
    folders: HashMap<String, (String, Vec<String>)>,
) -> Result<()> {
    db.write(move |connection| {
        let transaction = connection.transaction()?;
        for id in removed {
            remove_file(&transaction, &id)?;
        }
        transaction.execute("DELETE FROM scan_report", [])?;
        let at = now_ms();
        for entry in skipped {
            transaction
                .prepare_cached("INSERT INTO scan_report (path, reason, at) VALUES (?1, ?2, ?3)")?
                .execute(params![entry.path, entry.reason, at])?;
        }
        for (id, (canonical, _)) in folders {
            // A link may now point elsewhere; two folders can never collide.
            transaction.execute(
                "UPDATE OR IGNORE scan_folders SET canonical_path = ?2 WHERE id = ?1",
                params![id, canonical],
            )?;
            transaction.execute(
                "UPDATE scan_folders SET reachable = 1, last_scan_at = ?2 WHERE id = ?1",
                params![id, at],
            )?;
        }
        transaction.commit()?;
        Ok(())
    })
}

pub(crate) fn scan(context: &Context) -> Result<ScanSummary> {
    let Context {
        db,
        events,
        fs,
        artwork_dir,
    } = *context;
    events.emit(CoreEvent::ScanProgress(ScanProgress {
        processed: 0,
        total: 0,
    }));

    // Walk everything first: a move between folders needs both sides.
    let walked = walk_all(fs, &load_folders(db)?);
    mark_unreachable(db, walked.unreachable)?;
    let changes = diff(walked.files, load_indexed(db)?, &walked.folders);
    let availability_changed = walked.availability_changed || !changes.restored.is_empty();
    restore(db, changes.restored)?;
    if availability_changed {
        events.emit(CoreEvent::LibraryChanged);
    }

    let cache = ArtworkCache::new(artwork_dir);
    let mut writer = Writer {
        context,
        started_at: now_ms(),
        total: (changes.new.len() + changes.changed.len()) as u32,
        processed: 0,
        summary: ScanSummary::default(),
        skipped: walked.skipped,
    };

    // New files that could be a vanished one are read together.
    let sizes: HashSet<(i64, i64)> = changes
        .vanished
        .iter()
        .map(|known| (known.size, known.mtime))
        .collect();
    let (possible_moves, new): (Vec<Found>, Vec<Found>) = changes
        .new
        .into_iter()
        .partition(|file| sizes.contains(&(file.size, file.mtime)));
    let (possible_moves, moved) =
        match_moves(read_all(fs, &cache, possible_moves), &changes.vanished);
    for batch in chunks(possible_moves) {
        writer.commit(batch)?;
    }
    for (files, change) in [(new, Change::Added), (changes.changed, Change::Updated)] {
        for chunk in chunks(files) {
            let batch = read_all(fs, &cache, chunk)
                .into_iter()
                .map(|parsed| (parsed, change.clone()))
                .collect();
            writer.commit(batch)?;
        }
    }

    let moved: HashSet<usize> = moved.into_iter().collect();
    let removed: Vec<String> = changes
        .vanished
        .into_iter()
        .enumerate()
        .filter(|(index, _)| !moved.contains(index))
        .map(|(_, known)| known.id)
        .collect();
    let Writer {
        mut summary,
        skipped,
        ..
    } = writer;
    summary.removed = removed.len() as u32;
    summary.skipped = skipped.len() as u32;
    finish(db, removed, skipped, walked.folders)?;
    collect_garbage(db, artwork_dir)?;

    events.emit(CoreEvent::LibraryChanged);
    events.emit(CoreEvent::ScanFinished(summary));
    Ok(summary)
}
