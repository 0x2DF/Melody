//! Lyrics held in a file's tags: synchronised lyrics (an ID3v2 `SYLT` frame, or
//! LRC text in the lyrics field) and plain lyrics (`USLT` and its equivalents).

use std::io::BufReader;
use std::panic::{AssertUnwindSafe, catch_unwind};

use lofty::config::{ParseOptions, ParsingMode};
use lofty::file::AudioFile;
use lofty::file::{FileType, TaggedFile, TaggedFileExt};
use lofty::id3::v2::{Frame, SyncTextContentType, SynchronizedTextFrame, TimestampFormat};
use lofty::mpeg::MpegFile;
use lofty::probe::Probe;
use lofty::tag::ItemKey;

use super::lrc::{self, Parsed};
use crate::model::LyricLine;
use crate::platform::MediaSource;

const MAX_LINES: usize = 10_000;
const MAX_TEXT: usize = 1_000;

/// What a file holds.
#[derive(Debug, Default)]
pub struct Embedded {
    pub synced: Option<Vec<LyricLine>>,
    /// Lyrics without timing.
    pub text: Option<String>,
}

/// An ID3v2 `SYLT` frame in milliseconds, as lines in time order.
fn sync_frame(frame: &SynchronizedTextFrame<'_>) -> Option<Vec<LyricLine>> {
    let usable = frame.timestamp_format == TimestampFormat::MS
        && matches!(
            frame.content_type,
            SyncTextContentType::Lyrics | SyncTextContentType::Other
        );
    if !usable || frame.content.is_empty() {
        return None;
    }
    let mut lines: Vec<LyricLine> = frame
        .content
        .iter()
        .take(MAX_LINES)
        .map(|(time, text)| LyricLine {
            time_ms: u64::from(*time),
            text: text
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_TEXT)
                .collect::<String>()
                .trim()
                .to_owned(),
        })
        .collect();
    lines.sort_by_key(|line| line.time_ms);
    Some(lines)
}

fn collect(file: &TaggedFile, found: &mut Embedded) {
    for tag in file.tags() {
        for key in [ItemKey::Lyrics, ItemKey::UnsyncLyrics] {
            for text in tag.get_strings(key) {
                match lrc::parse(text) {
                    Parsed::Synced(lines) => {
                        found.synced.get_or_insert(lines);
                    }
                    Parsed::Static(text) if !text.trim().is_empty() => {
                        found.text.get_or_insert(text);
                    }
                    Parsed::Static(_) => {}
                }
            }
        }
    }
}

fn read_file(source: Box<dyn MediaSource>, extension: &str) -> Embedded {
    let mut found = Embedded::default();
    let mut probe = Probe::new(BufReader::new(source));
    if let Some(file_type) = FileType::from_ext(extension) {
        probe = probe.set_file_type(file_type);
    }
    let Ok(probe) = probe.guess_file_type() else {
        return found;
    };
    if probe.file_type() == Some(FileType::Mpeg) {
        let mut reader = probe.into_inner();
        let Ok(file) = MpegFile::read_from(&mut reader, ParseOptions::new()) else {
            return found;
        };
        if let Some(tag) = file.id3v2() {
            // A frame that cannot be read is skipped; the lyrics field may still serve.
            found.synced = tag
                .into_iter()
                .filter_map(|frame| match frame {
                    Frame::Binary(binary) if binary.id().as_str() == "SYLT" => {
                        SynchronizedTextFrame::parse(
                            &binary.data,
                            ParsingMode::BestAttempt,
                            binary.flags(),
                        )
                        .ok()
                    }
                    _ => None,
                })
                .find_map(|frame| sync_frame(&frame));
        }
        collect(&file.into(), &mut found);
    } else if let Ok(file) = probe.read() {
        collect(&file, &mut found);
    }
    found
}

/// Reads the lyrics of an audio file. A file that cannot be read, or makes the
/// parser fail, has none.
pub fn read(source: Box<dyn MediaSource>, extension: &str) -> Embedded {
    catch_unwind(AssertUnwindSafe(|| read_file(source, extension))).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn garbage_has_no_lyrics() {
        for extension in ["mp3", "flac", "m4a", "ogg"] {
            let found = read(Box::new(Cursor::new(vec![9u8; 2048])), extension);
            assert!(
                found.synced.is_none() && found.text.is_none(),
                "{extension}"
            );
        }
    }
}
