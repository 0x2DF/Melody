use keyring::{Entry, Error};
use melody_core::platform::SecretStore;
use melody_core::{AppError, Result};

const SERVICE: &str = "Melody";

/// The OS credential store.
pub struct KeyringStore;

fn failed(error: Error) -> AppError {
    tracing::error!(%error, "credential store error");
    AppError::new(
        "SECRET_STORE_FAILED",
        "The system credential store is not available.",
    )
}

impl SecretStore for KeyringStore {
    fn get(&self, key: &str) -> Result<Option<String>> {
        match Entry::new(SERVICE, key).map_err(failed)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<()> {
        Entry::new(SERVICE, key)
            .map_err(failed)?
            .set_password(value)
            .map_err(failed)
    }

    fn delete(&self, key: &str) -> Result<()> {
        match Entry::new(SERVICE, key)
            .map_err(failed)?
            .delete_credential()
        {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(failed(error)),
        }
    }
}
