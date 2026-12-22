//! Desktop implementations of the core's platform traits.

mod app_icon;
mod blur;
mod file_dialogs;
mod file_manager;
mod folder_picker;
mod folders;
mod library_fs;
mod playback;
mod secrets;

pub use blur::set_blur;
pub use folders::{fatal, install_dir, protected_dirs};
pub use library_fs::DesktopFs;

use std::sync::Arc;

use melody_core::platform::Platform;
use tauri::AppHandle;

pub fn desktop(app: AppHandle) -> Platform {
    Platform {
        library_fs: Arc::new(DesktopFs),
        folder_picker: Arc::new(folder_picker::DialogFolderPicker::new(app.clone())),
        file_dialogs: Arc::new(file_dialogs::DialogFiles::new(app.clone())),
        file_manager: Arc::new(file_manager::SystemFileManager),
        secrets: Arc::new(secrets::KeyringStore),
        app_icon: Arc::new(app_icon::WindowIcon::new(app.clone())),
        media_controls: Arc::new(playback::SystemMediaControls::new(&app)),
        playback_host: Arc::new(playback::InProcessHost),
    }
}
