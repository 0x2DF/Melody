//! The encoder padding an MP4 file records, which the demuxer does not apply:
//! iTunes writes it as an `iTunSMPB` tag, other encoders as an edit list. The
//! file is untrusted, so every size is checked and anything odd means "none".

use std::io::SeekFrom;

use melody_core::formats::{Boxes, Span};
use melody_core::platform::MediaSource;

/// The part of the decoded stream that is the recording, in frames (the
/// audio track's timescale, which for AAC-LC is its sample rate).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Trim {
    pub start: u64,
    pub length: u64,
}

/// No encoder primes with more than this; a larger value is a real cut or junk.
const MAX_PRIMING: u64 = 100_000;

/// The timescale of an `mvhd` or `mdhd` box.
fn timescale(file: &mut Boxes, header: Span) -> Option<u64> {
    let version = file.bytes::<1>(header.start)?[0];
    let offset = if version == 1 { 20 } else { 12 };
    file.u32(header.start + offset)
        .map(u64::from)
        .filter(|scale| *scale > 0)
}

/// ` 00000000 <delay> <padding> <length> …`, all hexadecimal.
fn itunes(file: &mut Boxes, moov: Span) -> Option<Trim> {
    let mut meta = file.path(moov, &[b"udta", b"meta"])?;
    meta.start += 4;
    let list = file.child(meta, b"ilst")?;
    for (kind, entry) in file.children(list) {
        if &kind != b"----" {
            continue;
        }
        let name = file.child(entry, b"name")?;
        if file.bytes::<8>(name.start + 4).as_ref() != Some(b"iTunSMPB") {
            continue;
        }
        let data = file.child(entry, b"data")?;
        let length = data.end.checked_sub(data.start + 8)?.min(256) as usize;
        let mut text = vec![0; length];
        file.0.seek(SeekFrom::Start(data.start + 8)).ok()?;
        file.0.read_exact(&mut text).ok()?;
        let mut fields = std::str::from_utf8(&text)
            .ok()?
            .split_whitespace()
            .map(|field| u64::from_str_radix(field, 16));
        let start = fields.nth(1)?.ok()?;
        let length = fields.nth(1)?.ok()?;
        return Some(Trim { start, length });
    }
    None
}

fn edit_list(file: &mut Boxes, moov: Span) -> Option<Trim> {
    let movie = file.child(moov, b"mvhd")?;
    let movie = timescale(file, movie)?;
    for (kind, track) in file.children(moov) {
        if &kind != b"trak" {
            continue;
        }
        let handler = file.path(track, &[b"mdia", b"hdlr"])?;
        if file.bytes::<4>(handler.start + 8).as_ref() != Some(b"soun") {
            continue;
        }
        let media = file.path(track, &[b"mdia", b"mdhd"])?;
        let media = timescale(file, media)?;
        let list = file.path(track, &[b"edts", b"elst"])?;
        let version = file.bytes::<1>(list.start)?[0];
        let count = file.u32(list.start + 4)?.min(16);
        let size = if version == 1 { 20 } else { 12 };
        let mut edits = Vec::new();
        for index in 0..u64::from(count) {
            let at = list.start + 8 + index * size;
            let (duration, from) = if version == 1 {
                (file.u64(at)?, file.u64(at + 8)? as i64)
            } else {
                (
                    u64::from(file.u32(at)?),
                    i64::from(file.u32(at + 4)? as i32),
                )
            };
            // A negative start is a stretch of silence, not part of the media.
            if from >= 0 {
                edits.push((duration, from as u64));
            }
        }
        // Anything more elaborate than one cut is left alone.
        let [(duration, from)] = edits[..] else {
            return None;
        };
        // The duration is in the movie's timescale.
        let scaled = u128::from(duration) * u128::from(media) + u128::from(movie / 2);
        return Some(Trim {
            start: from,
            length: u64::try_from(scaled / u128::from(movie)).ok()?,
        });
    }
    None
}

/// `None` for anything that is not an MP4 file stating its padding. Leaves the
/// source wherever reading stopped.
pub(crate) fn trim(source: &mut dyn MediaSource) -> Option<Trim> {
    let end = source.seek(SeekFrom::End(0)).ok()?;
    let mut file = Boxes(source);
    if file.bytes::<4>(4).as_ref() != Some(b"ftyp") {
        return None;
    }
    let moov = file.child(Span { start: 0, end }, b"moov")?;
    itunes(&mut file, moov)
        .or_else(|| edit_list(&mut file, moov))
        .filter(|trim| trim.length > 0 && trim.start <= MAX_PRIMING)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    fn atom(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut bytes = (body.len() as u32 + 8).to_be_bytes().to_vec();
        bytes.extend_from_slice(name);
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn reads_the_itunes_padding_tag() {
        let text = b" 00000000 00000840 000001CA 000000000000AC44 00000000";
        let entry = [
            atom(b"mean", b"\0\0\0\0com.apple.iTunes"),
            atom(b"name", b"\0\0\0\0iTunSMPB"),
            atom(
                b"data",
                &[&[0, 0, 0, 1, 0, 0, 0, 0], text.as_slice()].concat(),
            ),
        ]
        .concat();
        let meta = [vec![0; 4], atom(b"ilst", &atom(b"----", &entry))].concat();
        let file = [
            atom(b"ftyp", b"M4A "),
            atom(b"moov", &atom(b"udta", &atom(b"meta", &meta))),
        ]
        .concat();

        let found = trim(&mut Cursor::new(file));
        assert_eq!(
            found,
            Some(Trim {
                start: 2_112,
                length: 44_100
            })
        );
    }

    #[test]
    fn reads_the_edit_list_and_ignores_damage() {
        let file = include_bytes!("../fixtures/aac.m4a");
        let found = trim(&mut Cursor::new(file.to_vec()));
        assert_eq!(
            found,
            Some(Trim {
                start: 1_024,
                length: 44_100
            })
        );

        for end in (0..file.len()).step_by(97) {
            trim(&mut Cursor::new(file[..end].to_vec()));
        }
        let mut huge = atom(b"ftyp", b"M4A ");
        huge.extend_from_slice(&[0, 0, 0, 1, b'm', b'o', b'o', b'v']);
        huge.extend_from_slice(&u64::MAX.to_be_bytes());
        assert_eq!(trim(&mut Cursor::new(huge)), None);
    }
}
