//! Subsonic and OpenSubsonic servers (SDS §6.3).

use reqwest::header::HeaderMap;
use serde::Deserialize;
use serde_json::Value;
use url::Url;

pub(crate) use super::remote::Error;
use super::remote::{self, Listing, MAX_ITEMS, RemoteTrack};
use crate::net::{self, FetchError, Site};

const MAX_BYTES: usize = 50 * 1024 * 1024;
const PAGE: usize = 500;

/// The server's address as the base its methods hang from.
pub(crate) fn base(url: &Url) -> Url {
    let mut base = url.clone();
    base.set_query(None);
    base.set_fragment(None);
    if !base.path().ends_with('/') {
        let path = format!("{}/", base.path());
        base.set_path(&path);
    }
    base
}

fn method(site: &Site, name: &str, parameters: &[(&str, &str)]) -> Result<Url, Error> {
    let mut url = base(&site.url)
        .join(&format!("rest/{name}"))
        .map_err(|_| Error::Invalid("That is not a server address.".into()))?;
    if !parameters.is_empty() {
        url.query_pairs_mut().extend_pairs(parameters);
    }
    Ok(url)
}

/// The body of a method's answer.
async fn call(site: &Site, name: &str, parameters: &[(&str, &str)]) -> Result<Value, Error> {
    let url = method(site, name, parameters)?;
    let response = site.get(&url, HeaderMap::new()).await?;
    let body = net::read_limited(response, MAX_BYTES).await?;
    let not_subsonic = || Error::Invalid("That address is not a Subsonic server.".into());
    let mut value: Value = serde_json::from_slice(&body).map_err(|_| not_subsonic())?;
    let answer = value
        .get_mut("subsonic-response")
        .map(Value::take)
        .ok_or_else(not_subsonic)?;
    if answer["status"] == "ok" {
        return Ok(answer);
    }
    // Wrong password, or a sign-in the server does not accept or authorise.
    match answer["error"]["code"].as_u64() {
        Some(40..=50) => Err(FetchError::Auth.into()),
        _ => Err(Error::Invalid(
            answer["error"]["message"]
                .as_str()
                .and_then(remote::text)
                .unwrap_or_else(|| "The server reported an error.".into()),
        )),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Song {
    id: String,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    display_album_artist: Option<String>,
    track: Option<u64>,
    disc_number: Option<u64>,
    year: Option<u64>,
    genre: Option<String>,
    /// Seconds.
    duration: Option<u64>,
    music_brainz_id: Option<String>,
    cover_art: Option<String>,
    suffix: Option<String>,
    /// Kilobits per second.
    bit_rate: Option<u32>,
    content_type: Option<String>,
    #[serde(default)]
    is_video: bool,
}

fn add(site: &Site, listing: &mut Listing, value: Value) -> Result<(), Error> {
    let Ok(song) = serde_json::from_value::<Song>(value) else {
        listing
            .problems
            .skip("the server sent a song Melody can't read");
        return Ok(());
    };
    if song.is_video {
        return Ok(());
    }
    if listing.tracks.len() >= MAX_ITEMS {
        return Err(Error::Invalid(format!(
            "The server holds more than {MAX_ITEMS} tracks."
        )));
    }
    let (Some(item_id), Some(title)) = (
        remote::text(&song.id),
        song.title.as_deref().and_then(remote::text),
    ) else {
        listing.problems.skip("a song has no id or title");
        return Ok(());
    };
    let stream = method(site, "stream", &[("id", &item_id), ("format", "raw")])?;
    let artwork = match song.cover_art.as_deref().and_then(remote::text) {
        Some(cover) => Some(method(
            site,
            "getCoverArt",
            &[("id", &cover), ("size", "640")],
        )?),
        None => None,
    };
    let suffix = format!(".{}", song.suffix.unwrap_or_default());
    listing.tracks.push(RemoteTrack {
        artist: remote::artist(song.artist.as_deref()),
        album: song.album.as_deref().and_then(remote::text),
        album_artist: song.display_album_artist.as_deref().and_then(remote::text),
        track_no: remote::number(song.track),
        disc_no: remote::number(song.disc_number),
        year: remote::number(song.year),
        genres: remote::genres(song.genre.as_deref()),
        duration_ms: remote::duration(song.duration.map(|s| s.saturating_mul(1000))),
        mbid: remote::mbid(song.music_brainz_id.as_deref()),
        stream_url: stream.into(),
        artwork_url: artwork.map(String::from),
        lyrics_url: None,
        extension: remote::extension(&suffix, song.content_type.as_deref()),
        bitrate_kbps: song.bit_rate.filter(|kbps| *kbps > 0),
        item_id,
        title,
    });
    Ok(())
}

fn take_array(value: &mut Value) -> Vec<Value> {
    match value.take() {
        Value::Array(items) => items,
        _ => Vec::new(),
    }
}

/// The songs matching `query`, as the server ranks them.
pub(crate) async fn search(site: &Site, query: &str, count: usize) -> Result<Listing, Error> {
    let count = count.to_string();
    let mut answer = call(
        site,
        "search3",
        &[
            ("query", query),
            ("artistCount", "0"),
            ("albumCount", "0"),
            ("songCount", &count),
        ],
    )
    .await?;
    let mut listing = Listing::default();
    for song in take_array(&mut answer["searchResult3"]["song"]) {
        add(site, &mut listing, song)?;
    }
    Ok(listing)
}

/// Every song: paged `search3` with an empty query, or a walk of the artists
/// on a server that returns nothing for it.
pub(crate) async fn everything(site: &Site) -> Result<Listing, Error> {
    call(site, "ping", &[]).await?;
    let mut listing = Listing {
        complete: true,
        ..Listing::default()
    };
    let size = PAGE.to_string();
    let mut offset = 0;
    loop {
        let at = offset.to_string();
        let mut answer = call(
            site,
            "search3",
            &[
                ("query", ""),
                ("artistCount", "0"),
                ("albumCount", "0"),
                ("songCount", &size),
                ("songOffset", &at),
            ],
        )
        .await?;
        let songs = take_array(&mut answer["searchResult3"]["song"]);
        let count = songs.len();
        let first = songs.first().and_then(|song| song["id"].as_str());
        // A server that ignores the offset would otherwise be read forever.
        if offset > 0 && first.is_some_and(|id| listing.tracks.iter().any(|t| t.item_id == id)) {
            break;
        }
        offset += count;
        for song in songs {
            add(site, &mut listing, song)?;
        }
        if count < PAGE {
            break;
        }
    }
    if offset == 0 {
        walk(site, &mut listing).await?;
    }
    // Pages can overlap while the server's library changes.
    listing.tracks.sort_by(|a, b| a.item_id.cmp(&b.item_id));
    listing.tracks.dedup_by(|a, b| a.item_id == b.item_id);
    Ok(listing)
}

async fn album(site: &Site, id: &str, listing: &mut Listing) -> Result<(), Error> {
    let mut answer = call(site, "getAlbum", &[("id", id)]).await?;
    for song in take_array(&mut answer["album"]["song"]) {
        add(site, listing, song)?;
    }
    Ok(())
}

async fn walk(site: &Site, listing: &mut Listing) -> Result<(), Error> {
    let mut answer = call(site, "getArtists", &[]).await?;
    for mut index in take_array(&mut answer["artists"]["index"]) {
        for artist in take_array(&mut index["artist"]) {
            let Some(id) = artist["id"].as_str() else {
                continue;
            };
            let mut detail = call(site, "getArtist", &[("id", id)]).await?;
            for found in take_array(&mut detail["artist"]["album"]) {
                if let Some(id) = found["id"].as_str() {
                    album(site, id, listing).await?;
                }
            }
        }
    }
    Ok(())
}

async fn newest_albums(site: &Site, size: &str) -> Result<Vec<Value>, Error> {
    let mut answer = call(site, "getAlbumList2", &[("type", "newest"), ("size", size)]).await?;
    Ok(take_array(&mut answer["albumList2"]["album"]))
}

/// The albums added since `newest`, the latest creation time seen, and the new
/// latest one.
pub(crate) async fn newer(site: &Site, newest: &str) -> Result<(Listing, String), Error> {
    let mut listing = Listing::default();
    let mut latest = newest.to_owned();
    for found in newest_albums(site, &PAGE.to_string()).await? {
        // ISO 8601 times of one server compare as text.
        let (Some(id), Some(created)) = (found["id"].as_str(), found["created"].as_str()) else {
            continue;
        };
        if created <= newest {
            continue;
        }
        if created > latest.as_str() {
            latest = created.to_owned();
        }
        album(site, id, &mut listing).await?;
    }
    Ok((listing, latest))
}

/// The creation time of the server's newest album, to refresh from.
pub(crate) async fn latest(site: &Site) -> Result<Option<String>, Error> {
    Ok(newest_albums(site, "1")
        .await?
        .first()
        .and_then(|album| album["created"].as_str())
        .map(str::to_owned))
}
