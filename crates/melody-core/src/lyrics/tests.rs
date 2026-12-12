//! Lyrics read from real files in a folder.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use lofty::TextEncoding;
use lofty::config::WriteOptions;
use lofty::id3::v2::{
    BinaryFrame, Frame, FrameId, Id3v2Tag, SyncTextContentType, SynchronizedTextFrame,
    TimestampFormat,
};
use lofty::tag::{ItemKey, Tag, TagExt, TagType};

use super::*;
use crate::error::AppError;
use crate::model::LyricLine;
use crate::platform::{FileEntry, FileRef, FileStat, FsEvent, MediaSource, WatchHandle};

struct DiskFs;

impl LibraryFs for DiskFs {
    fn canonical(&self, root: &FolderRef) -> Result<String> {
        Ok(root.0.clone())
    }
    fn walk(&self, _: &FolderRef) -> Result<Box<dyn Iterator<Item = Result<FileEntry>>>> {
        Ok(Box::new(std::iter::empty()))
    }
    fn file(&self, root: &FolderRef, rel_path: &str) -> FileRef {
        FileRef(
            Path::new(&root.0)
                .join(rel_path)
                .to_string_lossy()
                .into_owned(),
        )
    }
    fn open(&self, file: &FileRef) -> Result<Box<dyn MediaSource>> {
        File::open(&file.0)
            .map(|file| Box::new(file) as Box<dyn MediaSource>)
            .map_err(|_| AppError::new("IO_ERROR", "no"))
    }
    fn stat(&self, _: &FileRef) -> Result<FileStat> {
        Ok(FileStat { size: 0, mtime: 0 })
    }
    fn watch(&self, _: &FolderRef, _: Sender<FsEvent>) -> Result<Option<WatchHandle>> {
        Ok(None)
    }
    fn is_reachable(&self, _: &FolderRef) -> bool {
        true
    }
}

/// A silent WAV, with an ID3v2 lyrics field when `lyrics` is given.
fn write_wav(path: &Path, lyrics: Option<&str>) {
    let data = vec![128u8; 8_000];
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data.len() as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8_000u32.to_le_bytes());
    bytes.extend(8_000u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(8u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    std::fs::write(path, bytes).unwrap();
    if let Some(lyrics) = lyrics {
        let mut tag = Tag::new(TagType::Id3v2);
        tag.insert_text(ItemKey::UnsyncLyrics, lyrics.to_owned());
        tag.save_to_path(path, WriteOptions::default()).unwrap();
    }
}

struct Rig {
    dir: tempfile::TempDir,
    reader: LyricsReader,
    _db_dir: tempfile::TempDir,
}

fn rig() -> Rig {
    let (db_dir, db) = crate::db::temporary();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_string_lossy().replace('\\', "/");
    let root_for_sql = root.clone();
    db.write(move |connection| {
        connection.execute(
            "INSERT INTO scan_folders (id, folder_ref, canonical_path, display_name, added_at)
             VALUES ('f', ?1, ?1, 'music', 0)",
            [&root_for_sql],
        )?;
        Ok(())
    })
    .unwrap();
    Rig {
        dir,
        reader: LyricsReader::new(db, Arc::new(DiskFs)),
        _db_dir: db_dir,
    }
}

impl Rig {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Indexes `name`, a file already written, as the track `name`.
    fn index(&self, name: &str) {
        let (rel, id) = (name.to_owned(), name.to_owned());
        self.reader
            .db
            .write(move |connection| {
                connection.execute(
                    "INSERT INTO files (id, folder_id, rel_path, canonical_path, size, mtime, indexed_at)
                     VALUES (?1, 'f', ?2, ?2, 1, 1, 0)",
                    [&id, &rel],
                )?;
                connection.execute(
                    "INSERT INTO tracks (id, file_id, origin, title, artist, listed_artist, album_id,
                         artist_id, title_fold, artist_fold, album_fold, track_key)
                     VALUES (?1, ?1, 'library', 't', 'a', 'a', 'al', 'ar', 't', 'a', '', ?1)",
                    [&id],
                )?;
                Ok(())
            })
            .unwrap();
    }

    fn lyrics(&self, name: &str) -> Lyrics {
        self.reader.get(name).unwrap()
    }
}

fn line(time_ms: u64, text: &str) -> LyricLine {
    LyricLine {
        time_ms,
        text: text.into(),
    }
}

#[test]
fn a_track_without_lyrics_has_none() {
    let rig = rig();
    write_wav(&rig.path("a.wav"), None);
    rig.index("a.wav");
    assert_eq!(rig.lyrics("a.wav"), Lyrics::None);
    assert_eq!(rig.lyrics("unknown"), Lyrics::None);
}

#[test]
fn lrc_in_the_lyrics_field_is_synced_and_plain_text_is_static() {
    let rig = rig();
    write_wav(
        &rig.path("synced.wav"),
        Some("[00:01.00]one\n[00:02.00]two"),
    );
    write_wav(&rig.path("plain.wav"), Some("just words\nmore words"));
    rig.index("synced.wav");
    rig.index("plain.wav");
    assert_eq!(
        rig.lyrics("synced.wav"),
        Lyrics::Synced {
            lines: vec![line(1_000, "one"), line(2_000, "two")],
            source: LyricsSource::Embedded
        }
    );
    assert_eq!(
        rig.lyrics("plain.wav"),
        Lyrics::Static {
            text: "just words\nmore words".into(),
            source: LyricsSource::Embedded
        }
    );
}

#[test]
fn a_sidecar_beats_plain_embedded_lyrics_but_not_synced_ones() {
    let rig = rig();
    write_wav(&rig.path("plain.wav"), Some("embedded words"));
    write_wav(&rig.path("synced.wav"), Some("[00:05.00]embedded"));
    std::fs::write(rig.path("plain.lrc"), "[00:03.00]sidecar").unwrap();
    std::fs::write(rig.path("synced.lrc"), "[00:03.00]sidecar").unwrap();
    rig.index("plain.wav");
    rig.index("synced.wav");

    assert_eq!(
        rig.lyrics("plain.wav"),
        Lyrics::Synced {
            lines: vec![line(3_000, "sidecar")],
            source: LyricsSource::Sidecar
        }
    );
    assert_eq!(
        rig.lyrics("synced.wav"),
        Lyrics::Synced {
            lines: vec![line(5_000, "embedded")],
            source: LyricsSource::Embedded
        }
    );
}

#[test]
fn a_sidecar_alone_serves_and_a_malformed_one_is_shown_as_text() {
    let rig = rig();
    write_wav(&rig.path("a.wav"), None);
    rig.index("a.wav");
    std::fs::write(rig.path("a.lrc"), "\u{feff}[00:75.00]late\n[00:01.00]early").unwrap();
    assert_eq!(
        rig.lyrics("a.wav"),
        Lyrics::Static {
            text: "late\nearly".into(),
            source: LyricsSource::Sidecar
        }
    );
    // An edit shows at once.
    std::fs::write(rig.path("a.lrc"), "[00:01.00]early").unwrap();
    assert!(matches!(rig.lyrics("a.wav"), Lyrics::Synced { .. }));
    // A sidecar with nothing in it counts for nothing.
    std::fs::write(rig.path("a.lrc"), "[ar:Someone]\n\n").unwrap();
    assert_eq!(rig.lyrics("a.wav"), Lyrics::None);
}

/// The MP3 fixture of the audio crate, with a synchronised-lyrics frame.
fn write_mp3_with_sylt(path: &Path, content: Vec<(u32, String)>, format: TimestampFormat) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../melody-audio/fixtures/tone.mp3");
    std::fs::copy(fixture, path).unwrap();
    let frame = SynchronizedTextFrame::new(
        TextEncoding::UTF8,
        *b"eng",
        format,
        SyncTextContentType::Lyrics,
        None,
        content,
    );
    let data = frame.as_bytes(WriteOptions::default()).unwrap();
    let mut tag = Id3v2Tag::new();
    tag.insert(Frame::Binary(BinaryFrame::new(
        FrameId::Valid("SYLT".into()),
        data,
    )));
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

#[test]
fn a_synchronised_lyrics_frame_is_read_from_an_mp3() {
    let rig = rig();
    write_mp3_with_sylt(
        &rig.path("a.mp3"),
        vec![(2_000, "two".into()), (1_000, "one".into())],
        TimestampFormat::MS,
    );
    // Timed in MPEG frames, which cannot be placed without the frame rate.
    write_mp3_with_sylt(
        &rig.path("b.mp3"),
        vec![(10, "ten".into())],
        TimestampFormat::MPEG,
    );
    rig.index("a.mp3");
    rig.index("b.mp3");
    assert_eq!(
        rig.lyrics("a.mp3"),
        Lyrics::Synced {
            lines: vec![line(1_000, "one"), line(2_000, "two")],
            source: LyricsSource::Embedded
        }
    );
    assert_eq!(rig.lyrics("b.mp3"), Lyrics::None);
}

#[test]
fn the_sidecar_is_named_after_the_audio_file() {
    assert_eq!(sidecar_path("a/b/song.mp3"), "a/b/song.lrc");
    assert_eq!(sidecar_path("song.final.flac"), "song.final.lrc");
    assert_eq!(sidecar_path("dir.d/song"), "dir.d/song.lrc");
}
