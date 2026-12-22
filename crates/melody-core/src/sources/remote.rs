//! What a source adapter reports, with everything from outside bounded.

use crate::library::{AUDIO_EXTENSIONS, UNKNOWN_ARTIST};
use crate::net::FetchError;

const MAX_TEXT: usize = 1_000;
const MAX_URL: usize = 4_096;
const MAX_GENRES: usize = 16;
const MAX_DURATION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
pub(crate) const MAX_ITEMS: usize = 200_000;

/// Why a source that answers queries could not be read.
#[derive(Debug, PartialEq)]
pub(crate) enum Error {
    Fetch(FetchError),
    Invalid(String),
}

impl From<FetchError> for Error {
    fn from(error: FetchError) -> Self {
        Error::Fetch(error)
    }
}

/// A track as a source describes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RemoteTrack {
    pub item_id: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genres: Vec<String>,
    pub duration_ms: Option<u64>,
    pub mbid: Option<String>,
    /// Where the audio is, with no credentials in it.
    pub stream_url: String,
    pub artwork_url: Option<String>,
    pub lyrics_url: Option<String>,
    /// A hint for probing the format.
    pub extension: Option<String>,
    pub bitrate_kbps: Option<u32>,
}

/// What a refresh found.
#[derive(Debug, Default)]
pub(crate) struct Listing {
    pub tracks: Vec<RemoteTrack>,
    /// Whether these are all the source has, so anything else is gone.
    pub complete: bool,
    /// The source's own name.
    pub name: Option<String>,
    /// Kept for the next incremental refresh.
    pub token: Option<String>,
    pub problems: Problems,
}

/// Entries that could not be used.
#[derive(Debug, Default)]
pub(crate) struct Problems {
    pub skipped: u32,
    first: Option<String>,
}

impl Problems {
    pub fn skip(&mut self, why: impl Into<String>) {
        self.skipped += 1;
        self.first.get_or_insert_with(|| why.into());
    }

    /// A line for the source's status, when anything was left out.
    pub fn summary(&self) -> Option<String> {
        let first = self.first.as_ref()?;
        Some(match self.skipped {
            1 => format!("1 entry was skipped: {first}."),
            count => format!("{count} entries were skipped. The first: {first}."),
        })
    }
}

/// What to call the audio of a source track, going by its extension. A source
/// names only the container where that holds more than one codec.
pub(crate) fn codec(extension: &str) -> Option<&'static str> {
    Some(match extension {
        "mp3" => "MP3",
        "flac" => "FLAC",
        "alac" => "ALAC",
        "aac" => "AAC",
        "m4a" | "mp4" => "M4A",
        "ogg" | "oga" => "OGG",
        "opus" => "Opus",
        "wav" => "WAV",
        "aif" | "aiff" => "AIFF",
        "ape" => "APE",
        "wma" => "WMA",
        _ => return None,
    })
}

/// Trimmed text without control characters, `None` when nothing is left.
pub(crate) fn text(value: &str) -> Option<String> {
    let text: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

pub(crate) fn url_text(value: &str) -> Option<&str> {
    (!value.is_empty() && value.len() <= MAX_URL).then_some(value)
}

pub(crate) fn number(value: Option<u64>) -> Option<u32> {
    value
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value > 0)
}

pub(crate) fn duration(ms: Option<u64>) -> Option<u64> {
    ms.filter(|ms| (1..=MAX_DURATION_MS).contains(ms))
}

pub(crate) fn mbid(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    let valid = value.len() == 36
        && value.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        });
    valid.then(|| value.to_lowercase())
}

pub(crate) fn genres<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    values
        .into_iter()
        .filter_map(text)
        .take(MAX_GENRES)
        .collect()
}

pub(crate) fn artist(value: Option<&str>) -> String {
    value
        .and_then(text)
        .unwrap_or_else(|| UNKNOWN_ARTIST.to_owned())
}

/// The extension of a path or MIME type, when it is one Melody plays.
pub(crate) fn extension(path: &str, mime: Option<&str>) -> Option<String> {
    let from_path = path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .filter(|extension| AUDIO_EXTENSIONS.contains(&extension.as_str()));
    from_path.or_else(|| {
        let subtype = mime?.split_once('/')?.1.to_ascii_lowercase();
        let extension = match subtype.as_str() {
            "mpeg" | "mp3" => "mp3",
            "flac" | "x-flac" => "flac",
            "mp4" | "x-m4a" | "m4a" => "m4a",
            "aac" => "aac",
            "ogg" => "ogg",
            "opus" => "opus",
            "wav" | "x-wav" => "wav",
            "aiff" | "x-aiff" => "aiff",
            _ => return None,
        };
        Some(extension.to_owned())
    })
}
