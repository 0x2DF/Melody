//! The playback engine as the core drives it (SDS §6.5). The engine receives
//! resolved sources, so it knows nothing about references or the library.

use crate::platform::MediaSource;

/// Audio that is still arriving. The engine decodes from it only when that will
/// not make it wait.
pub trait Streamed: Send + Sync {
    /// Whether enough is here to go on, or nothing more will come.
    fn ready(&self) -> bool;
    /// Makes any read that is waiting give up.
    fn cancel(&self);
}

/// Audio ready to be played.
pub struct Source {
    /// Chosen by the caller, different for every source, and quoted in events.
    pub id: u64,
    pub reader: Box<dyn MediaSource>,
    /// The file extension, as a hint for probing the format.
    pub extension: Option<String>,
    /// A linear factor applied to the samples (ReplayGain).
    pub gain: f32,
    /// Present for a source that is still downloading.
    pub stream: Option<std::sync::Arc<dyn Streamed>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// A loaded source is ready.
    Started { id: u64, duration_ms: Option<u64> },
    /// Where the listener is, about four times a second and after a seek.
    Position {
        id: u64,
        position_ms: u64,
        /// How much of this source has been heard, however it was sought.
        listened_ms: u64,
    },
    /// The source was heard to its end. `next` names the preloaded source that
    /// carried on without a gap.
    Ended {
        id: u64,
        listened_ms: u64,
        next: Option<(u64, Option<u64>)>,
    },
    /// The source cannot be played. Said of a preloaded source, the current
    /// one carries on.
    Failed { id: u64, message: String },
    /// The engine paused by itself: the output device went away.
    Interrupted { message: Option<String> },
}

/// Commands return at once; what follows is reported as [`EngineEvent`]s.
pub trait PlaybackEngine: Send + Sync {
    /// Replaces whatever is playing.
    fn load(&self, source: Source, start_ms: u64, playing: bool);
    /// The source to continue into when the current one ends; `None` discards
    /// an earlier one.
    fn preload(&self, source: Option<Source>);
    fn play(&self);
    fn pause(&self);
    fn seek(&self, position_ms: u64);
    /// From 0 (silent) to 1.
    fn set_volume(&self, volume: f32);
    fn stop(&self);
}
