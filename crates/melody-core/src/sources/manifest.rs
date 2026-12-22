//! The Melody manifest, version 1 (SDS §9): reading one from a source.

use std::collections::HashSet;

use reqwest::StatusCode;
use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use super::remote::{self, Listing, MAX_ITEMS, RemoteTrack};
use crate::net::{self, FetchError, Site, check_url};

pub(crate) const VERSION: u32 = 1;
const MAX_PART_BYTES: usize = 50 * 1024 * 1024;
const MAX_PARTS: usize = 64;

/// What makes a later request conditional.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Validators {
    etag: Option<String>,
    last_modified: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Error {
    Fetch(FetchError),
    /// Not a manifest this version reads.
    Invalid(String),
}

impl From<FetchError> for Error {
    fn from(error: FetchError) -> Self {
        Error::Fetch(error)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Root {
    melody_manifest: u32,
    name: Option<String>,
    base_url: Option<String>,
    #[serde(default)]
    parts: Vec<String>,
    #[serde(default)]
    tracks: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct Part {
    tracks: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    url: String,
    title: String,
    artist: String,
    album: Option<String>,
    album_artist: Option<String>,
    track_number: Option<u64>,
    disc_number: Option<u64>,
    year: Option<u64>,
    #[serde(default)]
    genres: Vec<String>,
    duration_ms: Option<u64>,
    mbid: Option<String>,
    artwork: Option<String>,
    lyrics: Option<String>,
    mime: Option<String>,
}

fn validators(response: &reqwest::Response) -> Option<String> {
    let header = |name: HeaderName| {
        response
            .headers()
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let found = Validators {
        etag: header(header::ETAG),
        last_modified: header(header::LAST_MODIFIED),
    };
    (found != Validators::default())
        .then(|| serde_json::to_string(&found).ok())
        .flatten()
}

fn conditions(token: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    let Some(found) = token.and_then(|token| serde_json::from_str::<Validators>(token).ok()) else {
        return headers;
    };
    for (name, value) in [
        (header::IF_NONE_MATCH, found.etag),
        (header::IF_MODIFIED_SINCE, found.last_modified),
    ] {
        if let Some(value) = value.and_then(|value| HeaderValue::from_str(&value).ok()) {
            headers.insert(name, value);
        }
    }
    headers
}

/// The listing, or `None` when the manifest has not changed since `token`.
pub(crate) async fn fetch(site: &Site, token: Option<&str>) -> Result<Option<Listing>, Error> {
    let response = site.get(&site.url, conditions(token)).await?;
    if response.status() == StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    let token = validators(&response);
    let body = net::read_limited(response, MAX_PART_BYTES).await?;
    let root: Root = serde_json::from_slice(&body)
        .map_err(|_| Error::Invalid("That address does not hold a Melody manifest.".into()))?;
    if root.melody_manifest != VERSION {
        return Err(Error::Invalid(
            "The manifest needs a newer version of Melody.".into(),
        ));
    }
    let base = match root.base_url.as_deref() {
        Some(base) => site
            .url
            .join(base)
            .map_err(|_| Error::Invalid("The manifest's base address is not valid.".into()))?,
        None => site.url.clone(),
    };
    if root.parts.len() > MAX_PARTS {
        return Err(Error::Invalid("The manifest has too many parts.".into()));
    }

    let mut reader = Reader {
        base,
        private: site.private,
        ids: HashSet::new(),
        listing: Listing {
            complete: true,
            name: root.name.as_deref().and_then(remote::text),
            token,
            ..Listing::default()
        },
    };
    reader.read(root.tracks)?;
    for part in &root.parts {
        let url = reader
            .resolve(part)
            .ok_or_else(|| Error::Invalid("A part of the manifest is not allowed.".into()))?;
        let response = site.get(&url, HeaderMap::new()).await?;
        let body = net::read_limited(response, MAX_PART_BYTES).await?;
        let part: Part = serde_json::from_slice(&body)
            .map_err(|_| Error::Invalid("A part of the manifest can't be read.".into()))?;
        reader.read(part.tracks)?;
    }
    Ok(Some(reader.listing))
}

struct Reader {
    base: Url,
    private: bool,
    ids: HashSet<String>,
    listing: Listing,
}

impl Reader {
    /// The absolute address a reference names, if the fetch rules allow it.
    fn resolve(&self, reference: &str) -> Option<Url> {
        let url = self.base.join(remote::url_text(reference)?).ok()?;
        check_url(&url, self.private).ok().map(|()| url)
    }

    fn read(&mut self, entries: Vec<Value>) -> Result<(), Error> {
        let seen = self.listing.tracks.len() + self.listing.problems.skipped as usize;
        if seen + entries.len() > MAX_ITEMS {
            return Err(Error::Invalid(format!(
                "The manifest lists more than {MAX_ITEMS} tracks."
            )));
        }
        for value in entries {
            match self.entry(value) {
                Ok(track) => self.listing.tracks.push(track),
                Err(why) => self.listing.problems.skip(why),
            }
        }
        Ok(())
    }

    fn entry(&mut self, value: Value) -> Result<RemoteTrack, String> {
        let entry: Entry = serde_json::from_value(value)
            .map_err(|_| "it lacks a required field or has one of the wrong type".to_owned())?;
        let item_id = remote::text(&entry.id).ok_or("it has no id")?;
        let title = remote::text(&entry.title).ok_or("it has no title")?;
        let url = self
            .resolve(&entry.url)
            .ok_or_else(|| format!("“{title}” has an address that is not allowed"))?;
        if !self.ids.insert(item_id.clone()) {
            return Err(format!("“{title}” repeats another entry's id"));
        }
        let optional = |reference: &Option<String>| {
            reference
                .as_deref()
                .and_then(|reference| self.resolve(reference))
                .map(String::from)
        };
        let extension = remote::extension(url.path(), entry.mime.as_deref());
        Ok(RemoteTrack {
            item_id,
            artist: remote::artist(Some(&entry.artist)),
            album: entry.album.as_deref().and_then(remote::text),
            album_artist: entry.album_artist.as_deref().and_then(remote::text),
            track_no: remote::number(entry.track_number),
            disc_no: remote::number(entry.disc_number),
            year: remote::number(entry.year),
            genres: remote::genres(entry.genres.iter().map(String::as_str)),
            duration_ms: remote::duration(entry.duration_ms),
            mbid: remote::mbid(entry.mbid.as_deref()),
            artwork_url: optional(&entry.artwork),
            lyrics_url: optional(&entry.lyrics),
            stream_url: url.into(),
            extension,
            bitrate_kbps: None,
            title,
        })
    }
}
