//! Reads over the index: lists, the folder tree and search (SDS §6.9).

use std::collections::{BTreeMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use unicode_normalization::UnicodeNormalization;

use crate::error::{AppError, Result};
use crate::identity::fold;
use crate::model::{
    Album, AlbumQuery, Artist, Availability, FolderListing, Origin, ScanFolder, ScanReportEntry,
    Subfolder, Track, TrackPage, TrackQuery, TrackSort,
};

const MAX_PAGE: u32 = 1_000;
const SEARCH_LIMIT: usize = 100;
const MAX_TERMS: usize = 16;
const RECENT_ALBUMS: usize = 12;

pub(crate) const TRACK_COLUMNS: &str = "t.id, t.origin, t.title, t.artist, t.album, t.album_artist,
    t.album_id, t.artist_id, t.track_no, t.disc_no, t.year, t.genres_json, t.duration_ms,
    t.mbid, t.track_key, t.artwork_id, t.source_id, t.item_id,
    CASE
        WHEN t.source_id IS NULL THEN
            CASE WHEN f.status = 'present' THEN 'available' ELSE 'unavailable' END
        WHEN NOT (SELECT CASE t.origin WHEN 'preset' THEN presets_unlocked ELSE unlocked END
                  FROM source_access) THEN 'locked'
        WHEN EXISTS (SELECT 1 FROM offline_cache c WHERE c.ref_key = t.id AND c.complete)
            THEN 'cached'
        WHEN EXISTS (SELECT 1 FROM sources x WHERE x.id = t.source_id AND x.status = 'online' AND x.listed)
            AND NOT EXISTS (SELECT 1 FROM source_tracks m WHERE m.track_id = t.id AND m.missing)
            THEN 'available'
        ELSE 'unavailable'
    END, t.codec, t.bitrate_kbps";

/// Selects the tracks whose `pk` is chosen by `ids`. Choosing them first, from
/// indexes alone, means only the rows returned are ever joined.
fn select_chosen(ids: &str, order: &str) -> String {
    format!(
        "SELECT {TRACK_COLUMNS} FROM ({ids}) chosen
             CROSS JOIN tracks t ON t.pk = chosen.pk
             LEFT JOIN files f ON f.id = t.file_id
         ORDER BY {order}"
    )
}

pub(crate) fn track(row: &Row) -> rusqlite::Result<Track> {
    let origin = match row.get::<_, String>(1)?.as_str() {
        "catalog" => Origin::Catalog,
        "preset" => Origin::Preset,
        _ => Origin::Library,
    };
    let genres: String = row.get(11)?;
    let availability = match row.get::<_, String>(18)?.as_str() {
        "available" => Availability::Available,
        "cached" => Availability::Cached,
        "locked" => Availability::Locked,
        _ => Availability::Unavailable,
    };
    Ok(Track {
        id: row.get(0)?,
        origin,
        source_id: row.get(16)?,
        item_id: row.get(17)?,
        title: row.get(2)?,
        artist: row.get(3)?,
        album: row.get(4)?,
        album_artist: row.get(5)?,
        album_id: row.get(6)?,
        artist_id: row.get(7)?,
        track_no: row.get(8)?,
        disc_no: row.get(9)?,
        year: row.get(10)?,
        genres: serde_json::from_str(&genres).unwrap_or_default(),
        duration_ms: row.get(12)?,
        mbid: row.get(13)?,
        track_key: row.get(14)?,
        artwork_id: row.get(15)?,
        availability,
        codec: row.get(19)?,
        bitrate_kbps: row.get(20)?,
    })
}

fn collect<T>(rows: impl Iterator<Item = rusqlite::Result<T>>) -> Result<Vec<T>> {
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The bounds of every canonical path below `folder`. `0` follows `/`.
pub(crate) fn below(folder: &str) -> (String, String) {
    (format!("{folder}/"), format!("{folder}0"))
}

/// An FTS5 query matching every word, the last one as a prefix. Words are
/// quoted, so nothing the user types is read as query syntax.
pub(crate) fn match_expression(query: &str) -> Option<String> {
    let query: String = query.nfc().collect();
    let words: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(MAX_TERMS)
        .map(|word| format!("\"{word}\""))
        .collect();
    (!words.is_empty()).then(|| format!("{}*", words.join(" ")))
}

/// Whether there are source tracks that must be left out of the library, which
/// there are while the tier does not allow catalog sources.
pub(crate) fn sources_hidden(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT NOT (SELECT unlocked FROM source_access)
             AND EXISTS (SELECT 1 FROM tracks WHERE source_id IS NOT NULL)",
        [],
        |row| row.get(0),
    )?)
}

/// Whether any preset results are held, which library lists leave out.
fn has_presets(connection: &Connection) -> Result<bool> {
    Ok(connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM tracks WHERE origin = 'preset')",
        [],
        |row| row.get(0),
    )?)
}

/// The `WHERE` clause with its parameters, and the `ORDER BY` of a track list.
fn clauses(query: &TrackQuery, hidden: bool, presets: bool) -> (String, Vec<String>, String) {
    let mut conditions = Vec::new();
    if hidden {
        conditions.push("t.source_id IS NULL".to_owned());
    }
    let mut values = Vec::new();
    for (column, value) in [
        ("t.album_id", &query.album_id),
        ("t.artist_id", &query.artist_id),
    ] {
        if let Some(value) = value {
            conditions.push(format!("{column} = ?"));
            values.push(value.clone());
        }
    }
    if presets {
        // An album or artist page lists preset tracks only when Melody holds
        // nothing else of it, so results never pad out the user's own.
        let mut outside = "t.pk NOT IN (SELECT pk FROM tracks WHERE origin = 'preset')".to_owned();
        for (column, value) in [
            ("album_id", &query.album_id),
            ("artist_id", &query.artist_id),
        ] {
            if let Some(value) = value {
                outside = format!(
                    "({outside} OR NOT EXISTS (SELECT 1 FROM tracks o
                         WHERE o.{column} = ? AND o.origin <> 'preset'))"
                );
                values.push(value.clone());
                break;
            }
        }
        conditions.push(outside);
    }
    if let Some(expression) = query.filter.as_deref().and_then(match_expression) {
        conditions.push("t.pk IN (SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?)".into());
        values.push(expression);
    }
    let filter = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    let columns: &[&str] = match query.sort {
        TrackSort::Title => &["t.title_fold", "t.artist_fold"],
        TrackSort::Artist => &["t.artist_fold", "t.album_fold", "t.disc_no", "t.track_no"],
        TrackSort::Album => &[
            "t.album_fold",
            "t.album_id",
            "t.disc_no",
            "t.track_no",
            "t.title_fold",
        ],
    };
    let direction = if query.descending { "DESC" } else { "ASC" };
    let order: Vec<String> = columns
        .iter()
        .map(|column| format!("{column} {direction}"))
        .collect();
    (filter, values, order.join(", "))
}

/// The ids of every track a list holds, in its order, ignoring paging.
pub(crate) fn track_ids(connection: &Connection, query: &TrackQuery) -> Result<Vec<String>> {
    let (filter, values, order) =
        clauses(query, sources_hidden(connection)?, has_presets(connection)?);
    let mut statement = connection.prepare(&format!(
        "SELECT t.id FROM tracks t{filter} ORDER BY {order}"
    ))?;
    collect(statement.query_map(params_from_iter(&values), |row| row.get(0))?)
}

pub(crate) fn tracks(connection: &Connection, query: &TrackQuery) -> Result<TrackPage> {
    let (filter, values, order) =
        clauses(query, sources_hidden(connection)?, has_presets(connection)?);
    let total = connection.query_row(
        &format!("SELECT count(*) FROM tracks t{filter}"),
        params_from_iter(&values),
        |row| row.get(0),
    )?;
    let limit = match query.limit {
        0 => MAX_PAGE,
        limit => limit.min(MAX_PAGE),
    };
    let ids = format!(
        "SELECT t.pk FROM tracks t{filter} ORDER BY {order} LIMIT {limit} OFFSET {}",
        query.offset
    );
    let sql = select_chosen(&ids, &order);
    let mut statement = connection.prepare(&sql)?;
    let items = collect(statement.query_map(params_from_iter(&values), track)?)?;
    Ok(TrackPage { items, total })
}

pub(crate) fn track_by_id(connection: &Connection, id: &str) -> Result<Track> {
    connection
        .query_row(
            &select_chosen("SELECT pk FROM tracks WHERE id = ?1", "t.pk"),
            [id],
            track,
        )
        .optional()?
        .ok_or_else(|| AppError::new("LIB_TRACK_NOT_FOUND", "That track is not in the library."))
}

pub(crate) fn albums(connection: &Connection, query: &AlbumQuery) -> Result<Vec<Album>> {
    let mut statement = connection.prepare(
        "SELECT g.*, a.dominant_color FROM (
             SELECT album_id, min(album) AS name, min(listed_artist), artist_id, min(year),
                    count(*), coalesce(sum(duration_ms), 0), max(artwork_id) AS art,
                    min(album_fold) AS sort_name
             FROM tracks
             WHERE (?1 IS NULL OR album_id = ?1) AND (?2 IS NULL OR artist_id = ?2)
                 AND (NOT ?3 OR source_id IS NULL)
                 -- Preset results make up an album or artist page only alone.
                 AND (origin <> 'preset'
                      OR (?1 IS NOT NULL AND NOT EXISTS (SELECT 1 FROM tracks o
                              WHERE o.album_id = ?1 AND o.origin <> 'preset'))
                      OR (?2 IS NOT NULL AND NOT EXISTS (SELECT 1 FROM tracks o
                              WHERE o.artist_id = ?2 AND o.origin <> 'preset')))
             GROUP BY album_id
         ) g LEFT JOIN artwork a ON a.id = g.art
         ORDER BY g.sort_name, g.album_id",
    )?;
    let hidden = sources_hidden(connection)?;
    let rows = statement.query_map(params![query.album_id, query.artist_id, hidden], album)?;
    collect(rows)
}

fn album(row: &Row) -> rusqlite::Result<Album> {
    Ok(Album {
        id: row.get(0)?,
        name: row.get(1)?,
        artist: row.get(2)?,
        artist_id: row.get(3)?,
        year: row.get(4)?,
        track_count: row.get(5)?,
        duration_ms: row.get(6)?,
        artwork_id: row.get(7)?,
        color: row.get("dominant_color")?,
    })
}

/// The albums that gained a track most recently. One scan dates everything it
/// adds alike, so the newest file then comes first.
pub(crate) fn recent_albums(connection: &Connection) -> Result<Vec<Album>> {
    let mut statement = connection.prepare(&format!(
        "SELECT g.*, a.dominant_color FROM (
             SELECT t.album_id, min(t.album), min(t.listed_artist), t.artist_id, min(t.year),
                    count(*), coalesce(sum(t.duration_ms), 0), max(t.artwork_id) AS art,
                    min(t.album_fold) AS sort_name, max(f.added_at) AS added,
                    max(f.mtime) AS written
             FROM tracks t JOIN files f ON f.id = t.file_id
             GROUP BY t.album_id
             ORDER BY added DESC, written DESC, sort_name LIMIT {RECENT_ALBUMS}
         ) g LEFT JOIN artwork a ON a.id = g.art
         ORDER BY g.added DESC, g.written DESC, g.sort_name"
    ))?;
    collect(statement.query_map([], album)?)
}

/// The albums catalog sources gained a track of most recently.
pub(crate) fn recent_source_albums(connection: &Connection) -> Result<Vec<Album>> {
    if sources_hidden(connection)? {
        return Ok(Vec::new());
    }
    let mut statement = connection.prepare(&format!(
        "SELECT g.*, a.dominant_color FROM (
             SELECT t.album_id, min(t.album), min(t.listed_artist), t.artist_id, min(t.year),
                    count(*), coalesce(sum(t.duration_ms), 0), max(t.artwork_id) AS art,
                    min(t.album_fold) AS sort_name, max(st.first_seen_at) AS added
             FROM tracks t JOIN source_tracks st ON st.track_id = t.id
             WHERE t.origin = 'catalog'
             GROUP BY t.album_id
             ORDER BY added DESC, sort_name LIMIT {RECENT_ALBUMS}
         ) g LEFT JOIN artwork a ON a.id = g.art
         ORDER BY g.added DESC, g.sort_name"
    ))?;
    collect(statement.query_map([], album)?)
}

/// Album artists, falling back to the track artist.
pub(crate) fn artists(connection: &Connection) -> Result<Vec<Artist>> {
    let mut statement = connection.prepare(
        "SELECT g.*, a.dominant_color FROM (
             SELECT artist_id, min(listed_artist), count(DISTINCT album_id), count(*),
                    max(artwork_id) AS art
             FROM tracks WHERE (NOT ?1 OR source_id IS NULL) AND origin <> 'preset'
             GROUP BY artist_id
         ) g LEFT JOIN artwork a ON a.id = g.art",
    )?;
    let rows = statement.query_map([sources_hidden(connection)?], |row| {
        Ok(Artist {
            id: row.get(0)?,
            name: row.get(1)?,
            album_count: row.get(2)?,
            track_count: row.get(3)?,
            artwork_id: row.get(4)?,
            color: row.get(5)?,
        })
    })?;
    let mut artists = collect(rows)?;
    artists.sort_by_cached_key(|artist| fold(&artist.name));
    Ok(artists)
}

pub(crate) fn folders(connection: &Connection) -> Result<Vec<ScanFolder>> {
    let mut statement = connection.prepare(
        "SELECT id, folder_ref, display_name, reachable, last_scan_at,
             (SELECT count(*) FROM files f JOIN tracks t ON t.file_id = f.id
              WHERE f.canonical_path >= s.canonical_path || '/'
                AND f.canonical_path < s.canonical_path || '0')
         FROM scan_folders s ORDER BY added_at, rowid",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(ScanFolder {
            id: row.get(0)?,
            path: row.get(1)?,
            display_name: row.get(2)?,
            reachable: row.get(3)?,
            last_scan_at: row.get(4)?,
            track_count: row.get(5)?,
        })
    })?;
    collect(rows)
}

/// The folder at `path` below a scan folder, including files that belong to a
/// folder nested inside it.
pub(crate) fn folder(
    connection: &Connection,
    folder_id: &str,
    path: &str,
) -> Result<FolderListing> {
    let root: String = connection
        .query_row(
            "SELECT canonical_path FROM scan_folders WHERE id = ?1",
            [folder_id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or_else(|| {
            AppError::new("LIB_FOLDER_NOT_FOUND", "That folder is not in the library.")
        })?;
    let path = path.trim_matches('/');
    let directory = if path.is_empty() {
        root
    } else {
        format!("{root}/{path}")
    };
    let (low, high) = below(&directory);
    // SQLite's substr counts characters from one.
    let start = low.chars().count() + 1;

    let mut statement = connection.prepare(
        "SELECT substr(f.canonical_path, ?3) FROM files f JOIN tracks t ON t.file_id = f.id
         WHERE f.canonical_path >= ?1 AND f.canonical_path < ?2",
    )?;
    let mut counts: BTreeMap<(String, String), u32> = BTreeMap::new();
    for rest in statement.query_map(params![low, high, start], |row| row.get::<_, String>(0))? {
        if let Some((name, _)) = rest?.split_once('/') {
            *counts.entry((fold(name), name.to_owned())).or_default() += 1;
        }
    }
    let folders = counts
        .into_iter()
        .map(|((_, name), track_count)| Subfolder {
            path: if path.is_empty() {
                name.clone()
            } else {
                format!("{path}/{name}")
            },
            name,
            track_count,
        })
        .collect();

    let mut statement = connection.prepare(&format!(
        "SELECT {TRACK_COLUMNS} FROM files f CROSS JOIN tracks t ON t.file_id = f.id
         WHERE f.canonical_path >= ?1 AND f.canonical_path < ?2
             AND instr(substr(f.canonical_path, ?3), '/') = 0
         ORDER BY f.canonical_path"
    ))?;
    let tracks = collect(statement.query_map(params![low, high, start], track)?)?;
    Ok(FolderListing {
        folder_id: folder_id.to_owned(),
        path: path.to_owned(),
        folders,
        tracks,
    })
}

/// Exact artist or album matches first, then by bm25 with titles weighted most.
/// Searches the local files, or the tracks mirrored from catalog sources.
pub(crate) fn search(connection: &Connection, query: &str, origin: Origin) -> Result<Vec<Track>> {
    let Some(expression) = match_expression(query) else {
        return Ok(Vec::new());
    };
    let wanted = match origin {
        Origin::Library => "NOT IN (SELECT pk FROM tracks WHERE source_id IS NOT NULL)",
        _ if sources_hidden(connection)? => return Ok(Vec::new()),
        _ => "IN (SELECT pk FROM tracks WHERE origin = 'catalog')",
    };
    // With nothing from sources, every match is a local file.
    let mixed: bool = connection.query_row(
        "SELECT EXISTS (SELECT 1 FROM tracks WHERE source_id IS NOT NULL)",
        [],
        |row| row.get(0),
    )?;
    let visible = |column: &str| match (origin, mixed) {
        (Origin::Library, false) => String::new(),
        _ => format!(" AND {column} {wanted}"),
    };
    // `+pk` stops SQLite walking every match to find the few exact ones.
    let exact = format!(
        "SELECT pk FROM (SELECT pk FROM tracks WHERE artist_fold = ?1
             UNION SELECT pk FROM tracks WHERE album_fold = ?1)
         WHERE +pk IN (SELECT rowid FROM tracks_fts WHERE tracks_fts MATCH ?2){}",
        visible("+pk")
    );
    let mut statement = connection.prepare_cached(&format!(
        "{} LIMIT {SEARCH_LIMIT}",
        select_chosen(&exact, "t.artist_fold, t.album_fold, t.disc_no, t.track_no")
    ))?;
    let mut results = collect(statement.query_map(params![fold(query), expression], track)?)?;
    let mut seen: HashSet<String> = results.iter().map(|track| track.id.clone()).collect();

    let ranked = format!(
        "SELECT rowid AS pk, bm25(tracks_fts, 10.0, 5.0, 3.0, 3.0, 1.0, 1.0) AS score
         FROM tracks_fts WHERE tracks_fts MATCH ?1{} ORDER BY score LIMIT {SEARCH_LIMIT}",
        visible("+rowid")
    );
    let mut statement = connection.prepare_cached(&select_chosen(&ranked, "chosen.score"))?;
    for found in statement.query_map([&expression], track)? {
        let found = found?;
        if results.len() < SEARCH_LIMIT && seen.insert(found.id.clone()) {
            results.push(found);
        }
    }
    Ok(results)
}

pub(crate) fn report(connection: &Connection) -> Result<Vec<ScanReportEntry>> {
    let mut statement =
        connection.prepare("SELECT path, reason, at FROM scan_report ORDER BY path")?;
    let rows = statement.query_map([], |row| {
        Ok(ScanReportEntry {
            path: row.get(0)?,
            reason: row.get(1)?,
            at: row.get(2)?,
        })
    })?;
    collect(rows)
}
