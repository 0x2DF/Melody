//! A file's spectrogram: how loud each frequency is over time (SDS §6.17).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

use melody_core::platform::MediaSource;
use realfft::RealFftPlanner;

use crate::decode::Decoder;

/// Samples in one transform, under a Hann window.
pub const WINDOW: usize = 2048;
/// Frequencies in each column, from 0 Hz up to half the sample rate.
pub const BINS: usize = WINDOW / 2 + 1;
/// Each transform starts this far after the one before.
const HOP: usize = WINDOW / 2;
/// A file long enough has between this many columns and twice as many.
const COLUMNS: usize = 1_200;
/// The level drawn as silence. Levels are dB of the transform's power over the
/// window length squared, as Spek scales them: a full-scale sine reads -12 dB.
pub const FLOOR_DB: f32 = -120.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Spectrogram {
    pub sample_rate: u32,
    /// The file's channels, which the picture combines.
    pub channels: u16,
    pub duration_ms: u64,
    /// Column after column, each [`BINS`] levels from the lowest frequency up:
    /// 0 is [`FLOOR_DB`] or quieter and 255 is full scale.
    pub levels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stopped {
    Cancelled,
    /// Why the file could not be analysed, for the user.
    Failed(String),
}

/// Columns of summed power. Neighbours are merged whenever there get to be too
/// many, so a file of any length takes the same memory.
struct Columns {
    done: Vec<Vec<f32>>,
    current: Vec<f32>,
    held: usize,
    /// Transforms summed into each column.
    per_column: usize,
}

impl Columns {
    fn new() -> Self {
        Self {
            done: Vec::new(),
            current: vec![0.0; BINS],
            held: 0,
            per_column: 1,
        }
    }

    fn add(&mut self, power: &[f32]) {
        for (sum, value) in self.current.iter_mut().zip(power) {
            *sum += value;
        }
        self.held += 1;
        if self.held < self.per_column {
            return;
        }
        let column = std::mem::replace(&mut self.current, vec![0.0; BINS]);
        self.done.push(column);
        self.held = 0;
        if self.done.len() == COLUMNS * 2 {
            let mut columns = std::mem::take(&mut self.done).into_iter();
            while let (Some(mut first), Some(second)) = (columns.next(), columns.next()) {
                for (sum, value) in first.iter_mut().zip(second) {
                    *sum += value;
                }
                self.done.push(first);
            }
            self.per_column *= 2;
        }
    }

    fn levels(self) -> Vec<u8> {
        let full = self.per_column;
        let last = (self.held > 0).then_some((self.current, self.held));
        self.done
            .into_iter()
            .map(|column| (column, full))
            .chain(last)
            .flat_map(|(column, transforms)| {
                column
                    .into_iter()
                    .map(move |sum| level(sum / transforms as f32))
            })
            .collect()
    }
}

fn level(power: f32) -> u8 {
    let db = 10.0 * power.max(f32::MIN_POSITIVE).log10();
    ((db - FLOOR_DB) / -FLOOR_DB * 255.0)
        .clamp(0.0, 255.0)
        .round() as u8
}

/// Decodes the whole of `reader` and analyses it. `progress` is told how much
/// is done, from 0 to 1, at most once for each hundredth.
pub fn analyse(
    reader: Box<dyn MediaSource>,
    extension: Option<&str>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(f32),
) -> Result<Spectrogram, Stopped> {
    // A parser panic on a damaged file is a failure like any other.
    catch_unwind(AssertUnwindSafe(|| {
        run(reader, extension, cancel, &mut progress)
    }))
    .unwrap_or_else(|_| Err(Stopped::Failed("The file is damaged.".into())))
}

fn run(
    reader: Box<dyn MediaSource>,
    extension: Option<&str>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Spectrogram, Stopped> {
    let mut decoder = Decoder::open(reader, extension).map_err(Stopped::Failed)?;
    // Cut-off peaks would draw streaks the file does not have.
    decoder.clip = false;
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(WINDOW);
    let window: Vec<f32> = (0..WINDOW)
        .map(|index| {
            let turn = std::f32::consts::TAU * index as f32 / WINDOW as f32;
            0.5 - 0.5 * turn.cos()
        })
        .collect();
    let scale = 1.0 / WINDOW as f32;
    let mut input = fft.make_input_vec();
    let mut output = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let mut power = vec![0.0_f32; BINS];
    let mut columns = Columns::new();
    // Interleaved stereo waiting for a whole window.
    let mut samples: Vec<f32> = Vec::new();
    let mut frames = 0_u64;
    let expected = decoder
        .duration_ms
        .map(|ms| ms.saturating_mul(u64::from(decoder.rate)) / 1000);
    let mut reported = 0;

    // Transforms the window at the start of `samples`, averaging the power of
    // the two sides so that nothing out of phase cancels.
    let mut transform = |samples: &[f32], columns: &mut Columns| {
        power.fill(0.0);
        for side in 0..2 {
            for (index, value) in input.iter_mut().enumerate() {
                let sample = samples.get(index * 2 + side).copied().unwrap_or(0.0);
                *value = sample * window[index];
            }
            // The buffers are the sizes the plan made.
            let _ = fft.process_with_scratch(&mut input, &mut output, &mut scratch);
            for (sum, value) in power.iter_mut().zip(&output) {
                *sum += value.norm_sqr() * scale * scale / 2.0;
            }
        }
        columns.add(&power);
    };

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Stopped::Cancelled);
        }
        let before = samples.len();
        if !decoder.read(&mut samples).map_err(Stopped::Failed)? {
            break;
        }
        frames += ((samples.len() - before) / 2) as u64;
        let mut start = 0;
        while samples.len() - start >= WINDOW * 2 {
            transform(&samples[start..start + WINDOW * 2], &mut columns);
            start += HOP * 2;
        }
        samples.drain(..start);
        if let Some(expected) = expected.filter(|expected| *expected > 0) {
            let hundredths = (frames.saturating_mul(100) / expected).min(99);
            if hundredths > reported {
                reported = hundredths;
                progress(hundredths as f32 / 100.0);
            }
        }
    }
    // A file shorter than a window still gets one column.
    if frames > 0 && frames < WINDOW as u64 {
        transform(&samples, &mut columns);
    }
    if frames == 0 {
        return Err(Stopped::Failed("The file holds no audio.".into()));
    }
    Ok(Spectrogram {
        sample_rate: decoder.rate,
        channels: decoder.channels,
        duration_ms: frames.saturating_mul(1000) / u64::from(decoder.rate),
        levels: columns.levels(),
    })
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    /// A mono 16-bit WAV of a sine at `hz` for `frames` at 48 kHz.
    fn sine(hz: f32, amplitude: f32, frames: u32) -> Box<dyn MediaSource> {
        let mut file = Vec::new();
        file.extend_from_slice(b"RIFF");
        file.extend_from_slice(&(36 + frames * 2).to_le_bytes());
        file.extend_from_slice(b"WAVEfmt ");
        file.extend_from_slice(&16_u32.to_le_bytes());
        for value in [1_u16, 1] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        file.extend_from_slice(&48_000_u32.to_le_bytes());
        file.extend_from_slice(&96_000_u32.to_le_bytes());
        for value in [2_u16, 16] {
            file.extend_from_slice(&value.to_le_bytes());
        }
        file.extend_from_slice(b"data");
        file.extend_from_slice(&(frames * 2).to_le_bytes());
        for index in 0..frames {
            let turn = std::f32::consts::TAU * hz * index as f32 / 48_000.0;
            let sample = (turn.sin() * amplitude * 32_767.0) as i16;
            file.extend_from_slice(&sample.to_le_bytes());
        }
        Box::new(Cursor::new(file))
    }

    fn analysed(source: Box<dyn MediaSource>) -> Spectrogram {
        analyse(source, Some("wav"), &AtomicBool::new(false), |_| {}).unwrap()
    }

    #[test]
    fn a_tone_shows_at_its_frequency_and_level() {
        // Bin 128 of 1024 up to 24 kHz.
        let picture = analysed(sine(3_000.0, 0.1, 48_000));

        assert_eq!((picture.sample_rate, picture.channels), (48_000, 1));
        assert_eq!(picture.duration_ms, 1_000);
        let column = &picture.levels[..BINS];
        // A full-scale sine reads -12 dB, and a tenth of it 20 dB less.
        let expected = ((-32.04 - FLOOR_DB) / -FLOOR_DB * 255.0).round() as u8;
        assert!(column[128].abs_diff(expected) <= 1, "{}", column[128]);
        assert_eq!(column.iter().max(), Some(&column[128]));
        assert!(column[600] < 20, "{}", column[600]);
    }

    #[test]
    fn a_long_file_keeps_to_the_same_number_of_columns() {
        let frames = (HOP * COLUMNS * 5) as u32;
        let columns = analysed(sine(1_000.0, 0.5, frames)).levels.len() / BINS;
        assert!((COLUMNS..=COLUMNS * 2).contains(&columns), "{columns}");
    }

    #[test]
    fn a_very_short_file_has_a_column() {
        assert_eq!(analysed(sine(1_000.0, 0.5, 100)).levels.len(), BINS);
    }

    #[test]
    fn it_stops_when_cancelled_and_refuses_junk() {
        let cancelled = AtomicBool::new(true);
        let stopped = analyse(sine(1_000.0, 0.5, 48_000), Some("wav"), &cancelled, |_| {});
        assert_eq!(stopped, Err(Stopped::Cancelled));

        let junk = Box::new(Cursor::new(vec![7_u8; 4096]));
        let stopped = analyse(junk, Some("mp3"), &AtomicBool::new(false), |_| {});
        assert!(matches!(stopped, Err(Stopped::Failed(_))));
    }
}
