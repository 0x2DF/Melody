//! The output side: what the device callback runs, and what a device must offer.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Sender;

use rtrb::Consumer;

/// What the callback obeys immediately, whatever is buffered.
pub struct Controls {
    paused: AtomicBool,
    volume: AtomicU32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            paused: AtomicBool::new(true),
            volume: AtomicU32::new(1.0_f32.to_bits()),
        }
    }
}

impl Controls {
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    pub fn set_volume(&self, gain: f32) {
        self.volume.store(gain.to_bits(), Ordering::Release);
    }

    fn volume(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Acquire))
    }
}

/// Positions in one stream's buffer, in frames since it opened.
#[derive(Default)]
pub struct Counters {
    /// Frames taken from the buffer, heard or discarded.
    pub read: AtomicU64,
    /// Everything before this frame is to be discarded.
    pub flush_to: AtomicU64,
}

/// Fills device buffers from the ring buffer of stereo frames. It takes no
/// locks and does not allocate.
pub struct Renderer {
    samples: Consumer<f32>,
    controls: Arc<Controls>,
    counters: Arc<Counters>,
    channels: usize,
    /// The volume in use, which moves to the requested one without a click.
    volume: f32,
}

impl Renderer {
    pub(crate) fn new(
        samples: Consumer<f32>,
        controls: Arc<Controls>,
        counters: Arc<Counters>,
        channels: u16,
    ) -> Self {
        let volume = controls.volume();
        Self {
            samples,
            controls,
            counters,
            channels: usize::from(channels.max(1)),
            volume,
        }
    }

    /// Frames waiting in the buffer.
    pub fn buffered(&self) -> usize {
        self.samples.slots() / 2
    }

    fn pop_frame(&mut self) -> Option<(f32, f32)> {
        if self.samples.slots() < 2 {
            return None;
        }
        Some((self.samples.pop().ok()?, self.samples.pop().ok()?))
    }

    /// Writes interleaved frames for the device's channel count.
    pub fn fill(&mut self, output: &mut [f32]) {
        let mut read = self.counters.read.load(Ordering::Relaxed);
        let flush_to = self.counters.flush_to.load(Ordering::Acquire);
        while read < flush_to && self.pop_frame().is_some() {
            read += 1;
        }

        output.fill(0.0);
        if !self.controls.is_paused() && read >= flush_to {
            let target = self.controls.volume();
            let frames = output.len() / self.channels;
            let step = (target - self.volume) / frames.max(1) as f32;
            for frame in output.chunks_exact_mut(self.channels) {
                let Some((left, right)) = self.pop_frame() else {
                    break;
                };
                read += 1;
                self.volume += step;
                match frame {
                    [mono] => *mono = (left + right) * 0.5 * self.volume,
                    [first, second, ..] => {
                        *first = left * self.volume;
                        *second = right * self.volume;
                    }
                    [] => {}
                }
            }
            self.volume = target;
        }
        self.counters.read.store(read, Ordering::Release);
    }
}

/// Why a stream stopped working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lost {
    /// The default output moved elsewhere.
    Changed,
    /// The device in use is gone.
    Removed,
}

/// The audio output, normally the system's default device.
pub trait Backend: Send + 'static {
    /// Opens a stream on the default device. `renderer` is called once with the
    /// stream's sample rate and channel count. The stream stops when the
    /// returned value is dropped; `lost` hears if it stops by itself.
    fn open(
        &mut self,
        renderer: &mut dyn FnMut(u32, u16) -> Renderer,
        lost: Sender<Lost>,
    ) -> Result<Box<dyn std::any::Any>, String>;
}
