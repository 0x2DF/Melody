use std::path::Path;

use melody_core::platform::{FileManager, FileRef};
use melody_core::{AppError, Result};

/// The desktop's file manager, such as File Explorer.
pub struct SystemFileManager;

impl FileManager for SystemFileManager {
    fn reveal(&self, file: &FileRef) -> Result<()> {
        tauri_plugin_opener::reveal_item_in_dir(Path::new(&file.0)).map_err(|error| {
            tracing::error!(%error, "could not open the file manager");
            AppError::new(
                "REVEAL_FAILED",
                "The file could not be shown in File Explorer.",
            )
        })
    }
}
