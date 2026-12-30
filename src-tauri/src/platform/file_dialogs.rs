use std::io::Read;

use async_trait::async_trait;
use melody_core::platform::{FileDialogs, FileFilter, PickedFile};
use melody_core::{AppError, Result};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, FilePath};

pub struct DialogFiles {
    app: AppHandle,
}

impl DialogFiles {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

fn failed() -> AppError {
    AppError::new("PICKER_FAILED", "The file dialog could not be opened.")
}

fn path_of(file: FilePath) -> Result<std::path::PathBuf> {
    file.into_path().map_err(|_| failed())
}

fn read(file: std::fs::File, max_bytes: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    // Reading one byte more than allowed shows the file is too large.
    file.take(max_bytes + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Err(AppError::new("FILE_TOO_LARGE", "That file is too large."));
    }
    Ok(bytes)
}

#[async_trait]
impl FileDialogs for DialogFiles {
    async fn open_file(&self, filter: FileFilter, max_bytes: u64) -> Result<Option<PickedFile>> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.app
            .dialog()
            .file()
            .add_filter(filter.label, filter.extensions)
            .pick_file(move |file| {
                let _ = sender.send(file);
            });
        let Some(file) = receiver.await.map_err(|_| failed())? else {
            return Ok(None);
        };
        let path = path_of(file)?;
        let bytes = read(std::fs::File::open(&path)?, max_bytes)?;
        Ok(Some(PickedFile {
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            dir: path.parent().map(|dir| dir.to_string_lossy().into_owned()),
            bytes,
        }))
    }

    fn open_beside(
        &self,
        file: &PickedFile,
        name: &str,
        max_bytes: u64,
    ) -> Result<Option<Vec<u8>>> {
        let Some(dir) = &file.dir else {
            return Ok(None);
        };
        match std::fs::File::open(std::path::Path::new(dir).join(name)) {
            Ok(file) => read(file, max_bytes).map(Some),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    async fn save_file(
        &self,
        suggested_name: &str,
        filter: FileFilter,
        bytes: Vec<u8>,
    ) -> Result<Option<String>> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.app
            .dialog()
            .file()
            .add_filter(filter.label, filter.extensions)
            .set_file_name(suggested_name)
            .save_file(move |file| {
                let _ = sender.send(file);
            });
        let Some(file) = receiver.await.map_err(|_| failed())? else {
            return Ok(None);
        };
        let path = path_of(file)?;
        std::fs::write(&path, bytes)?;
        Ok(path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned()))
    }
}
