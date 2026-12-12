//! The Jamendo preset (SDS §6.3): live search and listings of its catalog.

use reqwest::header::HeaderMap;
use serde_json::Value;

use super::remote::{self, Error, Listing, RemoteTrack};
use crate::net::{self, FetchError, Site};

pub(crate) const BASE: &str = "https://api.jamendo.com/v3.0/";
/// The genres Jamendo features.
pub(crate) const GENRES: &[&str] = &[
    "ambient",
    "blues",
    "chillout",
    "classical",
    "country",
    "electronic",
    "folk",
    "hiphop",
    "house",
    "indie",
    "jazz",
    "latin",
    "metal",
    "pop",
    "punk",
    "reggae",
    "rnb",
    "rock",
    "soundtrack",
    "world",
];
const MAX_BYTES: usize = 5 * 1024 * 1024;
/// Jamendo's error code for a client id it does not accept.
const BAD_CLIENT: u64 = 5;

#[derive(Debug, Clone, Copy)]
pub(crate) enum Query<'a> {
    Search(&'a str),
    Popular,
    Genre(&'a str),
}

/// A number Jamendo may send as one or as text.
fn number(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn text(value: &Value) -> Option<String> {
    value.as_str().and_then(remote::text)
}

fn link(value: &Value) -> Option<&str> {
    value.as_str().and_then(remote::url_text)
}

pub(crate) async fn tracks(
    site: &Site,
    client_id: &str,
    query: Query<'_>,
    limit: usize,
) -> Result<Listing, Error> {
    let mut url = site
        .url
        .join("tracks/")
        .map_err(|_| Error::Invalid("That is not an address.".into()))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("client_id", client_id)
            .append_pair("format", "json")
            .append_pair("limit", &limit.to_string())
            .append_pair("include", "musicinfo")
            .append_pair("audioformat", "mp32")
            .append_pair("imagesize", "600");
        match query {
            Query::Search(words) => pairs.append_pair("search", words),
            Query::Popular => pairs.append_pair("order", "popularity_week"),
            Query::Genre(genre) => pairs
                .append_pair("tags", genre)
                .append_pair("order", "popularity_total"),
        };
    }
    let response = site.get(&url, HeaderMap::new()).await?;
    let body = net::read_limited(response, MAX_BYTES).await?;
    let answer: Value = serde_json::from_slice(&body)
        .map_err(|_| Error::Invalid("Jamendo sent an answer Melody can't read.".into()))?;
    if answer["headers"]["status"] != "success" {
        return Err(match number(&answer["headers"]["code"]) {
            Some(BAD_CLIENT) => FetchError::Auth.into(),
            _ => Error::Invalid("Jamendo could not answer.".into()),
        });
    }
    let mut listing = Listing::default();
    for found in answer["results"]
        .as_array()
        .into_iter()
        .flatten()
        .take(limit)
    {
        let (Some(item_id), Some(title), Some(stream)) = (
            number(&found["id"]).map(|id| id.to_string()),
            text(&found["name"]),
            link(&found["audio"]),
        ) else {
            listing.problems.skip("a track has no id, title or audio");
            continue;
        };
        listing.tracks.push(RemoteTrack {
            item_id,
            title,
            artist: remote::artist(found["artist_name"].as_str()),
            album: text(&found["album_name"]),
            track_no: remote::number(number(&found["position"])),
            year: found["releasedate"]
                .as_str()
                .and_then(|date| date.get(..4))
                .and_then(|year| year.parse().ok())
                .filter(|year| *year > 0),
            genres: remote::genres(
                found["musicinfo"]["tags"]["genres"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            ),
            duration_ms: remote::duration(
                number(&found["duration"]).map(|seconds| seconds.saturating_mul(1000)),
            ),
            stream_url: stream.to_owned(),
            artwork_url: link(&found["album_image"])
                .or_else(|| link(&found["image"]))
                .map(str::to_owned),
            extension: Some("mp3".into()),
            ..RemoteTrack::default()
        });
    }
    Ok(listing)
}
