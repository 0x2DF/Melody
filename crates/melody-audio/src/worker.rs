//! The engine thread: takes commands, keeps the ring buffer full and reports
//! what the listener is hearing.

use std::any::Any;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use melody_core::engine::{EngineEvent, Source, Streamed};
use rtrb::{Producer, RingBuffer};

use crate::Listener;
use crate::decode::Decoder;
use crate::render::{Backend, Controls, Counters, Lost, Renderer};
use crate::resample::Resampler;

const TICK: Duration = Duration::from_millis(10);
const IDLE: Duration = Duration::from_millis(100);
const POSITION_EVERY: Duration = Duration::from_millis(250);
const NO_DEVICE: &str = "No audio output device is available.";

pub(crate) enum Command {
    Load(Source, u64, bool),
    Preload(Option<Source>),
    Play,
    Pause,
    Seek(u64),
    Stop,
    Quit,
}

/// An opened source.
struct Deck {
    id: u64,
    decoder: Decoder,
    gain: f32,
    /// Present while the source is still downloading.
    stream: Option<Arc<dyn Streamed>>,
    /// Heard before the latest seek.
    listened_ms: u64,
    /// Decoded ahead of being needed.
    primed: Vec<f32>,
    finished: bool,
}

impl Deck {
    fn open(source: Source) -> Result<Self, (u64, String)> {
        let id = source.id;
        let decoder = Decoder::open(source.reader, source.extension.as_deref())
            .map_err(|message| (id, message))?;
        Ok(Self {
            id,
            decoder,
            gain: source.gain,
            stream: source.stream,
            listened_ms: 0,
            primed: Vec::new(),
            finished: false,
        })
    }

    /// Whether the next frames can be decoded without waiting for them.
    fn ready(&self) -> bool {
        self.stream.as_ref().is_none_or(|stream| stream.ready())
    }

    /// The next frames at the source's rate, with its gain applied.
    fn read(&mut self, chunk: &mut Vec<f32>) -> Result<(), String> {
        chunk.clear();
        if !self.primed.is_empty() {
            chunk.append(&mut self.primed);
            return Ok(());
        }
        if !self.decoder.read(chunk)? {
            self.finished = true;
        } else if self.gain != 1.0 {
            for sample in chunk {
                *sample = (*sample * self.gain).clamp(-1.0, 1.0);
            }
        }
        Ok(())
    }

    fn seek(&mut self, position_ms: u64) -> Result<(), String> {
        self.primed.clear();
        self.finished = !self.decoder.seek(position_ms)?;
        Ok(())
    }
}

fn ready(source: &Source) -> bool {
    source.stream.as_ref().is_none_or(|stream| stream.ready())
}

/// A source to open once enough of it has arrived.
struct Pending {
    source: Source,
    start_ms: u64,
    playing: bool,
}

/// Where in the output a source's audio begins, and which moment of it that is.
#[derive(Clone, Copy, Default)]
struct Mark {
    start: u64,
    base_ms: u64,
}

struct Output {
    /// Dropping this stops the stream.
    _stream: Box<dyn Any>,
    samples: Producer<f32>,
    counters: Arc<Counters>,
    lost: Receiver<Lost>,
    rate: u32,
}

pub(crate) struct Worker {
    backend: Box<dyn Backend>,
    controls: Arc<Controls>,
    listener: Listener,
    output: Option<Output>,
    /// The source being decoded.
    current: Option<Deck>,
    /// The preloaded successor.
    ahead: Option<Deck>,
    /// Loaded, and still waiting for its first bytes.
    loading: Option<Pending>,
    /// Preloaded, and still waiting for its first bytes.
    arriving: Option<Source>,
    /// Decoded to its end and still being heard, while `current` follows it.
    leaving: Option<Deck>,
    /// Of the source being heard.
    mark: Mark,
    /// Of `current` while `leaving` is being heard.
    next_mark: Option<Mark>,
    /// Frames put into the buffer.
    written: u64,
    resampler: Option<Resampler>,
    /// Whether the resampler's tail has been taken.
    flushed: bool,
    /// Converted frames waiting for room in the buffer.
    pending: Vec<f32>,
    pushed: usize,
    chunk: Vec<f32>,
    reported: Instant,
}

impl Worker {
    pub fn new(backend: Box<dyn Backend>, controls: Arc<Controls>, listener: Listener) -> Self {
        Self {
            backend,
            controls,
            listener,
            output: None,
            current: None,
            ahead: None,
            leaving: None,
            loading: None,
            arriving: None,
            mark: Mark::default(),
            next_mark: None,
            written: 0,
            resampler: None,
            flushed: false,
            pending: Vec::new(),
            pushed: 0,
            chunk: Vec::new(),
            reported: Instant::now(),
        }
    }

    pub fn run(mut self, commands: &Receiver<Command>) {
        loop {
            let busy = self.current.is_some() || self.loading.is_some();
            let wait = if busy { TICK } else { IDLE };
            match commands.recv_timeout(wait) {
                Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.open_arrived();
            self.watch_output();
            self.fill();
            self.report();
        }
    }

    fn emit(&self, event: EngineEvent) {
        (self.listener)(event);
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Load(source, start_ms, playing) => self.load(source, start_ms, playing),
            Command::Preload(source) => self.preload(source),
            Command::Play => {
                if let Some(pending) = &mut self.loading {
                    pending.playing = true;
                } else if self.current.is_some() && self.open_output() {
                    self.controls.set_paused(false);
                }
            }
            Command::Pause => {
                if let Some(pending) = &mut self.loading {
                    pending.playing = false;
                }
                self.controls.set_paused(true);
                self.report_position();
            }
            Command::Seek(position_ms) => {
                if let Some(pending) = &mut self.loading {
                    pending.start_ms = position_ms;
                }
                self.seek(position_ms);
                self.report_position();
            }
            Command::Stop => {
                self.unload();
                self.output = None;
                self.written = 0;
            }
            Command::Quit => {}
        }
    }

    /// Forgets every source and discards what is buffered.
    fn unload(&mut self) {
        self.current = None;
        self.ahead = None;
        self.leaving = None;
        self.loading = None;
        self.arriving = None;
        self.restart(0);
    }

    /// Discards what is buffered; the next frames written are at `position_ms`
    /// of the source being heard.
    fn restart(&mut self, position_ms: u64) {
        self.next_mark = None;
        self.resampler = None;
        self.flushed = false;
        self.pending.clear();
        self.pushed = 0;
        if let Some(output) = &self.output {
            output
                .counters
                .flush_to
                .store(self.written, Ordering::Release);
        }
        self.mark = Mark {
            start: self.written,
            base_ms: position_ms,
        };
    }

    fn load(&mut self, source: Source, start_ms: u64, playing: bool) {
        self.controls.set_paused(true);
        self.unload();
        self.loading = Some(Pending {
            source,
            start_ms,
            playing,
        });
        self.open_arrived();
    }

    /// Opens whatever was waiting for its first bytes and now has them.
    fn open_arrived(&mut self) {
        if let Some(pending) = self.loading.take_if(|pending| ready(&pending.source)) {
            self.start(pending);
        }
        if self.current.is_some()
            && let Some(source) = self.arriving.take_if(|source| ready(source))
        {
            self.prime(source);
        }
    }

    fn start(&mut self, pending: Pending) {
        let Pending {
            source,
            start_ms,
            playing,
        } = pending;
        let mut deck = match Deck::open(source) {
            Ok(deck) => deck,
            Err((id, message)) => return self.emit(EngineEvent::Failed { id, message }),
        };
        if start_ms > 0
            && let Err(message) = deck.seek(start_ms)
        {
            let id = deck.id;
            return self.emit(EngineEvent::Failed { id, message });
        }
        let started = EngineEvent::Started {
            id: deck.id,
            duration_ms: deck.decoder.duration_ms,
        };
        self.current = Some(deck);
        self.mark.base_ms = start_ms;
        self.emit(started);
        if self.open_output() && playing {
            self.controls.set_paused(false);
        } else if playing {
            self.emit(EngineEvent::Interrupted { message: None });
        }
        self.report_position();
    }

    fn preload(&mut self, source: Option<Source>) {
        // The old successor is already buffered: go back to before it.
        if self.leaving.is_some() {
            let position_ms = self.position_ms();
            self.current = self.leaving.take();
            self.ahead = None;
            self.seek(position_ms);
        }
        self.ahead = None;
        self.arriving = source;
        self.open_arrived();
    }

    fn prime(&mut self, source: Source) {
        let opened = Deck::open(source).and_then(|mut deck| {
            let mut primed = Vec::new();
            deck.read(&mut primed)
                .map_err(|message| (deck.id, message))?;
            deck.primed = primed;
            Ok(deck)
        });
        match opened {
            Ok(deck) => self.ahead = Some(deck),
            Err((id, message)) => self.emit(EngineEvent::Failed { id, message }),
        }
    }

    fn seek(&mut self, position_ms: u64) {
        // Whatever was heard so far counts, wherever playback goes next.
        let heard = self.heard_ms();
        if let Some(leaving) = self.leaving.take() {
            // Rewind the successor and queue it up again.
            let successor = self.current.replace(leaving);
            self.ahead = successor.and_then(|mut deck| deck.seek(0).ok().map(|()| deck));
        }
        let Some(deck) = &mut self.current else {
            return;
        };
        deck.listened_ms += heard;
        let position_ms = deck
            .decoder
            .duration_ms
            .map_or(position_ms, |duration| position_ms.min(duration));
        if let Err(message) = deck.seek(position_ms) {
            return self.fail(message);
        }
        self.restart(position_ms);
    }

    /// The source being decoded cannot continue.
    fn fail(&mut self, message: String) {
        let Some(deck) = self.current.take() else {
            return;
        };
        match self.leaving.take() {
            Some(leaving) => {
                self.current = Some(leaving);
                self.next_mark = None;
            }
            None => self.unload(),
        }
        self.emit(EngineEvent::Failed {
            id: deck.id,
            message,
        });
    }

    fn open_output(&mut self) -> bool {
        if self.output.is_some() {
            return true;
        }
        let mut made = None;
        let controls = self.controls.clone();
        let (lost, losses) = channel();
        let stream = self.backend.open(
            &mut |rate, channels| {
                // Half a second.
                let (producer, consumer) = RingBuffer::new((rate as usize / 2).max(1) * 2);
                let counters = Arc::new(Counters::default());
                made = Some((producer, counters.clone(), rate));
                Renderer::new(consumer, controls.clone(), counters, channels)
            },
            lost,
        );
        match (stream, made) {
            (Ok(stream), Some((samples, counters, rate))) => {
                self.output = Some(Output {
                    _stream: stream,
                    samples,
                    counters,
                    lost: losses,
                    rate,
                });
                true
            }
            (result, _) => {
                if let Err(error) = result {
                    tracing::warn!(%error, "could not open the audio output");
                }
                self.controls.set_paused(true);
                self.emit(EngineEvent::Interrupted {
                    message: Some(NO_DEVICE.into()),
                });
                false
            }
        }
    }

    /// Moves to the new default device when the stream stops working.
    fn watch_output(&mut self) {
        let Some(lost) = self
            .output
            .as_ref()
            .and_then(|output| output.lost.try_recv().ok())
        else {
            return;
        };
        let position_ms = self.position_ms();
        if lost == Lost::Removed {
            self.controls.set_paused(true);
            self.emit(EngineEvent::Interrupted { message: None });
        }
        self.output = None;
        self.written = 0;
        self.seek(position_ms);
        if self.current.is_some() {
            self.open_output();
        }
        self.report_position();
    }

    /// Decodes until the buffer is full.
    fn fill(&mut self) {
        loop {
            let Some(output) = &mut self.output else {
                return;
            };
            while self.pushed < self.pending.len() && output.samples.slots() >= 2 {
                // Both pushes fit: this thread is the only producer.
                let _ = output.samples.push(self.pending[self.pushed]);
                let _ = output.samples.push(self.pending[self.pushed + 1]);
                self.pushed += 2;
                self.written += 1;
            }
            if self.pushed < self.pending.len() {
                return;
            }
            self.pending.clear();
            self.pushed = 0;
            let rate = output.rate;
            let Some(deck) = &mut self.current else {
                return;
            };

            if deck.finished {
                // Only one handover can be in flight.
                if self.leaving.is_some() {
                    return;
                }
                let Some(next) = self.ahead.take() else {
                    if self.flushed {
                        return;
                    }
                    self.flushed = true;
                    if let Some(resampler) = &mut self.resampler {
                        resampler.flush(&mut self.pending);
                    }
                    continue;
                };
                let seamless = !self.flushed
                    && self
                        .resampler
                        .as_ref()
                        .is_some_and(|resampler| resampler.input_rate == next.decoder.rate);
                if !seamless {
                    if let Some(mut resampler) = self.resampler.take()
                        && !self.flushed
                    {
                        resampler.flush(&mut self.pending);
                    }
                    self.flushed = false;
                }
                self.next_mark = Some(Mark {
                    start: self.written + self.pending.len() as u64 / 2,
                    base_ms: 0,
                });
                self.leaving = self.current.replace(next);
                continue;
            }

            if self.resampler.is_none() {
                match Resampler::new(deck.decoder.rate, rate) {
                    Ok(resampler) => self.resampler = Some(resampler),
                    Err(message) => {
                        self.fail(message);
                        continue;
                    }
                }
            }
            // What has been heard so far plays on while more arrives.
            if !deck.ready() {
                return;
            }
            if let Err(message) = deck.read(&mut self.chunk) {
                self.fail(message);
                continue;
            }
            if let Some(resampler) = &mut self.resampler {
                resampler.push(&self.chunk, &mut self.pending);
            }
        }
    }

    /// Frames taken from the buffer.
    fn read(&self) -> u64 {
        self.output.as_ref().map_or(self.mark.start, |output| {
            output.counters.read.load(Ordering::Acquire)
        })
    }

    /// Milliseconds heard since the mark.
    fn heard_ms(&self) -> u64 {
        match &self.output {
            Some(output) => {
                self.read().saturating_sub(self.mark.start) * 1000 / u64::from(output.rate)
            }
            None => 0,
        }
    }

    fn audible(&self) -> Option<&Deck> {
        self.leaving.as_ref().or(self.current.as_ref())
    }

    fn position_ms(&self) -> u64 {
        let position = self.mark.base_ms + self.heard_ms();
        self.audible()
            .and_then(|deck| deck.decoder.duration_ms)
            .map_or(position, |duration| position.min(duration))
    }

    fn report_position(&mut self) {
        self.reported = Instant::now();
        if let Some(deck) = self.audible() {
            self.emit(EngineEvent::Position {
                id: deck.id,
                position_ms: self.position_ms(),
                listened_ms: deck.listened_ms + self.heard_ms(),
            });
        }
    }

    fn report(&mut self) {
        let read = self.read();
        if let Some(next_mark) = self.next_mark {
            if read >= next_mark.start {
                let rate = self.output.as_ref().map_or(1, |output| output.rate);
                let heard = (next_mark.start - self.mark.start) * 1000 / u64::from(rate);
                if let (Some(old), Some(new)) = (self.leaving.take(), &self.current) {
                    self.mark = next_mark;
                    self.next_mark = None;
                    self.emit(EngineEvent::Ended {
                        id: old.id,
                        listened_ms: old.listened_ms + heard,
                        next: Some((new.id, new.decoder.duration_ms)),
                    });
                    self.report_position();
                }
            }
        } else if self.output.is_some()
            && self.ahead.is_none()
            && self.flushed
            && self.pending.is_empty()
            && read >= self.written
            && let Some(deck) = self.current.take_if(|deck| deck.finished)
        {
            self.controls.set_paused(true);
            let listened_ms = deck.listened_ms + self.heard_ms();
            self.emit(EngineEvent::Ended {
                id: deck.id,
                listened_ms,
                next: None,
            });
            self.unload();
        }
        if !self.controls.is_paused() && self.reported.elapsed() >= POSITION_EVERY {
            self.report_position();
        }
    }
}
