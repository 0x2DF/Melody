//! Monkey's Audio, Windows Media Audio and Dolby Digital (Plus) in MP4,
//! through `karbon-audio`. The file is untrusted and the decoder young, so a
//! panic counts as a damaged file.

use std::io::{self, ErrorKind};
use std::panic::{AssertUnwindSafe, catch_unwind};

use karbon_audio::decoder::{AudioDecoder, DecoderOptions, SampleFormat, open_audio_decoder_from};
use melody_core::platform::MediaSource;

use crate::decode::to_stereo;

pub(crate) struct Extended {
    decoder: Box<dyn AudioDecoder>,
    pub rate: u32,
    pub channels: u16,
    pub duration_ms: Option<u64>,
    frames: Option<u64>,
    samples: Vec<f32>,
}

fn message(error: &io::Error) -> String {
    match error.kind() {
        ErrorKind::Unsupported => "The audio format is not supported.".into(),
        ErrorKind::InvalidData => "The file is damaged.".into(),
        _ => "The file could not be read.".into(),
    }
}

/// Runs a call into the decoder, turning a panic into an error.
fn guarded<T>(call: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    catch_unwind(AssertUnwindSafe(call)).unwrap_or_else(|_| Err(ErrorKind::InvalidData.into()))
}

impl Extended {
    pub fn open(reader: Box<dyn MediaSource>) -> Result<Self, String> {
        let decoder =
            guarded(|| open_audio_decoder_from(Box::new(reader), DecoderOptions::default()))
                .map_err(|error| message(&error))?;
        let rate = decoder.spec().sample_rate;
        if !(1_000..=768_000).contains(&rate) {
            return Err("The audio format is not supported.".into());
        }
        let channels = decoder.spec().channels;
        let frames = decoder.total_frames();
        Ok(Self {
            channels,
            decoder,
            rate,
            duration_ms: frames.map(|frames| frames.saturating_mul(1000) / u64::from(rate)),
            frames,
            samples: Vec::new(),
        })
    }

    pub fn read(&mut self, output: &mut Vec<f32>) -> Result<bool, String> {
        let Self {
            decoder, samples, ..
        } = self;
        let channels = guarded(|| {
            loop {
                let Some(block) = decoder.next_block()? else {
                    return Ok(None);
                };
                let channels = usize::from(block.spec.channels);
                if block.frames == 0 || channels == 0 {
                    continue;
                }
                samples.clear();
                samples.resize(block.frames * channels, 0.0);
                for channel in 0..channels {
                    let into = samples[channel..].iter_mut().step_by(channels);
                    match block.spec.format {
                        SampleFormat::Float => {
                            let plane = block.float_plane(channel).unwrap_or_default();
                            into.zip(plane).for_each(|(to, &from)| *to = from);
                        }
                        SampleFormat::Int { bits } => {
                            let scale = 1.0 / (1_u64 << (bits.clamp(1, 32) - 1)) as f32;
                            let plane = block.int_plane(channel).unwrap_or_default();
                            into.zip(plane)
                                .for_each(|(to, &from)| *to = from as f32 * scale);
                        }
                        SampleFormat::Dsd => return Err(ErrorKind::Unsupported.into()),
                    }
                }
                return Ok(Some(channels));
            }
        });
        match channels {
            Ok(Some(channels)) => {
                to_stereo(samples, channels, output);
                Ok(true)
            }
            Ok(None) => Ok(false),
            // A file cut short ends where its data does.
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
            Err(error) => Err(message(&error)),
        }
    }

    pub fn seek(&mut self, position_ms: u64) -> Result<bool, String> {
        let frame = u128::from(position_ms) * u128::from(self.rate) / 1000;
        let frame = u64::try_from(frame).unwrap_or(u64::MAX);
        if self.frames.is_some_and(|frames| frame >= frames) {
            return Ok(false);
        }
        let decoder = &mut self.decoder;
        match guarded(|| decoder.seek(frame)) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == ErrorKind::UnexpectedEof => Ok(false),
            Err(error) => Err(message(&error)),
        }
    }
}
