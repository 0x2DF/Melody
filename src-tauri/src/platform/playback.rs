//! OS media controls (SMTC on Windows, through `souvlaki`) and the playback
//! host.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use melody_core::platform::{
    MediaCommand, MediaControls, NowPlaying, PlaybackEngine, PlaybackHost, PlaybackState,
};
use souvlaki::{MediaControlEvent, MediaMetadata, MediaPlayback, PlatformConfig};
use tauri::{AppHandle, Manager};

struct Controls(souvlaki::MediaControls);

// SAFETY: the Windows media transport objects are agile, so they may be used
// from any thread. The mutex keeps that use to one thread at a time.
unsafe impl Send for Controls {}

/// Absent when the system offers no media controls; playback works without.
pub struct SystemMediaControls(Option<Mutex<Controls>>);

fn window_handle(app: &AppHandle) -> Option<*mut std::ffi::c_void> {
    #[cfg(windows)]
    {
        app.get_webview_window("main")?
            .hwnd()
            .ok()
            .map(|hwnd| hwnd.0)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        None
    }
}

impl SystemMediaControls {
    pub fn new(app: &AppHandle) -> Self {
        let controls = souvlaki::MediaControls::new(PlatformConfig {
            dbus_name: "melody",
            display_name: "Melody",
            hwnd: window_handle(app),
        });
        match controls {
            Ok(controls) => Self(Some(Mutex::new(Controls(controls)))),
            Err(error) => {
                tracing::warn!(?error, "no system media controls");
                Self(None)
            }
        }
    }

    fn controls(&self) -> Option<MutexGuard<'_, Controls>> {
        let controls = self.0.as_ref()?;
        Some(
            controls
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

impl MediaControls for SystemMediaControls {
    fn set_metadata(&self, now_playing: &NowPlaying) {
        let Some(mut controls) = self.controls() else {
            return;
        };
        let result = controls.0.set_metadata(MediaMetadata {
            title: Some(&now_playing.title),
            artist: Some(&now_playing.artist),
            album: now_playing.album.as_deref(),
            duration: now_playing.duration_ms.map(Duration::from_millis),
            cover_url: None,
        });
        if let Err(error) = result {
            tracing::warn!(?error, "could not update the media controls");
        }
    }

    fn set_state(&self, state: PlaybackState) {
        let Some(mut controls) = self.controls() else {
            return;
        };
        let result = controls.0.set_playback(match state {
            PlaybackState::Playing => MediaPlayback::Playing { progress: None },
            PlaybackState::Paused => MediaPlayback::Paused { progress: None },
            PlaybackState::Stopped => MediaPlayback::Stopped,
        });
        if let Err(error) = result {
            tracing::warn!(?error, "could not update the media controls");
        }
    }

    fn on_command(&self, handler: Box<dyn Fn(MediaCommand) + Send>) {
        let Some(mut controls) = self.controls() else {
            return;
        };
        let result = controls.0.attach(move |event| {
            let command = match event {
                MediaControlEvent::Play => MediaCommand::Play,
                MediaControlEvent::Pause => MediaCommand::Pause,
                MediaControlEvent::Toggle => MediaCommand::Toggle,
                MediaControlEvent::Next => MediaCommand::Next,
                MediaControlEvent::Previous => MediaCommand::Previous,
                MediaControlEvent::Stop => MediaCommand::Stop,
                _ => return,
            };
            handler(command);
        });
        if let Err(error) = result {
            tracing::warn!(?error, "could not listen to the media controls");
        }
    }
}

/// On desktop the app process is the playback host.
pub struct InProcessHost;

impl PlaybackHost for InProcessHost {
    fn start(&self, _engine: Arc<dyn PlaybackEngine>) {}
    fn stop(&self) {}
}
