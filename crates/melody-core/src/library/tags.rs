//! Reads one file's tags and properties with `lofty`. Everything read here is
//! untrusted, so values are bounded and a parser panic counts as corruption.

use std::io::BufReader;
use std::panic::{AssertUnwindSafe, catch_unwind};

use lofty::config::ParseOptions;
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::mp4::{AudioObjectType, Mp4Codec, Mp4File};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use serde_json::{Map, Value};

use crate::platform::MediaSource;

pub const UNKNOWN_ARTIST: &str = "Unknown Artist";
pub const UNKNOWN_ALBUM: &str = "Unknown Album";

const MAX_TEXT: usize = 1_000;
const MAX_GENRES: usize = 16;

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "aac", "alac", "ogg", "oga", "opus", "wav", "aif", "aiff",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    Corrupt,
    Unsupported,
    HeAac,
    Unreadable,
}

impl Skip {
    /// As shown in the scan report.
    pub fn reason(self) -> &'static str {
        match self {
            Skip::Corrupt => "The file is damaged or not a supported audio format.",
            Skip::Unsupported => "This audio format is not supported.",
            Skip::HeAac => "HE-AAC audio is not supported.",
            Skip::Unreadable => "The file could not be read.",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genres: Vec<String>,
    pub duration_ms: Option<u64>,
    pub mbid: Option<String>,
    pub replaygain_json: Option<String>,
    pub picture: Option<Vec<u8>>,
}

fn clean(text: &str) -> Option<String> {
    let text: String = text
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// All values of a field from the first tag that has it, primary tag first.
fn values(tags: &[&Tag], key: ItemKey) -> Vec<String> {
    for tag in tags {
        let found: Vec<String> = tag
            .get_strings(key)
            .flat_map(|value| value.split('\0'))
            .filter_map(clean)
            .collect();
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

fn value(tags: &[&Tag], key: ItemKey) -> Option<String> {
    values(tags, key).into_iter().next()
}

/// The leading number of values such as `3/12` or `2009-05-01`.
fn leading_number(text: &str) -> Option<u32> {
    let digits: String = text
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok().filter(|number| *number > 0)
}

fn is_mbid(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(index, c)| match index {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

fn check_mp4(codec: Option<Mp4Codec>, object_type: Option<AudioObjectType>) -> Result<(), Skip> {
    match (codec, object_type) {
        (
            Some(Mp4Codec::AAC),
            Some(AudioObjectType::SpectralBandReplication | AudioObjectType::ParametricStereo),
        ) => Err(Skip::HeAac),
        (Some(_), _) => Ok(()),
        (None, _) => Err(Skip::Unsupported),
    }
}

fn parse(source: Box<dyn MediaSource>, extension: &str) -> Result<TaggedFile, Skip> {
    let mut probe = Probe::new(BufReader::new(source));
    if let Some(file_type) = FileType::from_ext(extension) {
        probe = probe.set_file_type(file_type);
    }
    // The content wins over the extension when it is recognised.
    let probe = probe.guess_file_type().map_err(|_| Skip::Unreadable)?;
    match probe.file_type() {
        // MP4 holds several codecs, so check which one before accepting it.
        Some(FileType::Mp4) => {
            let mut reader = probe.into_inner();
            let file =
                Mp4File::read_from(&mut reader, ParseOptions::new()).map_err(|_| Skip::Corrupt)?;
            check_mp4(
                file.properties().codec(),
                file.properties().audio_object_type(),
            )?;
            Ok(file.into())
        }
        Some(
            FileType::Mpeg
            | FileType::Flac
            | FileType::Aac
            | FileType::Vorbis
            | FileType::Opus
            | FileType::Wav
            | FileType::Aiff,
        ) => probe.read().map_err(|_| Skip::Corrupt),
        Some(_) => Err(Skip::Unsupported),
        None => Err(Skip::Corrupt),
    }
}

/// `file_stem` and `parent_name` are the fallbacks for a missing title and album.
pub fn read(
    source: Box<dyn MediaSource>,
    extension: &str,
    file_stem: &str,
    parent_name: Option<&str>,
) -> Result<Tags, Skip> {
    catch_unwind(AssertUnwindSafe(|| {
        let file = parse(source, extension)?;
        Ok(extract(&file, file_stem, parent_name))
    }))
    .unwrap_or(Err(Skip::Corrupt))
}

fn extract(file: &TaggedFile, file_stem: &str, parent_name: Option<&str>) -> Tags {
    let primary = file.primary_tag();
    let mut tags: Vec<&Tag> = primary.into_iter().collect();
    tags.extend(
        file.tags()
            .iter()
            .filter(|tag| Some(tag.tag_type()) != primary.map(Tag::tag_type)),
    );

    let artists = values(&tags, ItemKey::TrackArtist);
    let genres = values(&tags, ItemKey::Genre)
        .iter()
        .flat_map(|genre| genre.split(';'))
        .filter_map(clean)
        .take(MAX_GENRES)
        .collect();
    let replaygain: Map<String, Value> = [
        ("trackGain", ItemKey::ReplayGainTrackGain),
        ("trackPeak", ItemKey::ReplayGainTrackPeak),
        ("albumGain", ItemKey::ReplayGainAlbumGain),
        ("albumPeak", ItemKey::ReplayGainAlbumPeak),
    ]
    .into_iter()
    .filter_map(|(name, key)| Some((name.to_owned(), Value::String(value(&tags, key)?))))
    .collect();
    let picture = tags
        .iter()
        .flat_map(|tag| tag.pictures())
        .min_by_key(|picture| picture.pic_type() != PictureType::CoverFront)
        .map(|picture| picture.data().to_vec());
    let duration = file.properties().duration().as_millis() as u64;

    Tags {
        title: value(&tags, ItemKey::TrackTitle)
            .or_else(|| clean(file_stem))
            .unwrap_or_else(|| "Unknown Title".into()),
        artist: if artists.is_empty() {
            UNKNOWN_ARTIST.into()
        } else {
            artists.join("; ")
        },
        album: value(&tags, ItemKey::AlbumTitle)
            .or_else(|| parent_name.and_then(clean))
            .unwrap_or_else(|| UNKNOWN_ALBUM.into()),
        album_artist: value(&tags, ItemKey::AlbumArtist),
        track_no: value(&tags, ItemKey::TrackNumber).and_then(|v| leading_number(&v)),
        disc_no: value(&tags, ItemKey::DiscNumber).and_then(|v| leading_number(&v)),
        year: value(&tags, ItemKey::RecordingDate)
            .or_else(|| value(&tags, ItemKey::Year))
            .and_then(|v| leading_number(&v)),
        genres,
        duration_ms: (duration > 0).then_some(duration),
        mbid: value(&tags, ItemKey::MusicBrainzRecordingId)
            .filter(|id| is_mbid(id))
            .map(|id| id.to_lowercase()),
        replaygain_json: (!replaygain.is_empty()).then(|| Value::Object(replaygain).to_string()),
        picture,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn he_aac_and_foreign_codecs_are_refused() {
        use AudioObjectType::*;
        let aac = Some(Mp4Codec::AAC);
        assert_eq!(check_mp4(aac, Some(AacLowComplexity)), Ok(()));
        assert_eq!(
            check_mp4(aac, Some(SpectralBandReplication)),
            Err(Skip::HeAac)
        );
        assert_eq!(check_mp4(aac, Some(ParametricStereo)), Err(Skip::HeAac));
        assert_eq!(check_mp4(Some(Mp4Codec::ALAC), None), Ok(()));
        assert_eq!(check_mp4(None, None), Err(Skip::Unsupported));
    }

    #[test]
    fn garbage_is_corrupt() {
        for extension in AUDIO_EXTENSIONS {
            let source = Box::new(Cursor::new(vec![7u8; 4096]));
            assert!(read(source, extension, "x", None).is_err(), "{extension}");
        }
    }

    #[test]
    fn numbers_and_mbids_are_validated() {
        assert_eq!(leading_number("3/12"), Some(3));
        assert_eq!(leading_number("2009-05-01"), Some(2009));
        assert_eq!(leading_number("0"), None);
        assert!(is_mbid("b1a9c0e9-d987-4042-ae91-78d6a3267d69"));
        assert!(!is_mbid("not-an-id"));
    }
}
