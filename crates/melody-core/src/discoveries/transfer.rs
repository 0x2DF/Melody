//! Reading Explore Music's list, and Melody's own file of discoveries. Both
//! are untrusted, so every value is bounded and checked.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{MAX_GENRE, MAX_NAME, MAX_NOTE, apply, blank, invalid, line, note, web_link, youtube};
use crate::error::Result;
use crate::model::{AddedVia, Discovery, DiscoveryChange, DiscoveryStatus};
use crate::time::now_ms;

pub const MAX_FILE: u64 = 10 * 1024 * 1024;
/// Where Explore Music keeps ratings and videos, beside the list.
pub const COMPANION_FILE: &str = "player_data.json";
const VERSION: u64 = 1;

/// A song in `music_list.json`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Listed {
    artist: String,
    song: String,
    album: String,
    genre: String,
    disc: String,
    reference: String,
}

/// `player_data.json`, by lowercase `artist|song`.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Companion {
    prefs: HashMap<String, String>,
    videos: HashMap<String, Videos>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Videos {
    chosen: Option<String>,
    results: Vec<Found>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Found {
    id: String,
}

fn cut(text: &str, max: usize) -> String {
    line(text).chars().take(max).collect()
}

fn unreadable() -> crate::error::AppError {
    invalid("That file is not a list of songs Melody can read.")
}

fn without_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
}

/// The songs in a file, and how many have neither artist nor title.
pub fn read(file: &[u8], companion: Option<&[u8]>) -> Result<(Vec<Discovery>, u32)> {
    let data: Value = serde_json::from_slice(without_bom(file)).map_err(|_| unreadable())?;
    let songs: Vec<Option<Discovery>> = match data {
        Value::Array(songs) => {
            let companion = match companion {
                Some(bytes) => serde_json::from_slice(without_bom(bytes)).map_err(|_| {
                    invalid(format!("{COMPANION_FILE}, beside that file, is damaged."))
                })?,
                None => Companion::default(),
            };
            let now = now_ms();
            songs
                .into_iter()
                .enumerate()
                // The list is shown newest first, so this keeps the file's order.
                .map(|(index, song)| listed(song, &companion, now - index as i64))
                .collect::<Result<_>>()?
        }
        Value::Object(mut data) if data.get("melodyDiscoveries") == Some(&json!(VERSION)) => {
            let songs = data.remove("discoveries").ok_or_else(unreadable)?;
            let songs: Vec<Discovery> = serde_json::from_value(songs).map_err(|_| unreadable())?;
            songs.into_iter().map(exported).collect()
        }
        _ => return Err(unreadable()),
    };
    let all = songs.len();
    let named: Vec<Discovery> = songs.into_iter().flatten().collect();
    let unnamed = (all - named.len()) as u32;
    Ok((named, unnamed))
}

fn listed(song: Value, companion: &Companion, created_at: i64) -> Result<Option<Discovery>> {
    let song: Listed = serde_json::from_value(song).map_err(|_| unreadable())?;
    let key = format!("{}|{}", song.artist.trim(), song.song.trim()).to_lowercase();
    let mut discovery = blank(AddedVia::Import, created_at);
    discovery.title = cut(&song.song, MAX_NAME);
    discovery.artist = cut(&song.artist, MAX_NAME);
    if discovery.title.is_empty() && discovery.artist.is_empty() {
        return Ok(None);
    }
    let some = |text: String| (!text.is_empty()).then_some(text);
    discovery.album = some(cut(&song.album, MAX_NAME));
    discovery.genre = some(cut(&song.genre, MAX_GENRE));
    discovery.reference_url = web_link(&song.reference);
    let mut notes = Vec::new();
    if !song.disc.trim().is_empty() {
        notes.push(format!("Disc: {}", song.disc.trim()));
    }
    if discovery.reference_url.is_none() && !song.reference.trim().is_empty() {
        notes.push(format!("Reference: {}", song.reference.trim()));
    }
    discovery.note = some(note(&notes.join("\n")).chars().take(MAX_NOTE).collect());
    match companion.prefs.get(&key).map(String::as_str) {
        Some("fav") => discovery.favorite = true,
        Some("dislike") => discovery.status = DiscoveryStatus::Dismissed,
        _ => {}
    }
    discovery.video_id = companion.videos.get(&key).and_then(|videos| {
        videos
            .chosen
            .iter()
            .chain(videos.results.iter().map(|found| &found.id))
            .find_map(|id| youtube::video_id(id))
    });
    Ok(Some(discovery))
}

/// Checks a song from Melody's file as if it had been typed in. `None` when
/// something in it is not allowed.
fn exported(song: Discovery) -> Option<Discovery> {
    let mut discovery = blank(AddedVia::Import, song.created_at.clamp(0, now_ms()));
    let change = DiscoveryChange {
        title: Some(song.title),
        artist: Some(song.artist),
        album: song.album,
        genre: song.genre,
        reference_url: song.reference_url,
        note: song.note,
        video: song.video_id,
        status: Some(song.status),
        favorite: Some(song.favorite),
    };
    apply(&mut discovery, change).ok()?;
    Some(discovery)
}

pub fn write(discoveries: &[Discovery]) -> Result<Vec<u8>> {
    let file = json!({
        "melodyDiscoveries": VERSION,
        "exportedAt": now_ms(),
        "discoveries": discoveries,
    });
    serde_json::to_vec_pretty(&file).map_err(|error| {
        tracing::error!(%error, "could not write the discoveries");
        crate::error::AppError::new("INTERNAL", "Something went wrong.")
    })
}
