//! Event bus from the core to whatever is listening (the Tauri layer).

use serde_json::{Map, Value, json};
use tokio::sync::broadcast;

use crate::error::AppError;
use crate::model::{
    AuthState, ManifestProgress, PlayerPosition, PlayerState, QueueItem, RemoteResults,
    ScanProgress, ScanSummary,
};

#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
    /// Carries every setting, with defaults applied.
    SettingsChanged(Map<String, Value>),
    ScanProgress(ScanProgress),
    ScanFinished(ScanSummary),
    /// Tracks, albums, artists or folders changed.
    LibraryChanged,
    PlayerState(Box<PlayerState>),
    PlayerPosition(PlayerPosition),
    /// A different queue entry became current, or none is.
    TrackChanged(Option<Box<QueueItem>>),
    /// Something the listener should be told, such as a skipped track.
    PlayerError(AppError),
    QueueChanged,
    /// A playlist was created, changed or deleted, or what its entries resolve
    /// to may have changed.
    PlaylistsChanged,
    /// A play was recorded, which the recent plays and 100 Most Played follow.
    HistoryChanged,
    /// The session, the tier or a feature gate changed.
    AuthChanged(Box<AuthState>),
    /// A sign-in link could not be used.
    AuthError(AppError),
    /// A source was added, changed or removed, or its status did.
    SourcesChanged,
    /// What is cached or pinned changed.
    CacheChanged,
    /// Something pinned could not be kept.
    CacheError(AppError),
    ManifestProgress(ManifestProgress),
    /// One source's answer to the search under way.
    RemoteResults(Box<RemoteResults>),
    /// Something the Explore view shows has been completed, such as covers.
    ExploreChanged,
    /// The list of discoveries changed, here or on the backend.
    DiscoveriesChanged,
    /// How much of a track's spectrogram has been analysed, from 0 to 1.
    SpectrogramProgress {
        track_id: String,
        fraction: f32,
    },
}

impl CoreEvent {
    /// Event name in the IPC contract (SDS §5).
    pub fn name(&self) -> &'static str {
        match self {
            CoreEvent::SettingsChanged(_) => "settings:changed",
            CoreEvent::ScanProgress(_) => "scan:progress",
            CoreEvent::ScanFinished(_) => "scan:finished",
            CoreEvent::LibraryChanged => "library:changed",
            CoreEvent::PlayerState(_) => "player:state",
            CoreEvent::PlayerPosition(_) => "player:position",
            CoreEvent::TrackChanged(_) => "player:track_changed",
            CoreEvent::PlayerError(_) => "player:error",
            CoreEvent::QueueChanged => "queue:changed",
            CoreEvent::PlaylistsChanged => "playlists:changed",
            CoreEvent::HistoryChanged => "history:changed",
            CoreEvent::AuthChanged(_) => "auth:changed",
            CoreEvent::AuthError(_) => "auth:error",
            CoreEvent::SourcesChanged => "sources:status",
            CoreEvent::CacheChanged => "cache:changed",
            CoreEvent::CacheError(_) => "cache:error",
            CoreEvent::ManifestProgress(_) => "manifest:progress",
            CoreEvent::RemoteResults(_) => "search:remote_results",
            CoreEvent::ExploreChanged => "explore:changed",
            CoreEvent::DiscoveriesChanged => "discoveries:changed",
            CoreEvent::SpectrogramProgress { .. } => "spectrogram:progress",
        }
    }

    pub fn payload(&self) -> Value {
        match self {
            CoreEvent::SettingsChanged(settings) => Value::Object(settings.clone()),
            CoreEvent::ScanProgress(progress) => json!(progress),
            CoreEvent::ScanFinished(summary) => json!(summary),
            CoreEvent::LibraryChanged
            | CoreEvent::QueueChanged
            | CoreEvent::PlaylistsChanged
            | CoreEvent::HistoryChanged
            | CoreEvent::SourcesChanged
            | CoreEvent::CacheChanged
            | CoreEvent::ExploreChanged
            | CoreEvent::DiscoveriesChanged => Value::Null,
            CoreEvent::RemoteResults(results) => json!(results),
            CoreEvent::ManifestProgress(progress) => json!(progress),
            CoreEvent::PlayerState(state) => json!(state),
            CoreEvent::PlayerPosition(position) => json!(position),
            CoreEvent::TrackChanged(item) => json!(item),
            CoreEvent::PlayerError(error)
            | CoreEvent::AuthError(error)
            | CoreEvent::CacheError(error) => json!(error),
            CoreEvent::AuthChanged(state) => json!(state),
            CoreEvent::SpectrogramProgress { track_id, fraction } => {
                json!({ "trackId": track_id, "fraction": fraction })
            }
        }
    }
}

#[derive(Clone)]
pub struct EventBus {
    sender: broadcast::Sender<CoreEvent>,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(256);
        Self { sender }
    }

    pub fn emit(&self, event: CoreEvent) {
        // An error only means nobody is listening, which is fine.
        let _ = self.sender.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.sender.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}
