//! Converting stereo frames to the device's sample rate. One instance runs
//! across consecutive sources of the same rate, so their join stays seamless.

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler as _};

const CHUNK: usize = 1024;

pub(crate) struct Resampler {
    pub input_rate: u32,
    output_rate: u32,
    /// Absent when the rates agree and samples pass through untouched.
    fft: Option<Fft<f32>>,
    waiting: Vec<f32>,
    scratch: Vec<f32>,
    /// Leading output frames that are the filter's delay.
    delay: usize,
    frames_in: u64,
    frames_out: u64,
}

impl Resampler {
    pub fn new(input_rate: u32, output_rate: u32) -> Result<Self, String> {
        let fft = (input_rate != output_rate)
            .then(|| {
                Fft::<f32>::new(
                    input_rate as usize,
                    output_rate as usize,
                    CHUNK,
                    2,
                    FixedSync::Input,
                )
            })
            .transpose()
            .map_err(|error| {
                tracing::error!(%error, input_rate, output_rate, "cannot resample");
                "The audio format is not supported.".to_owned()
            })?;
        let delay = fft.as_ref().map_or(0, |fft| fft.output_delay());
        let scratch = vec![0.0; fft.as_ref().map_or(0, |fft| fft.output_frames_max() * 2)];
        Ok(Self {
            input_rate,
            output_rate,
            fft,
            waiting: Vec::new(),
            scratch,
            delay,
            frames_in: 0,
            frames_out: 0,
        })
    }

    /// Appends the converted form of `input` to `output`. Some frames stay
    /// inside until more arrive.
    pub fn push(&mut self, input: &[f32], output: &mut Vec<f32>) {
        if self.fft.is_none() {
            output.extend_from_slice(input);
            return;
        }
        self.frames_in += input.len() as u64 / 2;
        self.waiting.extend_from_slice(input);
        self.process(output, u64::MAX);
    }

    /// Appends what is still inside, ending the stream.
    pub fn flush(&mut self, output: &mut Vec<f32>) {
        if self.fft.is_none() {
            return;
        }
        let expected =
            (self.frames_in * u64::from(self.output_rate)).div_ceil(u64::from(self.input_rate));
        while self.frames_out < expected {
            self.waiting.resize(self.waiting.len() + CHUNK * 2, 0.0);
            self.process(output, expected);
        }
    }

    fn process(&mut self, output: &mut Vec<f32>, limit: u64) {
        let Some(fft) = &mut self.fft else { return };
        let mut used = 0;
        loop {
            let needed = fft.input_frames_next();
            if self.waiting.len() - used < needed * 2 {
                break;
            }
            let capacity = self.scratch.len() / 2;
            let written = {
                let (Ok(input), Ok(mut converted)) = (
                    InterleavedSlice::new(&self.waiting[used..used + needed * 2], 2, needed),
                    InterleavedSlice::new_mut(&mut self.scratch, 2, capacity),
                ) else {
                    break;
                };
                match fft.process_into_buffer(&input, &mut converted, None) {
                    Ok((_, written)) => written,
                    Err(error) => {
                        tracing::error!(%error, "resampling failed");
                        break;
                    }
                }
            };
            used += needed * 2;
            let dropped = self.delay.min(written);
            self.delay -= dropped;
            let kept = ((written - dropped) as u64).min(limit - self.frames_out) as usize;
            output.extend_from_slice(&self.scratch[dropped * 2..(dropped + kept) * 2]);
            self.frames_out += kept as u64;
        }
        self.waiting.drain(..used);
    }
}
