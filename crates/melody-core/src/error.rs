use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

/// The error every core operation and IPC command returns (SDS §11).
/// `message` is shown to the user, so it never carries internal detail.
#[derive(Debug, Clone, PartialEq, Serialize, thiserror::Error, TS)]
#[ts(export)]
#[error("{code}: {message}")]
pub struct AppError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub details: Option<Value>,
    pub retryable: bool,
}

pub type Result<T, E = AppError> = std::result::Result<T, E>;

impl AppError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            details: None,
            retryable: false,
        }
    }

    pub fn with_details(mut self, details: impl Into<Value>) -> Self {
        self.details = Some(details.into());
        self
    }

    pub fn retryable(mut self) -> Self {
        self.retryable = true;
        self
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        tracing::error!(%error, "database error");
        AppError::new("DB_ERROR", "The local database could not be accessed.").retryable()
    }
}

impl From<std::io::Error> for AppError {
    fn from(error: std::io::Error) -> Self {
        tracing::error!(%error, "I/O error");
        AppError::new("IO_ERROR", "A file could not be accessed.").retryable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_to_the_ipc_shape() {
        let json = serde_json::to_value(AppError::new("X", "y").retryable()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "code": "X", "message": "y", "retryable": true })
        );
    }
}
