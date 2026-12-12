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
mod worker;

use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

use melody_core::engine::{EngineEvent, PlaybackEngine, Source};

pub use device::DeviceBackend;
pub use render::{Backend, Controls, Lost, Renderer};

use worker::{Command, Worker};

/// Where the engine reports to. Called on the engine thread.
pub type Listener = Box<dyn Fn(EngineEvent) + Send>;

pub struct Engine {
    commands: Sender<Command>,
    controls: Arc<Controls>,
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
            thread: Some(thread),
        })
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            tracing::error!("the audio thread has stopped");
        }
    }
}

impl PlaybackEngine for Engine {
    fn load(&self, source: Source, start_ms: u64, playing: bool) {
        self.send(Command::Load(source, start_ms, playing));
    }

    fn preload(&self, source: Option<Source>) {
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
