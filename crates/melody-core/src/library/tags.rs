//! Reads one file's tags and properties with `lofty`. Everything read here is
//! untrusted, so values are bounded and a parser panic counts as corruption.

use std::io::{BufReader, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};

use karbon_audio::decoder::{DecoderOptions, open_audio_decoder_from};
use karbon_audio::tags::{
    PictureData, PictureKind, TagKey, Tags as KarbonTags, load_picture, read_tags_from,
};
use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::{AudioFile, FileType, TaggedFile, TaggedFileExt};
use lofty::mp4::{AudioObjectType, Mp4Codec, Mp4File};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use serde_json::{Map, Value};

use crate::formats::{self, Kind, Window};
use crate::platform::MediaSource;

use super::artwork::MAX_BYTES;

pub const UNKNOWN_ARTIST: &str = "Unknown Artist";
pub const UNKNOWN_ALBUM: &str = "Unknown Album";

const MAX_TEXT: usize = 1_000;
const MAX_GENRES: usize = 16;

pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "mp4", "aac", "alac", "ogg", "oga", "opus", "wav", "aif", "aiff", "ape",
    "wma",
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
    /// The audio's codec, as shown to the user.
    pub codec: Option<&'static str>,
    pub bitrate_kbps: Option<u32>,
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

fn mp4_codec(codec: &Mp4Codec) -> &'static str {
    match codec {
        Mp4Codec::ALAC => "ALAC",
        Mp4Codec::MP3 => "MP3",
        Mp4Codec::FLAC => "FLAC",
        _ => "AAC",
    }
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

/// The parsed file and its codec.
fn parse(
    source: &mut dyn MediaSource,
    extension: &str,
    kind: Kind,
) -> Result<(TaggedFile, &'static str), Skip> {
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
            // `lofty` does not name the Dolby codecs.
            let codec = match kind {
                Kind::Dolby { plus: true } => "E-AC-3",
                Kind::Dolby { plus: false } => "AC-3",
                _ => {
                    check_mp4(
                        file.properties().codec(),
                        file.properties().audio_object_type(),
                    )?;
                    file.properties().codec().as_ref().map_or("AAC", mp4_codec)
                }
            };
            Ok((file.into(), codec))
        }
        Some(
            file_type @ (FileType::Mpeg
            | FileType::Flac
            | FileType::Aac
            | FileType::Vorbis
            | FileType::Opus
            | FileType::Wav
            | FileType::Aiff
            | FileType::Ape),
        ) => {
            let codec = match file_type {
                FileType::Flac => "FLAC",
                FileType::Aac => "AAC",
                FileType::Vorbis => "Vorbis",
                FileType::Opus => "Opus",
                // MP3 frames inside a WAVE header.
                FileType::Wav if matches!(kind, Kind::WavedMpeg { .. }) => "MP3",
                FileType::Wav => "WAV",
                FileType::Aiff => "AIFF",
                FileType::Ape => "APE",
                _ => "MP3",
            };
            Ok((read_leniently(probe.into_inner(), file_type)?, codec))
        }
        Some(_) => Err(Skip::Unsupported),
        None => Err(Skip::Corrupt),
    }
}

/// Some playable files carry tags that break the rules, so a file the default
/// parsing mode refuses gets a second, lenient reading.
fn read_leniently(mut reader: impl Read + Seek, file_type: FileType) -> Result<TaggedFile, Skip> {
    for mode in [ParsingMode::BestAttempt, ParsingMode::Relaxed] {
        reader
            .seek(SeekFrom::Start(0))
            .map_err(|_| Skip::Unreadable)?;
        let options = ParseOptions::new().parsing_mode(mode);
        let probe = Probe::new(&mut reader)
            .set_file_type(file_type)
            .options(options);
        if let Ok(file) = probe.read() {
            return Ok(file);
        }
    }
    Err(Skip::Corrupt)
}

/// `file_stem` and `parent_name` are the fallbacks for a missing title and album.
pub fn read(
    mut source: Box<dyn MediaSource>,
    extension: &str,
    file_stem: &str,
    parent_name: Option<&str>,
) -> Result<Tags, Skip> {
    catch_unwind(AssertUnwindSafe(|| {
        let kind = formats::sniff(source.as_mut());
        if kind == Kind::Asf {
            return read_with_karbon(source, file_stem, parent_name);
        }
        if let Kind::TaggedMp4 { start } = kind {
            return read_tagged_mp4(source, start, file_stem, parent_name);
        }
        match parse(source.as_mut(), extension, kind) {
            Ok((file, codec)) => {
                let mut tags = extract(&file, file_stem, parent_name);
                tags.codec = Some(codec);
                tags.bitrate_kbps = bitrate_of(&file);
                Ok(tags)
            }
            // Some `.mp3` files that play are MP4 behind an ID3 tag, or hold
            // junk ahead of the audio. `lofty` refuses those.
            Err(Skip::Corrupt) if extension == "mp3" => {
                source
                    .seek(SeekFrom::Start(0))
                    .map_err(|_| Skip::Unreadable)?;
                read_with_karbon(source, file_stem, parent_name).map_err(|_| Skip::Corrupt)
            }
            Err(skip) => Err(skip),
        }
    }))
    .unwrap_or(Err(Skip::Corrupt))
}

fn bitrate_of(file: &TaggedFile) -> Option<u32> {
    file.properties().audio_bitrate().filter(|kbps| *kbps > 0)
}

/// For what `lofty` does not read, Windows Media Audio above all. A file with
/// no decodable audio is refused.
fn read_with_karbon(
    mut source: Box<dyn MediaSource>,
    file_stem: &str,
    parent_name: Option<&str>,
) -> Result<Tags, Skip> {
    let tags = read_tags_from(&mut source).map_err(|_| Skip::Corrupt)?;
    let picture = picture_of(&mut source, &tags);
    let size = source
        .seek(SeekFrom::End(0))
        .map_err(|_| Skip::Unreadable)?;
    source
        .seek(SeekFrom::Start(0))
        .map_err(|_| Skip::Unreadable)?;
    let codec = match formats::sniff(source.as_mut()) {
        Kind::Asf => "WMA",
        _ => "MP3",
    };
    let decoder = open_audio_decoder_from(Box::new(source), DecoderOptions::default())
        .map_err(|_| Skip::Unsupported)?;
    let duration_ms = decoder.estimated_total_frames().and_then(|frames| {
        frames
            .saturating_mul(1000)
            .checked_div(u64::from(decoder.spec().sample_rate))
    });
    // Nothing here reports a bitrate, so it is what the file averages without
    // its picture. Bits per millisecond are kilobits per second.
    let audio = size.saturating_sub(picture.as_ref().map_or(0, |bytes| bytes.len() as u64));
    let bitrate = duration_ms
        .and_then(|ms| audio.saturating_mul(8).checked_div(ms))
        .and_then(|kbps| u32::try_from(kbps).ok())
        .filter(|kbps| *kbps > 0);
    let mut tags = from_karbon(&tags, picture, duration_ms, file_stem, parent_name);
    tags.codec = Some(codec);
    tags.bitrate_kbps = bitrate;
    Ok(tags)
}

/// MP4 behind ID3v2 tags: `lofty` checks and measures the MP4 itself, and the
/// tags are read from the whole file.
fn read_tagged_mp4(
    mut source: Box<dyn MediaSource>,
    start: u64,
    file_stem: &str,
    parent_name: Option<&str>,
) -> Result<Tags, Skip> {
    let end = source
        .seek(SeekFrom::End(0))
        .map_err(|_| Skip::Unreadable)?;
    let mut mp4 =
        Window::new(&mut source, start, end.saturating_sub(start)).map_err(|_| Skip::Unreadable)?;
    let (file, codec) = parse(&mut mp4, "m4a", Kind::Other)?;
    let duration_ms = file.properties().duration().as_millis() as u64;
    source
        .seek(SeekFrom::Start(0))
        .map_err(|_| Skip::Unreadable)?;
    let tags = read_tags_from(&mut source).map_err(|_| Skip::Corrupt)?;
    let picture = picture_of(&mut source, &tags);
    let mut tags = from_karbon(&tags, picture, Some(duration_ms), file_stem, parent_name);
    tags.codec = Some(codec);
    tags.bitrate_kbps = bitrate_of(&file);
    Ok(tags)
}

fn from_karbon(
    tags: &KarbonTags,
    picture: Option<Vec<u8>>,
    duration_ms: Option<u64>,
    file_stem: &str,
    parent_name: Option<&str>,
) -> Tags {
    let values = |key: TagKey| -> Vec<String> {
        tags.get_all(&key)
            .iter()
            .filter_map(|value| clean(value))
            .collect()
    };
    let value = |key: TagKey| values(key).into_iter().next();
    let artists = values(TagKey::Artist);
    let genres = values(TagKey::Genre)
        .iter()
        .flat_map(|genre| genre.split(';'))
        .filter_map(clean)
        .take(MAX_GENRES)
        .collect();
    let replaygain: Map<String, Value> = [
        ("trackGain", TagKey::ReplayGainTrackGain),
        ("trackPeak", TagKey::ReplayGainTrackPeak),
        ("albumGain", TagKey::ReplayGainAlbumGain),
        ("albumPeak", TagKey::ReplayGainAlbumPeak),
    ]
    .into_iter()
    .filter_map(|(name, key)| Some((name.to_owned(), Value::String(value(key)?))))
    .collect();

    Tags {
        title: value(TagKey::Title)
            .or_else(|| clean(file_stem))
            .unwrap_or_else(|| "Unknown Title".into()),
        artist: if artists.is_empty() {
            UNKNOWN_ARTIST.into()
        } else {
            artists.join("; ")
        },
        album: value(TagKey::Album)
            .or_else(|| parent_name.and_then(clean))
            .unwrap_or_else(|| UNKNOWN_ALBUM.into()),
        album_artist: value(TagKey::AlbumArtist),
        track_no: value(TagKey::TrackNumber).and_then(|v| leading_number(&v)),
        disc_no: value(TagKey::DiscNumber).and_then(|v| leading_number(&v)),
        year: value(TagKey::Date).and_then(|v| leading_number(&v)),
        genres,
        duration_ms: duration_ms.filter(|duration| *duration > 0),
        mbid: value(TagKey::MusicBrainzTrackId)
            .filter(|id| is_mbid(id))
            .map(|id| id.to_lowercase()),
        replaygain_json: (!replaygain.is_empty()).then(|| Value::Object(replaygain).to_string()),
        codec: None,
        bitrate_kbps: None,
        picture,
    }
}

/// The front cover, or else the first picture, if it is not oversized.
fn picture_of(mut source: &mut Box<dyn MediaSource>, tags: &KarbonTags) -> Option<Vec<u8>> {
    let picture = tags
        .pictures
        .iter()
        .min_by_key(|picture| picture.kind != PictureKind::FrontCover)?;
    match &picture.data {
        PictureData::Loaded(data) => Some(data.clone()),
        PictureData::Deferred { len, .. } if *len <= MAX_BYTES as u64 => {
            load_picture(&mut source, picture).ok()
        }
        PictureData::Deferred { .. } => None,
    }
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
        codec: None,
        bitrate_kbps: None,
        picture,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn read_fixture(extension: &str, bytes: &[u8]) -> Tags {
        let source = Box::new(Cursor::new(bytes.to_vec()));
        read(source, extension, "Stem", Some("Folder")).unwrap()
    }

    macro_rules! fixture {
        ($name:literal) => {
            include_bytes!(concat!("../../../melody-audio/fixtures/", $name))
        };
    }

    #[test]
    fn reads_every_added_format() {
        let fixtures: [(&str, &[u8]); 6] = [
            ("ape", fixture!("tone.ape")),
            ("wma", fixture!("tone.wma")),
            ("m4a", fixture!("eac3.m4a")),
            ("mp4", fixture!("video.mp4")),
            ("mp3", fixture!("waved.mp3")),
            ("mp3", fixture!("mp4-behind-id3.mp3")),
        ];
        for (index, (extension, bytes)) in fixtures.into_iter().enumerate() {
            let tags = read_fixture(extension, bytes);
            let duration = tags.duration_ms.unwrap();
            assert!(
                (950..=1_100).contains(&duration),
                "{index} {extension}: {duration}"
            );
        }
    }

    #[test]
    fn names_the_codec_and_bitrate() {
        let fixtures: [(&str, &[u8], &str); 14] = [
            ("aac", fixture!("tone.aac"), "AAC"),
            ("aiff", fixture!("tone.aiff"), "AIFF"),
            ("ape", fixture!("tone.ape"), "APE"),
            ("flac", fixture!("tone.flac"), "FLAC"),
            ("mp3", fixture!("tone.mp3"), "MP3"),
            ("ogg", fixture!("tone.ogg"), "Vorbis"),
            ("opus", fixture!("tone.opus"), "Opus"),
            ("wav", fixture!("tone.wav"), "WAV"),
            ("wma", fixture!("tone.wma"), "WMA"),
            ("m4a", fixture!("aac.m4a"), "AAC"),
            ("m4a", fixture!("alac.m4a"), "ALAC"),
            ("m4a", fixture!("eac3.m4a"), "E-AC-3"),
            ("mp3", fixture!("waved.mp3"), "MP3"),
            ("mp3", fixture!("mp4-behind-id3.mp3"), "AAC"),
        ];
        for (extension, bytes, codec) in fixtures {
            let tags = read_fixture(extension, bytes);
            assert_eq!(tags.codec, Some(codec), "{codec}");
            assert!(tags.bitrate_kbps.is_some(), "{codec}");
        }
    }

    #[test]
    fn reads_tags_lofty_cannot_reach() {
        let wma = read_fixture("wma", fixture!("tone.wma"));
        assert_eq!(
            (wma.title.as_str(), wma.artist.as_str()),
            ("Tone", "Melody")
        );
        assert_eq!(wma.album, "Folder");

        let behind = read_fixture("mp3", fixture!("mp4-behind-id3.mp3"));
        assert_eq!(behind.title, "Tagged");
        assert_eq!(behind.artist, "Melody");
    }

    #[test]
    fn junk_is_still_refused() {
        for extension in ["mp3", "ape", "wma", "m4a"] {
            let source = Box::new(Cursor::new(b"ID3 not audio at all".to_vec()));
            assert!(
                read(source, extension, "Stem", None).is_err(),
                "{extension}"
            );
        }
    }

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
