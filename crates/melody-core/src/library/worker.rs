//! The background thread that decides when to scan.

use std::collections::HashMap;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use super::Library;
use crate::error::Result;
use crate::platform::{FolderRef, FsEvent, WatchHandle};

/// Quiet time after a file change before scanning.
const DEBOUNCE: Duration = Duration::from_secs(2);
/// Changes that never pause are still picked up this often.
const MAX_DELAY: Duration = Duration::from_secs(30);
/// How often folders are checked for coming and going.
const REACHABILITY_POLL: Duration = Duration::from_secs(10);

pub(super) enum Message {
    Scan,
    FilesChanged,
    Stop,
}

pub(super) fn spawn(library: Library) -> Result<Sender<Message>> {
    let (sender, receiver) = channel();
    let (watch_sender, watch_receiver) = channel::<FsEvent>();
    let changes = sender.clone();
    std::thread::Builder::new()
        .name("melody-library-events".into())
        .spawn(move || {
            for _ in watch_receiver {
                if changes.send(Message::FilesChanged).is_err() {
                    break;
                }
            }
        })?;
    std::thread::Builder::new()
        .name("melody-library".into())
        .spawn(move || {
            let mut watches = HashMap::new();
            // The startup rescan is due at once.
            let mut due = Some(Instant::now());
            let mut first_change = None;
            let mut next_poll = Instant::now() + REACHABILITY_POLL;
            loop {
                let wake = due.map_or(next_poll, |due: Instant| due.min(next_poll));
                match receiver.recv_timeout(wake.saturating_duration_since(Instant::now())) {
                    Ok(Message::Scan) => due = Some(Instant::now()),
                    Ok(Message::FilesChanged) => {
                        let now = Instant::now();
                        let first = *first_change.get_or_insert(now);
                        due = Some((now + DEBOUNCE).min(first + MAX_DELAY));
                    }
                    Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if Instant::now() >= next_poll {
                    if library.reachability_changed() {
                        due = Some(Instant::now());
                    }
                    next_poll = Instant::now() + REACHABILITY_POLL;
                }
                if due.is_some_and(|due| Instant::now() >= due) {
                    due = None;
                    first_change = None;
                    // Watch before scanning, so a change during it is not missed.
                    library.sync_watches(&mut watches, &watch_sender);
                    // A failure is logged by the scan itself.
                    let _ = library.scan();
                }
            }
        })?;
    Ok(sender)
}

impl Library {
    fn reachability_changed(&self) -> bool {
        self.folders().is_ok_and(|folders| {
            folders.iter().any(|folder| {
                let reachable = self.inner.fs.is_reachable(&FolderRef(folder.path.clone()));
                reachable != folder.reachable
            })
        })
    }

    /// Watches exactly the scan folders that can be reached.
    fn sync_watches(&self, watches: &mut HashMap<String, WatchHandle>, sender: &Sender<FsEvent>) {
        let Ok(folders) = self.folders() else { return };
        let reachable: HashMap<String, FolderRef> = folders
            .into_iter()
            .map(|folder| (folder.id, FolderRef(folder.path)))
            .filter(|(_, folder)| self.inner.fs.is_reachable(folder))
            .collect();
        watches.retain(|id, _| reachable.contains_key(id));
        for (id, folder) in reachable {
            if watches.contains_key(&id) {
                continue;
            }
            match self.inner.fs.watch(&folder, sender.clone()) {
                Ok(Some(handle)) => {
                    watches.insert(id, handle);
                }
                Ok(None) => {}
                Err(error) => tracing::warn!(%error, "could not watch a folder"),
            }
        }
    }
}
