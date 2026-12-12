//! Desktop implementations of the core's platform traits.

mod file_dialogs;
mod folder_picker;
mod library_fs;
mod playback;
mod secrets;

pub use library_fs::DesktopFs;

use std::sync::Arc;

use melody_core::platform::Platform;
use tauri::AppHandle;

pub fn desktop(app: AppHandle) -> Platform {
    Platform {
        library_fs: Arc::new(DesktopFs),
        folder_picker: Arc::new(folder_picker::DialogFolderPicker::new(app.clone())),
        file_dialogs: Arc::new(file_dialogs::DialogFiles::new(app.clone())),
        secrets: Arc::new(secrets::KeyringStore),
        media_controls: Arc::new(playback::SystemMediaControls::new(&app)),
        playback_host: Arc::new(playback::InProcessHost),
    }
}
