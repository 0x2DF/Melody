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
    pub library_fs: Arc<dyn LibraryFs>,
    pub folder_picker: Arc<dyn FolderPicker>,
    pub secrets: Arc<dyn SecretStore>,
    pub media_controls: Arc<dyn MediaControls>,
    pub playback_host: Arc<dyn PlaybackHost>,
}
