//! Event bus from the core to whatever is listening (the Tauri layer).

use serde_json::{Map, Value, json};
use tokio::sync::broadcast;

use crate::model::{ScanProgress, ScanSummary};

#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
    /// Carries every setting, with defaults applied.
    SettingsChanged(Map<String, Value>),
    ScanProgress(ScanProgress),
    ScanFinished(ScanSummary),
    /// Tracks, albums, artists or folders changed.
    LibraryChanged,
}

impl CoreEvent {
    /// Event name in the IPC contract (SDS §5).
    pub fn name(&self) -> &'static str {
        match self {
            CoreEvent::SettingsChanged(_) => "settings:changed",
            CoreEvent::ScanProgress(_) => "scan:progress",
            CoreEvent::ScanFinished(_) => "scan:finished",
            CoreEvent::LibraryChanged => "library:changed",
        }
    }

    pub fn payload(&self) -> Value {
        match self {
            CoreEvent::SettingsChanged(settings) => Value::Object(settings.clone()),
            CoreEvent::ScanProgress(progress) => json!(progress),
            CoreEvent::ScanFinished(summary) => json!(summary),
            CoreEvent::LibraryChanged => Value::Null,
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
