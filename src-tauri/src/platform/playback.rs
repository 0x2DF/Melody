//! Placeholders until the playback engine exists.

use std::sync::Arc;

use melody_core::platform::{
    MediaCommand, MediaControls, NowPlaying, PlaybackEngine, PlaybackHost, PlaybackState,
};

pub struct StubMediaControls;

impl MediaControls for StubMediaControls {
    fn set_metadata(&self, _now_playing: &NowPlaying) {}
    fn set_state(&self, _state: PlaybackState) {}
    fn on_command(&self, _handler: Box<dyn Fn(MediaCommand) + Send>) {}
}

/// On desktop the app process is the playback host.
pub struct InProcessHost;

impl PlaybackHost for InProcessHost {
    fn start(&self, _engine: Arc<dyn PlaybackEngine>) {}
    fn stop(&self) {}
}
