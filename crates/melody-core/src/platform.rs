//! Interfaces the platform provides (SDS §3). Desktop implementations live in
//! the app crate.

use std::io::{Read, Seek};
use std::sync::Arc;
use std::sync::mpsc::Sender;

use async_trait::async_trait;

pub use crate::engine::PlaybackEngine;
use crate::error::Result;

/// A user-granted folder: an absolute path on desktop, a tree URI on Android.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FolderRef(pub String);

/// A file under a folder: an absolute path on desktop, a document URI on Android.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileRef(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStat {
    pub size: u64,
    /// Milliseconds since the Unix epoch.
    pub mtime: i64,
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub file: FileRef,
    /// Path relative to the walked folder, separated by `/`.
    pub rel_path: String,
    pub stat: FileStat,
}

/// Something under a watched folder changed.
#[derive(Debug, Clone)]
pub struct FsEvent {
    pub file: FileRef,
}

/// A seekable reader over a file's bytes.
pub trait MediaSource: Read + Seek + Send {}

impl<T: Read + Seek + Send> MediaSource for T {}

/// Watching stops when this is dropped.
pub type WatchHandle = Box<dyn Send>;

/// The icon the running app shows for itself.
pub trait AppIcon: Send + Sync {
    /// `skin` is one of [`crate::settings::SKINS`].
    fn show(&self, skin: &str) -> Result<()>;
}

pub trait LibraryFs: Send + Sync {
    /// The folder's identity, separated by `/` with none trailing, with links
    /// resolved. A file's identity is this plus its relative path, so a folder
    /// nested in another yields the same identity for the same file.
    fn canonical(&self, root: &FolderRef) -> Result<String>;
    /// Every file under `root`. Entries that cannot be read are returned as
    /// errors whose `details` is their relative path.
    fn walk(&self, root: &FolderRef) -> Result<Box<dyn Iterator<Item = Result<FileEntry>>>>;
    /// The file at `rel_path` (separated by `/`) below `root`.
    fn file(&self, root: &FolderRef, rel_path: &str) -> FileRef;
    fn open(&self, file: &FileRef) -> Result<Box<dyn MediaSource>>;
    fn stat(&self, file: &FileRef) -> Result<FileStat>;
    /// `None` when the platform cannot watch folders.
    fn watch(&self, root: &FolderRef, tx: Sender<FsEvent>) -> Result<Option<WatchHandle>>;
    fn is_reachable(&self, root: &FolderRef) -> bool;
}

#[async_trait]
pub trait FolderPicker: Send + Sync {
    /// `None` when the user cancels.
    async fn pick_folder(&self) -> Result<Option<FolderRef>>;
}

/// What a file dialog offers: a label and the extensions without dots.
#[derive(Debug, Clone, Copy)]
pub struct FileFilter {
    pub label: &'static str,
    pub extensions: &'static [&'static str],
}

/// A file the user chose, read in full.
#[derive(Debug, Clone)]
pub struct PickedFile {
    pub name: String,
    /// The folder it came from, where the platform has paths. Relative paths
    /// inside the file are read against it.
    pub dir: Option<String>,
    pub bytes: Vec<u8>,
}

/// Lets the user choose a file to read or a place to write one, and does the
/// reading and writing, so the core never handles a platform's file handles.
#[async_trait]
pub trait FileDialogs: Send + Sync {
    /// `None` when the user cancels. A larger file is refused with an error.
    async fn open_file(&self, filter: FileFilter, max_bytes: u64) -> Result<Option<PickedFile>>;
    /// Reads `name` from the folder `file` was picked from, for a file that comes
    /// in two parts. `None` when there is none, or the platform has no folders.
    fn open_beside(&self, file: &PickedFile, name: &str, max_bytes: u64)
    -> Result<Option<Vec<u8>>>;
    /// Writes `bytes` where the user chooses and returns the file's name, or
    /// `None` when the user cancels.
    async fn save_file(
        &self,
        suggested_name: &str,
        filter: FileFilter,
        bytes: Vec<u8>,
    ) -> Result<Option<String>>;
}

/// The system's file manager.
pub trait FileManager: Send + Sync {
    /// Opens the folder that holds `file`, with the file selected.
    fn reveal(&self, file: &FileRef) -> Result<()>;
}

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn set(&self, key: &str, value: &str) -> Result<()>;
    /// Deleting a missing key succeeds.
    fn delete(&self, key: &str) -> Result<()>;
}

#[derive(Debug, Clone, Default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    Playing,
    Paused,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
}

pub trait MediaControls: Send + Sync {
    fn set_metadata(&self, now_playing: &NowPlaying);
    fn set_state(&self, state: PlaybackState);
    fn on_command(&self, handler: Box<dyn Fn(MediaCommand) + Send>);
}

/// Keeps the process playing.
pub trait PlaybackHost: Send + Sync {
    fn start(&self, engine: Arc<dyn PlaybackEngine>);
    fn stop(&self);
}

/// The implementations for the running platform.
pub struct Platform {
    pub app_icon: Arc<dyn AppIcon>,
    pub library_fs: Arc<dyn LibraryFs>,
    pub folder_picker: Arc<dyn FolderPicker>,
    pub file_dialogs: Arc<dyn FileDialogs>,
    pub file_manager: Arc<dyn FileManager>,
    pub secrets: Arc<dyn SecretStore>,
    pub media_controls: Arc<dyn MediaControls>,
    pub playback_host: Arc<dyn PlaybackHost>,
}
