//! Event bus from the core to whatever is listening (the Tauri layer).

use serde_json::{Map, Value};
use tokio::sync::broadcast;

#[derive(Debug, Clone, PartialEq)]
pub enum CoreEvent {
    /// Carries every setting, with defaults applied.
    SettingsChanged(Map<String, Value>),
}

impl CoreEvent {
    /// Event name in the IPC contract (SDS §5).
    pub fn name(&self) -> &'static str {
        match self {
            CoreEvent::SettingsChanged(_) => "settings:changed",
        }
    }

    pub fn payload(&self) -> Value {
        match self {
            CoreEvent::SettingsChanged(settings) => Value::Object(settings.clone()),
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
