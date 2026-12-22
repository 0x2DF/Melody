//! The Internet Archive preset (SDS §6.3). A search answers with items, each
//! about an album, so the first few are opened to list their tracks.

use std::collections::HashMap;

use reqwest::header::HeaderMap;
use serde_json::Value;
use tokio::task::JoinSet;
use tokio::time::Instant;
use url::Url;

use super::remote::{self, Error, Listing, RemoteTrack};
use crate::net::{self, FetchError, Site};

pub(crate) const BASE: &str = "https://archive.org/";
/// Openly licensed netlabel releases, and concerts whose artists allow taping.
const COLLECTIONS: &[&str] = &["netlabels", "etree"];
pub(crate) const GENRES: &[&str] = &[
    "ambient",
    "blues",
    "classical",
    "electronic",
    "experimental",
    "folk",
    "hip hop",
    "jazz",
    "pop",
    "punk",
    "rock",
];
const MAX_SEARCH_BYTES: usize = 2 * 1024 * 1024;
const MAX_ITEM_BYTES: usize = 8 * 1024 * 1024;
const MAX_WORDS: usize = 16;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Query<'a> {
    Search(&'a str),
    Popular,
    Genre(&'a str),
}

/// How many items to open, and how many tracks to take from each.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    pub items: usize,
    pub per_item: usize,
}

/// Letters and digits only, so nothing typed is read as query syntax.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(MAX_WORDS)
        // Lowercased, so `AND`, `OR` and `NOT` are words.
        .map(str::to_lowercase)
        .collect()
}

fn plain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !name.chars().all(|c| c == '.')
}

/// The collections a preset searches.
pub(crate) fn collections(config: &Value) -> Vec<String> {
    let chosen: Vec<String> = config["collections"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|name| plain(name))
        .map(str::to_owned)
        .collect();
    if chosen.is_empty() {
        COLLECTIONS.iter().map(|&name| name.to_owned()).collect()
    } else {
        chosen
    }
}

async fn json(site: &Site, url: &Url, limit: usize) -> Result<Value, Error> {
    let response = site.get(url, HeaderMap::new()).await?;
    let body = net::read_limited(response, limit).await?;
    serde_json::from_slice(&body)
        .map_err(|_| Error::Invalid("The Internet Archive sent an unreadable answer.".into()))
}

fn join(site: &Site, path: &str) -> Result<Url, Error> {
    site.url
        .join(path)
        .map_err(|_| Error::Invalid("That is not an address.".into()))
}

/// The identifiers of the items that match, best first.
async fn items(
    site: &Site,
    collections: &[String],
    query: Query<'_>,
    rows: usize,
) -> Result<Vec<String>, Error> {
    let within: Vec<String> = collections
        .iter()
        .map(|name| format!("collection:{name}"))
        .collect();
    let mut expression = format!("mediatype:audio AND ({})", within.join(" OR "));
    let order = match query {
        Query::Search(text) => {
            let words = words(text);
            if words.is_empty() {
                return Ok(Vec::new());
            }
            expression.push_str(&format!(" AND ({})", words.join(" AND ")));
            None
        }
        Query::Popular => Some("week desc"),
        Query::Genre(genre) => {
            expression.push_str(&format!(" AND subject:\"{}\"", words(genre).join(" ")));
            Some("downloads desc")
        }
    };
    let mut url = join(site, "advancedsearch.php")?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("q", &expression)
            .append_pair("fl[]", "identifier")
            .append_pair("rows", &rows.to_string())
            .append_pair("output", "json");
        if let Some(order) = order {
            pairs.append_pair("sort[]", order);
        }
    }
    let answer = json(site, &url, MAX_SEARCH_BYTES).await?;
    Ok(answer["response"]["docs"]
        .as_array()
        .ok_or_else(|| Error::Invalid("The Internet Archive could not search.".into()))?
        .iter()
        .filter_map(|doc| doc["identifier"].as_str())
        .filter(|id| plain(id))
        .take(rows)
        .map(str::to_owned)
        .collect())
}

/// Text that may be sent alone or in a list.
fn first(value: &Value) -> Option<String> {
    match value {
        Value::Array(values) => values.iter().find_map(first),
        _ => value.as_str().and_then(remote::text),
    }
}

fn subjects(value: &Value) -> Vec<String> {
    let all: Vec<&str> = match value {
        Value::Array(values) => values.iter().filter_map(Value::as_str).collect(),
        _ => value.as_str().into_iter().collect(),
    };
    remote::genres(all.into_iter().flat_map(|text| text.split(';')))
}

/// Seconds, written as a number or as `h:mm:ss`.
fn length_ms(value: &Value) -> Option<u64> {
    let seconds = value.as_str()?.split(':').try_fold(0.0, |total, part| {
        Some(total * 60.0 + part.trim().parse::<f64>().ok()?)
    })?;
    remote::duration((seconds.is_finite() && seconds > 0.0).then_some((seconds * 1000.0) as u64))
}

/// Which of a recording's files to stream, lowest first. `None` for files that
/// are not audio Melody plays.
fn preference(format: &str) -> Option<u8> {
    let format = format.to_ascii_lowercase();
    Some(match format.as_str() {
        "vbr mp3" => 0,
        "128kbps mp3" => 1,
        "ogg vorbis" => 2,
        _ if format.ends_with("mp3") => 3,
        "flac" => 4,
        "24bit flac" => 5,
        "apple lossless audio" => 6,
        _ => return None,
    })
}

fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn download(site: &Site, item: &str, name: &str) -> Result<Url, Error> {
    let mut url = join(site, "download/")?;
    url.path_segments_mut()
        .map_err(|()| Error::Invalid("That is not an address.".into()))?
        .pop_if_empty()
        .push(item)
        .extend(name.split('/'));
    Ok(url)
}

/// The tracks of one item, one for each recording in it.
fn item_tracks(
    site: &Site,
    item: &str,
    answer: &Value,
    limit: usize,
) -> Result<Vec<RemoteTrack>, Error> {
    let about = &answer["metadata"];
    if first(&about["access-restricted-item"]).as_deref() == Some("true") {
        return Ok(Vec::new());
    }
    // A derivative names the file it was made from.
    let mut recordings: Vec<(&str, Vec<&Value>)> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for file in answer["files"].as_array().into_iter().flatten() {
        let Some(name) = file["name"].as_str() else {
            continue;
        };
        let original = file["original"].as_str().unwrap_or(name);
        let place = *places.entry(stem(original)).or_insert_with(|| {
            recordings.push((original, Vec::new()));
            recordings.len() - 1
        });
        recordings[place].1.push(file);
    }
    let album = first(&about["title"]);
    let creator = first(&about["creator"]);
    let genres = subjects(&about["subject"]);
    let year = first(&about["date"])
        .or_else(|| first(&about["year"]))
        .and_then(|date| date.get(..4).and_then(|year| year.parse().ok()))
        .filter(|year| *year > 0);
    let artwork = join(site, &format!("services/img/{item}"))?;

    let mut tracks = Vec::new();
    for (original, files) in recordings {
        let playable = files
            .iter()
            .filter(|file| first(&file["private"]).as_deref() != Some("true"))
            .filter_map(|file| {
                let name = file["name"].as_str()?;
                Some((preference(file["format"].as_str()?)?, name))
            })
            .min();
        let Some((_, name)) = playable else {
            continue;
        };
        // Tags are often only on one of the files.
        let tag = |key: &str| files.iter().find_map(|file| first(&file[key]));
        let title = tag("title").or_else(|| {
            let path = stem(original);
            remote::text(path.rsplit_once('/').map_or(path, |(_, last)| last))
        });
        let (Some(title), Some(item_id)) = (title, remote::text(&format!("{item}/{original}")))
        else {
            continue;
        };
        let artist = tag("artist")
            .or_else(|| tag("creator"))
            .or_else(|| creator.clone());
        tracks.push(RemoteTrack {
            item_id,
            title,
            artist: remote::artist(artist.as_deref()),
            album: album.clone(),
            album_artist: creator.clone(),
            track_no: tag("track")
                .and_then(|track| remote::number(track.split('/').next()?.trim().parse().ok())),
            year,
            genres: genres.clone(),
            duration_ms: files.iter().find_map(|file| length_ms(&file["length"])),
            stream_url: download(site, item, name)?.into(),
            artwork_url: Some(artwork.to_string()),
            extension: remote::extension(name, None),
            bitrate_kbps: None,
            ..RemoteTrack::default()
        });
    }
    tracks.sort_by(|a, b| {
        let place = |track: &RemoteTrack| track.track_no.unwrap_or(u32::MAX);
        place(a)
            .cmp(&place(b))
            .then_with(|| a.item_id.cmp(&b.item_id))
    });
    tracks.truncate(limit);
    Ok(tracks)
}

/// The tracks of the best matching items. Items that have not answered by
/// `deadline` are left out.
pub(crate) async fn tracks(
    site: &Site,
    collections: &[String],
    query: Query<'_>,
    limits: Limits,
    deadline: Instant,
) -> Result<Listing, Error> {
    let found = tokio::time::timeout_at(deadline, items(site, collections, query, limits.items))
        .await
        .map_err(|_| FetchError::Unreachable)??;
    let mut jobs = JoinSet::new();
    for (place, item) in found.iter().enumerate() {
        let (site, item) = (site.clone(), item.clone());
        jobs.spawn(async move {
            let url = join(&site, &format!("metadata/{item}"))?;
            let answer = json(&site, &url, MAX_ITEM_BYTES).await?;
            let tracks = item_tracks(&site, &item, &answer, limits.per_item)?;
            Ok::<_, Error>((place, tracks))
        });
    }
    let mut opened = Vec::new();
    let mut failure = None;
    while let Ok(Some(done)) = tokio::time::timeout_at(deadline, jobs.join_next()).await {
        match done {
            Ok(Ok(item)) => opened.push(item),
            Ok(Err(error)) => failure = Some(error),
            Err(error) => tracing::error!(%error, "opening an item failed"),
        }
    }
    if opened.is_empty() && !found.is_empty() {
        return Err(failure.unwrap_or_else(|| FetchError::Unreachable.into()));
    }
    opened.sort_by_key(|(place, _)| *place);
    Ok(Listing {
        tracks: opened.into_iter().flat_map(|(_, tracks)| tracks).collect(),
        ..Listing::default()
    })
}
