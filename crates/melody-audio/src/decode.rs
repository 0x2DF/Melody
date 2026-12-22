//! Reading one source into stereo samples at its own sample rate.

use std::io::{Read, Seek, SeekFrom};
use std::sync::{LazyLock, Mutex};

use melody_core::formats::{self, Kind, Window};
use melody_core::platform::MediaSource;
use symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

use crate::extended::Extended;
use crate::mp4::{self, Trim};

static CODECS: LazyLock<CodecRegistry> = LazyLock::new(|| {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder::<symphonia_adapter_libopus::OpusDecoder>();
    registry
});

/// Consecutive undecodable packets after which a file counts as broken.
const MAX_BAD_PACKETS: u32 = 64;

/// Symphonia wants a source it can share between threads.
struct Input {
    inner: Mutex<Box<dyn MediaSource>>,
    length: Option<u64>,
}

impl Input {
    fn new(mut inner: Box<dyn MediaSource>) -> std::io::Result<Self> {
        let length = inner.seek(SeekFrom::End(0)).ok();
        inner.seek(SeekFrom::Start(0))?;
        Ok(Self {
            inner: Mutex::new(inner),
            length,
        })
    }

    fn inner(&mut self) -> &mut Box<dyn MediaSource> {
        self.inner
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Read for Input {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.inner().read(buffer)
    }
}

impl Seek for Input {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.inner().seek(to)
    }
}

impl symphonia::core::io::MediaSource for Input {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.length
    }
}

fn message(error: &Error) -> String {
    match error {
        Error::Unsupported(_) => "The audio format is not supported.".into(),
        Error::IoError(_) => "The file could not be read.".into(),
        _ => "The file is damaged.".into(),
    }
}

pub(crate) struct Decoder {
    backend: Backend,
    pub rate: u32,
    /// The file's own channels, however they are mixed for reading.
    pub channels: u16,
    pub duration_ms: Option<u64>,
    /// Whether peaks a downmix pushes past full scale are cut off, as they
    /// must be to be played.
    pub clip: bool,
}

enum Backend {
    Symphonia(Box<Symphonia>),
    /// What Symphonia does not decode.
    Extended(Extended),
}

impl Decoder {
    pub fn open(mut reader: Box<dyn MediaSource>, extension: Option<&str>) -> Result<Self, String> {
        match formats::sniff(reader.as_mut()) {
            Kind::MonkeysAudio | Kind::Asf | Kind::Dolby { .. } => {
                let extended = Extended::open(reader)?;
                Ok(Self {
                    rate: extended.rate,
                    channels: extended.channels,
                    duration_ms: extended.duration_ms,
                    clip: true,
                    backend: Backend::Extended(extended),
                })
            }
            Kind::WavedMpeg { start, length } => {
                Symphonia::open(part(reader, start, length)?, Some("mp3"))
            }
            Kind::TaggedMp4 { start } => {
                Symphonia::open(part(reader, start, u64::MAX)?, Some("m4a"))
            }
            Kind::Other => Symphonia::open(reader, extension),
        }
    }

    /// Appends the next stereo frames to `output`. `false` at the end.
    pub fn read(&mut self, output: &mut Vec<f32>) -> Result<bool, String> {
        let before = output.len();
        let more = match &mut self.backend {
            Backend::Symphonia(symphonia) => symphonia.read(output),
            Backend::Extended(extended) => extended.read(output),
        }?;
        if self.clip && self.channels > 2 {
            for sample in &mut output[before..] {
                *sample = sample.clamp(-1.0, 1.0);
            }
        }
        Ok(more)
    }

    /// Moves so that the next frames read are those at `position_ms`. `false`
    /// when that is at or past the end.
    pub fn seek(&mut self, position_ms: u64) -> Result<bool, String> {
        match &mut self.backend {
            Backend::Symphonia(symphonia) => symphonia.seek(position_ms),
            Backend::Extended(extended) => extended.seek(position_ms),
        }
    }
}

/// The file from `start` on, at most `length` bytes of it.
fn part(
    mut reader: Box<dyn MediaSource>,
    start: u64,
    length: u64,
) -> Result<Box<dyn MediaSource>, String> {
    let read = |_| "The file could not be read.".to_owned();
    let end = reader.seek(SeekFrom::End(0)).map_err(read)?;
    let length = length.min(end.saturating_sub(start));
    Ok(Box::new(Window::new(reader, start, length).map_err(read)?))
}

struct Symphonia {
    format: Box<dyn FormatReader>,
    codec: Box<dyn AudioDecoder>,
    track: u32,
    time_base: Option<TimeBase>,
    rate: u32,
    /// Frames still to drop to land exactly where a seek asked.
    skip: u64,
    /// The encoder padding to leave out.
    trim: Option<Trim>,
    /// Frames left before the end padding.
    remaining: u64,
    samples: Vec<f32>,
}

impl Symphonia {
    fn open(mut reader: Box<dyn MediaSource>, extension: Option<&str>) -> Result<Decoder, String> {
        // Read before the demuxer takes the source over.
        let trim = mp4::trim(reader.as_mut());
        let input = Input::new(reader).map_err(|_| "The file could not be read.".to_owned())?;
        let stream = MediaSourceStream::new(Box::new(input), Default::default());
        let mut hint = Hint::new();
        if let Some(extension) = extension {
            hint.with_extension(extension);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                stream,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|error| message(&error))?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or("The file holds no audio.")?;
        let parameters = track
            .codec_params
            .as_ref()
            .and_then(|parameters| parameters.audio())
            .ok_or("The audio format is not supported.")?;
        let codec = CODECS
            .make_audio_decoder(parameters, &AudioDecoderOptions::default())
            .map_err(|error| message(&error))?;
        let rate = parameters
            .sample_rate
            .filter(|rate| (1_000..=768_000).contains(rate))
            .ok_or("The audio format is not supported.")?;
        let channels = parameters
            .channels
            .as_ref()
            .map_or(2, |channels| channels.count() as u16);
        let (id, time_base) = (track.id, track.time_base);
        // Only where timestamps count frames, as they do for AAC-LC.
        let frames_per_second = time_base
            .filter(|base| base.numer.get() == 1)
            .map(|base| base.denom.get());
        let trim =
            trim.filter(|_| parameters.codec == CODEC_ID_AAC && frames_per_second == Some(rate));
        let duration_ms = trim
            .map(|trim| trim.length)
            .or(track.num_frames)
            .map(|frames| frames.saturating_mul(1000) / u64::from(rate));
        let symphonia = Self {
            format,
            codec,
            track: id,
            time_base,
            rate,
            skip: trim.map_or(0, |trim| trim.start),
            trim,
            remaining: trim.map_or(u64::MAX, |trim| trim.length),
            samples: Vec::new(),
        };
        Ok(Decoder {
            rate,
            channels,
            duration_ms,
            clip: true,
            backend: Backend::Symphonia(Box::new(symphonia)),
        })
    }

    fn read(&mut self, output: &mut Vec<f32>) -> Result<bool, String> {
        let mut bad = 0;
        loop {
            if self.remaining == 0 {
                return Ok(false);
            }
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(false),
                // A file cut short ends where its data does.
                Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(false);
                }
                Err(error) => return Err(message(&error)),
            };
            if packet.track_id != self.track {
                continue;
            }
            let decoded = match self.codec.decode(&packet) {
                Ok(decoded) => decoded,
                Err(Error::DecodeError(_) | Error::IoError(_)) if bad < MAX_BAD_PACKETS => {
                    bad += 1;
                    continue;
                }
                Err(error) => return Err(message(&error)),
            };
            let frames = decoded.frames();
            if frames == 0 {
                continue;
            }
            let channels = decoded.num_planes();
            self.samples.clear();
            decoded.copy_to_vec_interleaved(&mut self.samples);

            let skipped = self.skip.min(frames as u64) as usize;
            self.skip -= skipped as u64;
            if skipped == frames {
                continue;
            }
            let kept = self.remaining.min((frames - skipped) as u64) as usize;
            self.remaining -= kept as u64;
            let samples = &self.samples[skipped * channels..(skipped + kept) * channels];
            to_stereo(samples, channels, output);
            return Ok(true);
        }
    }

    fn seek(&mut self, position_ms: u64) -> Result<bool, String> {
        let track_id = Some(self.track);
        let to = match self.trim {
            // Past the priming, counted in frames so none are lost to rounding.
            Some(trim) => {
                let frame = u128::from(position_ms) * u128::from(self.rate) / 1000;
                let frame = u64::try_from(frame).unwrap_or(u64::MAX);
                if frame >= trim.length {
                    return Ok(false);
                }
                self.remaining = trim.length - frame;
                SeekTo::Timestamp {
                    ts: Timestamp::new((trim.start + frame) as i64),
                    track_id: self.track,
                }
            }
            None => SeekTo::Time {
                time: Time::from_millis(i64::try_from(position_ms).unwrap_or(i64::MAX)),
                track_id,
            },
        };
        let found = match self.format.seek(SeekMode::Accurate, to) {
            Ok(found) => found,
            Err(Error::SeekError(_)) => return Ok(false),
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                return Ok(false);
            }
            Err(error) => return Err(message(&error)),
        };
        self.codec.reset();
        let ahead = (found.required_ts.get() - found.actual_ts.get()).max(0);
        self.skip = match self.time_base {
            Some(base) => {
                let numer = u128::from(base.numer.get()) * u128::from(self.rate);
                (ahead as u128 * numer / u128::from(base.denom.get())) as u64
            }
            None => ahead as u64,
        };
        Ok(true)
    }
}

/// Mono plays on both sides; of surround, the front pair and centre are kept.
pub(crate) fn to_stereo(samples: &[f32], channels: usize, output: &mut Vec<f32>) {
    match channels {
        1 => output.extend(samples.iter().flat_map(|&sample| [sample, sample])),
        2 => output.extend_from_slice(samples),
        _ => {
            for frame in samples.chunks_exact(channels) {
                let centre = frame[2] * std::f32::consts::FRAC_1_SQRT_2;
                output.push(frame[0] + centre);
                output.push(frame[1] + centre);
            }
        }
    }
}
