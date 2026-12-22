//! Recognising files by their content, so the scanner and the audio engine
//! agree on how each is read (SDS §6.5). The bytes are untrusted, so every
//! size is checked and anything odd is left to the general path.

use std::io::{self, Read, Seek, SeekFrom};

use crate::platform::MediaSource;

const MAX_BOXES: usize = 4_096;
const MAX_ID3_TAGS: usize = 8;
const MAX_CHUNKS: usize = 64;
const ASF_HEADER: [u8; 16] = [
    0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C,
];

/// The files that need more than handing to the general decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    MonkeysAudio,
    /// The container of Windows Media Audio.
    Asf,
    /// Dolby Digital or Dolby Digital Plus in MP4.
    Dolby {
        /// Dolby Digital Plus (E-AC-3) rather than Dolby Digital (AC-3).
        plus: bool,
    },
    /// MP4 behind ID3v2 tags, often named `.mp3`.
    TaggedMp4 {
        start: u64,
    },
    /// MPEG audio frames inside a WAVE header, at this range of the file.
    WavedMpeg {
        start: u64,
        length: u64,
    },
    Other,
}

/// Leaves the source at its start.
pub fn sniff(source: &mut dyn MediaSource) -> Kind {
    let kind = detect(source).unwrap_or(Kind::Other);
    let _ = source.seek(SeekFrom::Start(0));
    kind
}

fn detect(source: &mut dyn MediaSource) -> Option<Kind> {
    let end = source.seek(SeekFrom::End(0)).ok()?;
    let mut file = Boxes(source);
    if file.bytes::<4>(4).as_ref() == Some(b"ftyp") {
        return Some(match dolby(&mut file, end) {
            Some(plus) => Kind::Dolby { plus },
            None => Kind::Other,
        });
    }
    let at = after_id3(&mut file);
    let magic = file.bytes::<4>(at)?;
    if at > 0 && file.bytes::<4>(at + 4).as_ref() == Some(b"ftyp") {
        return Some(Kind::TaggedMp4 { start: at });
    }
    if &magic == b"MAC " || &magic == b"MACF" {
        return Some(Kind::MonkeysAudio);
    }
    if file.bytes::<16>(at) == Some(ASF_HEADER) {
        return Some(Kind::Asf);
    }
    if &magic == b"RIFF" && file.bytes::<4>(at + 8).as_ref() == Some(b"WAVE") {
        return waved_mpeg(&mut file, at + 12, end);
    }
    Some(Kind::Other)
}

/// The first byte after any ID3v2 tags.
fn after_id3(file: &mut Boxes) -> u64 {
    let mut at = 0;
    for _ in 0..MAX_ID3_TAGS {
        let Some(header) = file.bytes::<10>(at) else {
            break;
        };
        if &header[..3] != b"ID3" {
            break;
        }
        let size = header[6..]
            .iter()
            .fold(0, |size, &byte| size << 7 | u64::from(byte & 0x7F));
        let footer = if header[5] & 0x10 != 0 { 10 } else { 0 };
        at += 10 + size + footer;
    }
    at
}

fn waved_mpeg(file: &mut Boxes, mut at: u64, end: u64) -> Option<Kind> {
    let mut mpeg = false;
    for _ in 0..MAX_CHUNKS {
        let name = file.bytes::<4>(at)?;
        let size = u64::from(u32::from_le_bytes(file.bytes(at + 4)?));
        let body = at + 8;
        if &name == b"fmt " {
            // MPEG (0x50) and MPEG Layer III (0x55).
            mpeg = matches!(u16::from_le_bytes(file.bytes(body)?), 0x50 | 0x55);
        } else if &name == b"data" {
            return Some(if mpeg {
                Kind::WavedMpeg {
                    start: body,
                    length: size.min(end.saturating_sub(body)),
                }
            } else {
                Kind::Other
            });
        }
        // Chunks are padded to an even length.
        at = body + size + (size & 1);
    }
    None
}

/// For a Dolby sound track, whether it is Dolby Digital Plus.
fn dolby(file: &mut Boxes, end: u64) -> Option<bool> {
    let moov = file.child(Span { start: 0, end }, b"moov")?;
    for (kind, track) in file.children(moov) {
        if &kind != b"trak" || !file.is_sound(track) {
            continue;
        }
        let list = file.path(track, &[b"mdia", b"minf", b"stbl", b"stsd"])?;
        // The first entry's type, after the version, count and entry size.
        return match file.bytes::<4>(list.start + 12).as_ref() {
            Some(b"ac-3") => Some(false),
            Some(b"ec-3") => Some(true),
            _ => None,
        };
    }
    None
}

/// The contents of one MP4 box.
#[derive(Debug, Clone, Copy)]
pub struct Span {
    pub start: u64,
    pub end: u64,
}

/// Reads the box structure of an MP4 file.
pub struct Boxes<'a>(pub &'a mut dyn MediaSource);

impl Boxes<'_> {
    pub fn bytes<const N: usize>(&mut self, at: u64) -> Option<[u8; N]> {
        let mut buffer = [0; N];
        self.0.seek(SeekFrom::Start(at)).ok()?;
        self.0.read_exact(&mut buffer).ok()?;
        Some(buffer)
    }

    pub fn u32(&mut self, at: u64) -> Option<u32> {
        self.bytes(at).map(u32::from_be_bytes)
    }

    pub fn u64(&mut self, at: u64) -> Option<u64> {
        self.bytes(at).map(u64::from_be_bytes)
    }

    /// The boxes directly inside `parent`, with their types.
    pub fn children(&mut self, parent: Span) -> Vec<([u8; 4], Span)> {
        let mut found = Vec::new();
        let mut at = parent.start;
        while found.len() < MAX_BOXES && parent.end.saturating_sub(at) >= 8 {
            let (Some(size), Some(name)) = (self.u32(at), self.bytes::<4>(at + 4)) else {
                break;
            };
            let (header, size) = match size {
                0 => (8, parent.end - at),
                1 => match self.u64(at + 8) {
                    Some(size) => (16, size),
                    None => break,
                },
                size => (8, u64::from(size)),
            };
            if size < header || size > parent.end - at {
                break;
            }
            found.push((
                name,
                Span {
                    start: at + header,
                    end: at + size,
                },
            ));
            at += size;
        }
        found
    }

    pub fn child(&mut self, parent: Span, name: &[u8; 4]) -> Option<Span> {
        let children = self.children(parent);
        children
            .into_iter()
            .find(|(found, _)| found == name)
            .map(|(_, span)| span)
    }

    pub fn path(&mut self, mut span: Span, names: &[&[u8; 4]]) -> Option<Span> {
        for name in names {
            span = self.child(span, name)?;
        }
        Some(span)
    }

    /// Whether a `trak` box holds audio.
    pub fn is_sound(&mut self, track: Span) -> bool {
        self.path(track, &[b"mdia", b"hdlr"])
            .and_then(|handler| self.bytes::<4>(handler.start + 8))
            .as_ref()
            == Some(b"soun")
    }
}

/// One stretch of a source, read as if it were the whole of it.
pub struct Window<R> {
    inner: R,
    start: u64,
    length: u64,
    position: u64,
}

impl<R: Read + Seek> Window<R> {
    pub fn new(mut inner: R, start: u64, length: u64) -> io::Result<Self> {
        inner.seek(SeekFrom::Start(start))?;
        Ok(Self {
            inner,
            start,
            length,
            position: 0,
        })
    }
}

impl<R: Read> Read for Window<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.length.saturating_sub(self.position);
        let wanted = buffer
            .len()
            .min(usize::try_from(left).unwrap_or(usize::MAX));
        let read = self.inner.read(&mut buffer[..wanted])?;
        self.position += read as u64;
        Ok(read)
    }
}

impl<R: Seek> Seek for Window<R> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let position = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::End(by) => self.length.checked_add_signed(by),
            SeekFrom::Current(by) => self.position.checked_add_signed(by),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        self.inner
            .seek(SeekFrom::Start(self.start.saturating_add(position)))?;
        self.position = position;
        Ok(position)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn kind(bytes: &[u8]) -> Kind {
        sniff(&mut Cursor::new(bytes.to_vec()))
    }

    fn waved(format: u16) -> Vec<u8> {
        let mut bytes = b"ID3\x03\0\0\0\0\0\x02..RIFF\0\0\0\0WAVEfmt \x02\0\0\0".to_vec();
        bytes.extend_from_slice(&format.to_le_bytes());
        bytes.extend_from_slice(b"data\x04\0\0\0abcd");
        bytes
    }

    #[test]
    fn recognises_files_by_content() {
        assert_eq!(kind(b"MAC \x96\x0f\0\0"), Kind::MonkeysAudio);
        assert_eq!(kind(&ASF_HEADER), Kind::Asf);
        assert_eq!(
            kind(&waved(0x55)),
            Kind::WavedMpeg {
                start: 42,
                length: 4
            }
        );
        assert_eq!(
            kind(b"ID3\x03\0\0\0\0\0\x02..\0\0\0\x18ftypdash"),
            Kind::TaggedMp4 { start: 12 }
        );
        // PCM in a WAVE file is left to the general decoder.
        assert_eq!(kind(&waved(1)), Kind::Other);
        assert_eq!(kind(b"fLaC\0\0\0\x22"), Kind::Other);
    }

    #[test]
    fn a_damaged_header_is_left_to_the_general_decoder() {
        let whole = waved(0x55);
        for end in 0..whole.len() - 4 {
            assert_eq!(kind(&whole[..end]), Kind::Other, "{end}");
        }
        assert_eq!(kind(b"ID3\x03\0\0\x7f\x7f\x7f\x7f"), Kind::Other);
    }

    #[test]
    fn a_window_reads_only_its_own_stretch() {
        let source = Box::new(Cursor::new(b"headMIDDLEtail".to_vec()));
        let mut window = Window::new(source, 4, 6).unwrap();
        let mut read = String::new();
        window.read_to_string(&mut read).unwrap();
        assert_eq!(read, "MIDDLE");
        assert_eq!(window.seek(SeekFrom::End(-3)).unwrap(), 3);
        read.clear();
        window.read_to_string(&mut read).unwrap();
        assert_eq!(read, "DLE");
    }
}
