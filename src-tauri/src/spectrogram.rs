//! Running one spectrogram analysis at a time, for the dialog that shows it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use melody_audio::spectrogram::{Spectrogram, Stopped, analyse};
use melody_core::events::{CoreEvent, EventBus};
use melody_core::player::Player;
use melody_core::{AppError, Result};

#[derive(Default)]
struct Running {
    request: u32,
    cancel: Arc<AtomicBool>,
}

pub struct Analyses {
    events: EventBus,
    running: Mutex<Running>,
}

impl Analyses {
    pub fn new(events: EventBus) -> Self {
        Self {
            events,
            running: Mutex::default(),
        }
    }

    fn running(&self) -> MutexGuard<'_, Running> {
        self.running
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Takes over from whatever was being analysed, which is cancelled.
    pub fn begin(&self, request: u32) -> Arc<AtomicBool> {
        let mut running = self.running();
        running.cancel.store(true, Ordering::Relaxed);
        running.request = request;
        running.cancel = Arc::default();
        running.cancel.clone()
    }

    pub fn cancel(&self, request: u32) {
        let running = self.running();
        if running.request == request {
            running.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Blocks until the track's file is analysed or the analysis is cancelled.
    pub fn run(&self, player: &Player, track_id: &str, cancel: &AtomicBool) -> Result<Vec<u8>> {
        let (reader, extension) = player.track_audio(track_id)?;
        let progress = |fraction| {
            self.events.emit(CoreEvent::SpectrogramProgress {
                track_id: track_id.to_owned(),
                fraction,
            });
        };
        match analyse(reader, extension.as_deref(), cancel, progress) {
            Ok(picture) => Ok(encode(picture)),
            Err(Stopped::Cancelled) => Err(AppError::new(
                "SPECTROGRAM_CANCELLED",
                "The analysis was stopped.",
            )),
            Err(Stopped::Failed(why)) => Err(AppError::new("SPECTROGRAM_FAILED", why)),
        }
    }
}

/// Sent as bytes, which spares turning megabytes into JSON: the sample rate,
/// channel count and duration in milliseconds as little-endian `u32`s, then the
/// levels.
fn encode(picture: Spectrogram) -> Vec<u8> {
    let duration = u32::try_from(picture.duration_ms).unwrap_or(u32::MAX);
    let mut bytes = Vec::with_capacity(12 + picture.levels.len());
    for value in [picture.sample_rate, u32::from(picture.channels), duration] {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes.extend(picture.levels);
    bytes
}
