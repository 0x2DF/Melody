//! A catalog track read while it downloads (SDS §6.5, HTTP reader).
//!
//! The download fills a file from wherever the reader wants to be, using range
//! requests, and then whatever it skipped, so a fully played track is whole on
//! disk. A server that ignores ranges is read from the start instead.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{self, HeaderMap, HeaderValue};
use url::Url;

use crate::engine::Streamed;
use crate::net::{self, FetchError, Site};

/// How much must lie ahead of the reader before decoding goes on, so it never
/// waits for the network.
const READ_AHEAD: u64 = 256 * 1024;
/// A reader this far past the download is waited for rather than jumped to.
const NEAR: u64 = 512 * 1024;
const MAX_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const RETRIES: u32 = 3;
const FIRST_BACKOFF: Duration = Duration::from_millis(500);
const WAIT: Duration = Duration::from_millis(100);

/// Disjoint, ordered, half-open ranges of bytes.
#[derive(Debug, Default)]
struct Ranges(Vec<(u64, u64)>);

impl Ranges {
    fn add(&mut self, mut start: u64, mut end: u64) {
        self.0.retain(|&(from, to)| {
            let apart = to < start || from > end;
            if !apart {
                start = start.min(from);
                end = end.max(to);
            }
            apart
        });
        let at = self.0.partition_point(|&(from, _)| from < start);
        self.0.insert(at, (start, end));
    }

    /// Where the run holding `position` ends.
    fn end_of(&self, position: u64) -> Option<u64> {
        self.0
            .iter()
            .find(|&&(from, to)| from <= position && position < to)
            .map(|&(_, to)| to)
    }

    /// The first byte missing at or after `position`.
    fn gap_from(&self, position: u64) -> u64 {
        self.end_of(position).unwrap_or(position)
    }
}

#[derive(Debug, Default)]
struct State {
    have: Ranges,
    length: Option<u64>,
    /// Where the reader is.
    position: u64,
    failed: Option<FetchError>,
    cancelled: bool,
    complete: bool,
}

impl State {
    /// Nothing more will arrive.
    fn over(&self) -> bool {
        self.complete || self.cancelled || self.failed.is_some()
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    path: PathBuf,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wait<'a>(&'a self, state: MutexGuard<'a, State>) -> MutexGuard<'a, State> {
        self.changed
            .wait_timeout(state, WAIT)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .0
    }

    fn update(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state());
        self.changed.notify_all();
    }
}

impl Streamed for Shared {
    fn ready(&self) -> bool {
        let state = self.state();
        if state.over() {
            return true;
        }
        let wanted = state.position + READ_AHEAD;
        let wanted = state.length.map_or(wanted, |length| wanted.min(length));
        state.position >= wanted
            || state
                .have
                .end_of(state.position)
                .is_some_and(|end| end >= wanted)
    }

    fn cancel(&self) {
        self.update(|state| state.cancelled = true);
    }
}

/// What a download tells about how it ended.
pub(crate) trait Outcome: Send + 'static {
    /// The whole track is in the file at `path`, which may be moved away.
    fn complete(&self, path: &Path);
    fn failed(&self, error: &FetchError);
}

/// The reading end. Dropping it ends the download and removes its file.
pub(crate) struct HttpStream {
    shared: Arc<Shared>,
    file: File,
    position: u64,
}

impl HttpStream {
    /// Starts downloading `url` into a new file in `dir`. Returns at once;
    /// `site` is awaited by the download.
    pub fn open(
        dir: &Path,
        site: impl Future<Output = Result<Site, FetchError>> + Send + 'static,
        url: Url,
        outcome: impl Outcome,
    ) -> io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("{}.part", uuid::Uuid::new_v4()));
        let writer = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let file = File::open(&path)?;
        let shared = Arc::new(Shared {
            state: Mutex::default(),
            changed: Condvar::new(),
            path,
        });
        let download = shared.clone();
        net::runtime().spawn(async move {
            let result = match site.await {
                Ok(site) => fetch(&download, writer, &site, &url).await,
                Err(error) => Err(error),
            };
            match result {
                Ok(true) => {
                    download.update(|state| state.complete = true);
                    outcome.complete(&download.path);
                }
                Ok(false) => {}
                Err(error) => {
                    outcome.failed(&error);
                    download.update(|state| state.failed = Some(error));
                }
            }
        });
        Ok(Self {
            shared,
            file,
            position: 0,
        })
    }

    /// What the engine watches and cancels.
    pub fn control(&self) -> Arc<dyn Streamed> {
        self.shared.clone()
    }
}

impl Drop for HttpStream {
    fn drop(&mut self) {
        self.shared.cancel();
        // Gone already when the track was kept.
        let _ = std::fs::remove_file(&self.shared.path);
    }
}

fn gone(state: &State) -> io::Error {
    let message = match &state.failed {
        Some(error) => error.message(),
        None => "the download was cancelled".into(),
    };
    io::Error::other(message)
}

impl Read for HttpStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut state = self.shared.state();
        let available = loop {
            state.position = self.position;
            if let Some(end) = state.have.end_of(self.position) {
                break end - self.position;
            }
            if state.complete || state.length.is_some_and(|length| self.position >= length) {
                return Ok(0);
            }
            if state.cancelled || state.failed.is_some() {
                return Err(gone(&state));
            }
            state = self.shared.wait(state);
        };
        drop(state);
        let count = buffer
            .len()
            .min(usize::try_from(available).unwrap_or(usize::MAX));
        self.file.seek(SeekFrom::Start(self.position))?;
        let read = self.file.read(&mut buffer[..count])?;
        self.position += read as u64;
        self.shared.state().position = self.position;
        Ok(read)
    }
}

impl Seek for HttpStream {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let target = match to {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => {
                let mut state = self.shared.state();
                // The length arrives with the first answer.
                while state.length.is_none() && !state.over() && state.have.0.is_empty() {
                    state = self.shared.wait(state);
                }
                state
                    .length
                    .ok_or_else(|| io::Error::from(io::ErrorKind::Unsupported))?
                    .checked_add_signed(offset)
            }
        };
        self.position = target.ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
        self.shared.state().position = self.position;
        Ok(self.position)
    }
}

/// The total length named by `Content-Range: bytes a-b/total`.
fn range_total(headers: &HeaderMap) -> Option<(u64, Option<u64>)> {
    let value = headers.get(header::CONTENT_RANGE)?.to_str().ok()?;
    let (range, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let start = range.split_once('-')?.0.parse().ok()?;
    Some((start, total.parse().ok()))
}

/// Downloads until the file is whole (`true`) or the reader is gone (`false`).
async fn fetch(
    shared: &Shared,
    mut file: File,
    site: &Site,
    url: &Url,
) -> Result<bool, FetchError> {
    let mut ranges = true;
    let mut failures = 0;
    loop {
        // The reader's next missing byte, or else whatever was skipped.
        let start = {
            let state = shared.state();
            if state.cancelled {
                return Ok(false);
            }
            let mut start = state.have.gap_from(state.position);
            if state.length.is_some_and(|length| start >= length) {
                start = state.have.gap_from(0);
                if Some(start) >= state.length {
                    return Ok(true);
                }
            }
            if ranges { start } else { 0 }
        };
        match segment(shared, &mut file, site, url, start, &mut ranges).await {
            Ok(Segment::Moved) => failures = 0,
            Ok(Segment::Ended) => {
                let state = shared.state();
                if state.length.is_none() {
                    return Ok(true);
                }
                failures = 0;
            }
            Ok(Segment::Cancelled) => return Ok(false),
            Err((error, progressed)) => {
                if progressed {
                    failures = 0;
                }
                failures += 1;
                if !error.is_transient() || failures > RETRIES {
                    return Err(error);
                }
                tokio::time::sleep(FIRST_BACKOFF * 2u32.pow(failures - 1)).await;
            }
        }
    }
}

enum Segment {
    /// The reader wants another part of the file.
    Moved,
    /// The response ran out, or reached bytes already here.
    Ended,
    Cancelled,
}

/// Reads one response from `start` on. An error says whether any bytes came.
async fn segment(
    shared: &Shared,
    file: &mut File,
    site: &Site,
    url: &Url,
    start: u64,
    ranges: &mut bool,
) -> Result<Segment, (FetchError, bool)> {
    let mut headers = HeaderMap::new();
    if start > 0
        && let Ok(value) = HeaderValue::from_str(&format!("bytes={start}-"))
    {
        headers.insert(header::RANGE, value);
    }
    let mut response = site
        .get(url, headers)
        .await
        .map_err(|error| (error, false))?;

    let (mut offset, length) = if response.status() == StatusCode::PARTIAL_CONTENT {
        match range_total(response.headers()) {
            Some((from, total)) if from == start => (start, total),
            _ => return Err((FetchError::Status(206), false)),
        }
    } else {
        // The whole file, whatever was asked for.
        if start > 0 {
            *ranges = false;
        }
        (0, response.content_length())
    };
    if length.is_some_and(|length| length > MAX_BYTES) {
        return Err((FetchError::TooLarge, false));
    }
    shared.update(|state| state.length = length.or(state.length));
    file.seek(SeekFrom::Start(offset))
        .map_err(|_| (FetchError::Unreachable, false))?;

    let mut progressed = false;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(_) => return Err((FetchError::Unreachable, progressed)),
        };
        let end = offset + chunk.len() as u64;
        if end > MAX_BYTES {
            return Err((FetchError::TooLarge, progressed));
        }
        file.write_all(&chunk)
            .and_then(|()| file.flush())
            .map_err(|error| {
                tracing::warn!(%error, "could not keep a download");
                (FetchError::Blocked, progressed)
            })?;
        progressed = true;
        shared.update(|state| state.have.add(offset, end));
        offset = end;

        let state = shared.state();
        if state.cancelled {
            return Ok(Segment::Cancelled);
        }
        if *ranges {
            let wanted = state.have.gap_from(state.position);
            let ahead = wanted >= offset && wanted - offset <= NEAR;
            let needed = state.length.is_none_or(|length| wanted < length);
            // Behind the download, or far ahead of it.
            if needed && !ahead {
                return Ok(Segment::Moved);
            }
            if state.have.end_of(offset).is_some() {
                return Ok(Segment::Ended);
            }
        }
    }
    // A response that stops short of the length it promised was cut off.
    let complete = shared.state().length.is_none_or(|length| offset >= length);
    if complete {
        Ok(Segment::Ended)
    } else {
        Err((FetchError::Unreachable, progressed))
    }
}
