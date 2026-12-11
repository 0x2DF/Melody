use async_trait::async_trait;
use melody_core::platform::{FolderPicker, FolderRef};
use melody_core::{AppError, Result};
use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

pub struct DialogFolderPicker {
    app: AppHandle,
}

impl DialogFolderPicker {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

#[async_trait]
impl FolderPicker for DialogFolderPicker {
    async fn pick_folder(&self) -> Result<Option<FolderRef>> {
        let failed = || AppError::new("PICKER_FAILED", "The folder picker could not be opened.");
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.app.dialog().file().pick_folder(move |folder| {
            let _ = sender.send(folder);
        });
        let Some(folder) = receiver.await.map_err(|_| failed())? else {
            return Ok(None);
        };
        let path = folder.into_path().map_err(|_| failed())?;
        Ok(Some(FolderRef(path.to_string_lossy().into_owned())))
    }
}
