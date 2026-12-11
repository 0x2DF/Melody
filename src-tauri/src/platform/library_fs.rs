use std::fs::{File, Metadata};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::UNIX_EPOCH;

use melody_core::platform::{
    FileEntry, FileRef, FileStat, FolderRef, FsEvent, LibraryFs, MediaSource, WatchHandle,
};
use melody_core::{AppError, Result};
use notify::{RecursiveMode, Watcher};
use walkdir::WalkDir;

/// `std::fs` and `walkdir`, with a `notify` watcher. Files are opened read-only.
pub struct DesktopFs;

fn stat_of(metadata: &Metadata) -> FileStat {
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_millis() as i64);
    FileStat {
        size: metadata.len(),
        mtime,
    }
}

/// `path` relative to `base`, separated by `/`.
fn relative(base: &Path, path: &Path) -> String {
    path.strip_prefix(base)
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn walk_error(base: &Path, error: walkdir::Error) -> AppError {
    let path = error.path().map(|path| relative(base, path));
    AppError::new("LIB_UNREADABLE", "A file or folder could not be read.")
        .with_details(path.unwrap_or_default())
}

fn unreachable_folder() -> AppError {
    AppError::new("LIB_FOLDER_UNREACHABLE", "This folder cannot be reached.").retryable()
}

impl LibraryFs for DesktopFs {
    fn canonical(&self, root: &FolderRef) -> Result<String> {
        // `dunce` avoids the `\\?\` form where the path does not need it.
        let path = dunce::canonicalize(&root.0).map_err(|_| unreachable_folder())?;
        Ok(path
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_owned())
    }

    fn walk(&self, root: &FolderRef) -> Result<Box<dyn Iterator<Item = Result<FileEntry>>>> {
        if !self.is_reachable(root) {
            return Err(unreachable_folder());
        }
        let base = Path::new(&root.0).to_path_buf();
        let entries = WalkDir::new(&base).into_iter().filter_map(move |entry| {
            let entry = match entry {
                Ok(entry) if entry.file_type().is_file() => entry,
                Ok(_) => return None,
                Err(error) => return Some(Err(walk_error(&base, error))),
            };
            Some(
                entry
                    .metadata()
                    .map_err(|error| walk_error(&base, error))
                    .map(|metadata| FileEntry {
                        file: FileRef(entry.path().to_string_lossy().into_owned()),
                        rel_path: relative(&base, entry.path()),
                        stat: stat_of(&metadata),
                    }),
            )
        });
        Ok(Box::new(entries))
    }

    fn file(&self, root: &FolderRef, rel_path: &str) -> FileRef {
        let mut path = Path::new(&root.0).to_path_buf();
        path.extend(rel_path.split('/'));
        FileRef(path.to_string_lossy().into_owned())
    }

    fn open(&self, file: &FileRef) -> Result<Box<dyn MediaSource>> {
        Ok(Box::new(File::open(&file.0)?))
    }

    fn stat(&self, file: &FileRef) -> Result<FileStat> {
        Ok(stat_of(&std::fs::metadata(&file.0)?))
    }

    fn watch(&self, root: &FolderRef, tx: Sender<FsEvent>) -> Result<Option<WatchHandle>> {
        let failed = |error: notify::Error| {
            AppError::new(
                "LIB_WATCH_FAILED",
                "This folder cannot be watched for changes.",
            )
            .with_details(error.to_string())
        };
        let mut watcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let Ok(event) = event else { return };
                // Reading a file, as the scanner does, is not a change.
                if event.kind.is_access() {
                    return;
                }
                for path in event.paths {
                    let file = FileRef(path.to_string_lossy().into_owned());
                    let _ = tx.send(FsEvent { file });
                }
            })
            .map_err(failed)?;
        watcher
            .watch(Path::new(&root.0), RecursiveMode::Recursive)
            .map_err(failed)?;
        Ok(Some(Box::new(watcher)))
    }

    fn is_reachable(&self, root: &FolderRef) -> bool {
        std::fs::read_dir(&root.0).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_nested_files_with_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("album")).unwrap();
        std::fs::write(dir.path().join("album").join("a.mp3"), b"abc").unwrap();
        let root = FolderRef(dir.path().to_string_lossy().into_owned());

        let entries: Vec<_> = DesktopFs
            .walk(&root)
            .unwrap()
            .collect::<Result<_>>()
            .unwrap();

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].rel_path, "album/a.mp3");
        assert_eq!(entries[0].stat.size, 3);
        assert_eq!(DesktopFs.stat(&entries[0].file).unwrap(), entries[0].stat);
    }

    #[test]
    fn nested_folders_share_canonical_prefixes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("inner")).unwrap();
        let canonical = |path: &Path| {
            DesktopFs
                .canonical(&FolderRef(path.to_string_lossy().into_owned()))
                .unwrap()
        };
        let outer = canonical(dir.path());
        assert!(!outer.contains('\\'));
        assert_eq!(
            canonical(&dir.path().join("inner")),
            format!("{outer}/inner")
        );
    }

    #[test]
    fn reports_a_missing_folder_as_unreachable() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let root = FolderRef(missing.to_string_lossy().into_owned());
        assert!(!DesktopFs.is_reachable(&root));
        let error = DesktopFs.walk(&root).err().unwrap();
        assert_eq!(error.code, "LIB_FOLDER_UNREACHABLE");
    }
}
