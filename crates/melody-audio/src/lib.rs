//! Playback engine (SDS §6.5): decode, apply gain, resample, buffer, output.
//!
//! One dedicated thread reads and decodes into a ring buffer that the device
//! callback drains. Pause and volume reach the callback directly.

mod decode;
mod device;
mod extended;
mod mp4;
mod render;
mod resample;
pub mod spectrogram;
mod worker;

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use melody_core::engine::{EngineEvent, PlaybackEngine, Source, Streamed};

pub use device::DeviceBackend;
pub use render::{Backend, Controls, Lost, Renderer};

use worker::{Command, Worker};

/// Where the engine reports to. Called on the engine thread.
pub type Listener = Box<dyn Fn(EngineEvent) + Send>;

pub struct Engine {
    commands: Sender<Command>,
    controls: Arc<Controls>,
    /// The downloads behind the sources given to the engine, so that a read
    /// waiting on one can be cut short.
    streams: Mutex<Vec<Arc<dyn Streamed>>>,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    pub fn new(backend: impl Backend, listener: Listener) -> std::io::Result<Self> {
        let (commands, received) = channel();
        let controls = Arc::new(Controls::default());
        let shared = controls.clone();
        let thread = std::thread::Builder::new()
            .name("melody-audio".into())
            .spawn(move || Worker::new(Box::new(backend), shared, listener).run(&received))?;
        Ok(Self {
            commands,
            controls,
            streams: Mutex::default(),
            thread: Some(thread),
        })
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            tracing::error!("the audio thread has stopped");
        }
    }
}

impl Engine {
    /// Remembers a source's download; `replacing` gives up every other one.
    fn follow(&self, source: Option<&Source>, replacing: bool) {
        let mut streams = self
            .streams
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if replacing {
            streams.drain(..).for_each(|stream| stream.cancel());
        }
        // Those nothing else holds are over.
        streams.retain(|stream| Arc::strong_count(stream) > 1);
        if let Some(stream) = source.and_then(|source| source.stream.clone()) {
            streams.push(stream);
        }
    }
}

impl PlaybackEngine for Engine {
    fn load(&self, source: Source, start_ms: u64, playing: bool) {
        self.follow(Some(&source), true);
        self.send(Command::Load(source, start_ms, playing));
    }

    fn preload(&self, source: Option<Source>) {
        self.follow(source.as_ref(), false);
        self.send(Command::Preload(source));
    }

    fn play(&self) {
        self.send(Command::Play);
    }

    fn pause(&self) {
        self.controls.set_paused(true);
        self.send(Command::Pause);
    }

    fn seek(&self, position_ms: u64) {
        self.send(Command::Seek(position_ms));
    }

    fn set_volume(&self, volume: f32) {
        // Loudness is heard roughly as the cube root of amplitude.
        self.controls.set_volume(volume.clamp(0.0, 1.0).powi(3));
    }

    fn stop(&self) {
        self.follow(None, true);
        self.controls.set_paused(true);
        self.send(Command::Stop);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.send(Command::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests;
