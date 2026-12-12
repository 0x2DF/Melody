//! The engine against a simulated output device that the tests drain.

use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use melody_core::engine::{EngineEvent, PlaybackEngine, Source, Streamed};

use crate::decode::Decoder;
use crate::{Backend, Engine, Lost, Renderer};

const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Device {
    renderer: Option<Renderer>,
    lost: Option<Sender<Lost>>,
    opened: u32,
}

struct TestBackend {
    rate: u32,
    device: Arc<Mutex<Device>>,
    missing: Arc<AtomicBool>,
}

impl Backend for TestBackend {
    fn open(
        &mut self,
        renderer: &mut dyn FnMut(u32, u16) -> Renderer,
        lost: Sender<Lost>,
    ) -> Result<Box<dyn std::any::Any>, String> {
        if self.missing.load(Ordering::SeqCst) {
            return Err("no device".into());
        }
        let mut device = self.device.lock().unwrap();
        device.renderer = Some(renderer(self.rate, 2));
        device.lost = Some(lost);
        device.opened += 1;
        Ok(Box::new(()))
    }
}

struct Rig {
    engine: Engine,
    device: Arc<Mutex<Device>>,
    missing: Arc<AtomicBool>,
    events: Receiver<EngineEvent>,
    seen: Vec<EngineEvent>,
}

impl Rig {
    fn new(rate: u32) -> Self {
        let device = Arc::new(Mutex::new(Device::default()));
        let missing = Arc::new(AtomicBool::new(false));
        let (sender, events) = channel();
        let backend = TestBackend {
            rate,
            device: device.clone(),
            missing: missing.clone(),
        };
        let engine = Engine::new(
            backend,
            Box::new(move |event| {
                let _ = sender.send(event);
            }),
        )
        .unwrap();
        Self {
            engine,
            device,
            missing,
            events,
            seen: Vec::new(),
        }
    }

    fn wait_for(&mut self, wanted: impl Fn(&EngineEvent) -> bool) -> EngineEvent {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let event = self.events.recv_timeout(left).unwrap_or_else(|_| {
                panic!("event never came; saw {:?}", self.seen);
            });
            self.seen.push(event.clone());
            if wanted(&event) {
                return event;
            }
        }
    }

    /// Waits until at least `frames` are buffered and playback is on.
    fn settle(&self, frames: usize) {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let ready = self
                .device
                .lock()
                .unwrap()
                .renderer
                .as_ref()
                .is_some_and(|renderer| renderer.buffered() >= frames);
            if ready && !self.engine.controls.is_paused() {
                return;
            }
            assert!(Instant::now() < deadline, "nothing was buffered");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Takes up to `frames` stereo frames, as the device would.
    fn pull(&self, frames: usize) -> Vec<f32> {
        let mut device = self.device.lock().unwrap();
        let renderer = device.renderer.as_mut().unwrap();
        // Discard anything flushed first, so no silence pads the result.
        renderer.fill(&mut []);
        let frames = frames.min(renderer.buffered());
        let mut output = vec![0.0; frames * 2];
        renderer.fill(&mut output);
        output
    }

    /// Everything heard until playback runs out.
    fn play_out(&mut self) -> Vec<f32> {
        let mut heard = Vec::new();
        let deadline = Instant::now() + PATIENCE;
        loop {
            if !self.engine.controls.is_paused() {
                heard.extend(self.pull(2048));
            }
            while let Ok(event) = self.events.try_recv() {
                let over = matches!(event, EngineEvent::Ended { next: None, .. });
                self.seen.push(event);
                if over {
                    return heard;
                }
            }
            assert!(Instant::now() < deadline, "playback never ended");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// A stereo 16-bit WAV whose left samples are `value(frame)`.
fn wav(rate: u32, frames: u32, value: impl Fn(u32) -> i16) -> Vec<u8> {
    let data = frames * 4;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for frame in 0..frames {
        let sample = value(frame).to_le_bytes();
        bytes.extend_from_slice(&sample);
        bytes.extend_from_slice(&sample);
    }
    bytes
}

fn source(id: u64, bytes: Vec<u8>, extension: &str) -> Source {
    Source {
        id,
        reader: Box::new(Cursor::new(bytes)),
        extension: Some(extension.into()),
        gain: 1.0,
        stream: None,
    }
}

/// Distinct values, so every frame of the output can be traced to its source.
fn ramp(offset: u32) -> impl Fn(u32) -> i16 {
    move |frame| ((offset + frame) % 30_000) as i16
}

fn left(output: &[f32]) -> Vec<i32> {
    output
        .as_chunks::<2>()
        .0
        .iter()
        .map(|frame| (frame[0] * 32768.0).round() as i32)
        .collect()
}

fn ids(id: u64) -> impl Fn(&EngineEvent) -> bool {
    move |event| matches!(event, EngineEvent::Started { id: found, .. } if *found == id)
}

#[test]
fn decodes_every_supported_format() {
    let fixtures: [(&str, &[u8]); 16] = [
        ("mp3", include_bytes!("../fixtures/tone.mp3")),
        ("flac", include_bytes!("../fixtures/tone.flac")),
        ("m4a", include_bytes!("../fixtures/aac.m4a")),
        ("m4a", include_bytes!("../fixtures/alac.m4a")),
        ("aac", include_bytes!("../fixtures/tone.aac")),
        ("ogg", include_bytes!("../fixtures/tone.ogg")),
        ("opus", include_bytes!("../fixtures/tone.opus")),
        ("wav", include_bytes!("../fixtures/tone.wav")),
        ("aiff", include_bytes!("../fixtures/tone.aiff")),
        ("ape", include_bytes!("../fixtures/tone.ape")),
        ("wma", include_bytes!("../fixtures/tone.wma")),
        ("m4a", include_bytes!("../fixtures/eac3.m4a")),
        ("mp4", include_bytes!("../fixtures/video.mp4")),
        ("mp3", include_bytes!("../fixtures/utf16-id3.mp3")),
        ("mp3", include_bytes!("../fixtures/waved.mp3")),
        ("mp3", include_bytes!("../fixtures/mp4-behind-id3.mp3")),
    ];
    for (index, (extension, bytes)) in fixtures.into_iter().enumerate() {
        let mut rig = Rig::new(44_100);
        rig.engine
            .load(source(1, bytes.to_vec(), extension), 0, true);
        rig.wait_for(ids(1));
        let heard = rig.play_out();

        let frames = heard.len() / 2;
        let loudness =
            (heard.iter().map(|s| s * s).sum::<f32>() / heard.len().max(1) as f32).sqrt();
        println!("fixture {index} {extension}: {frames} frames, rms {loudness}");
        // Exactly one second. Raw AAC, a waved MP3 and WMA record no padding, so
        // theirs cannot be cut: these are the lengths ffmpeg decodes. The E-AC-3
        // file is cut to what its edit list records.
        let expected = match index {
            4 | 14 => 46_080,
            10 => 43_008,
            11 => 43_835,
            _ => 44_100,
        };
        assert_eq!(frames, expected, "{index} {extension}");
        // ffmpeg's sine has amplitude 1/8, spread over two channels.
        assert!(
            (0.05..0.1).contains(&loudness),
            "{index} {extension}: rms {loudness}"
        );
    }
}

#[test]
fn seeking_works_past_the_general_decoder() {
    let fixtures: [(&str, &[u8]); 4] = [
        ("ape", include_bytes!("../fixtures/tone.ape")),
        ("wma", include_bytes!("../fixtures/tone.wma")),
        ("m4a", include_bytes!("../fixtures/eac3.m4a")),
        ("mp3", include_bytes!("../fixtures/waved.mp3")),
    ];
    for (extension, bytes) in fixtures {
        let source = Box::new(std::io::Cursor::new(bytes.to_vec()));
        let mut decoder = Decoder::open(source, Some(extension)).unwrap();
        assert_eq!(decoder.rate, 44_100, "{extension}");
        let duration = decoder.duration_ms.unwrap();
        assert!((950..=1_050).contains(&duration), "{extension}: {duration}");

        assert_eq!(decoder.seek(500), Ok(true), "{extension}");
        let mut heard = Vec::new();
        while decoder.read(&mut heard).unwrap() {}
        let frames = heard.len() / 2;
        assert!(
            (20_000..=25_000).contains(&frames),
            "{extension}: {frames} frames after the seek"
        );
    }
}

#[test]
fn seeking_in_a_padded_m4a_counts_from_the_recording() {
    let bytes = include_bytes!("../fixtures/aac.m4a");
    let mut rig = Rig::new(44_100);
    rig.engine.load(source(1, bytes.to_vec(), "m4a"), 500, true);
    rig.wait_for(ids(1));
    assert_eq!(rig.play_out().len() / 2, 22_050);
}

#[test]
fn a_preloaded_track_joins_without_a_gap_or_a_lost_sample() {
    let mut rig = Rig::new(44_100);
    // Longer than the buffer, so the join happens during playback.
    let (first, second) = (30_000, 5_000);
    rig.engine
        .load(source(1, wav(44_100, first, ramp(0)), "wav"), 0, true);
    rig.engine
        .preload(Some(source(2, wav(44_100, second, ramp(first)), "wav")));
    let heard = left(&rig.play_out());

    assert_eq!(heard.len(), (first + second) as usize);
    assert!(
        heard
            .iter()
            .enumerate()
            .all(|(i, &v)| v == i as i32 % 30_000)
    );
    assert!(rig.seen.iter().any(|event| matches!(
        event,
        EngineEvent::Ended { id: 1, next: Some((2, _)), listened_ms } if *listened_ms == 680
    )));
    assert!(matches!(
        rig.seen.last(),
        Some(EngineEvent::Ended {
            id: 2,
            next: None,
            ..
        })
    ));
}

#[test]
fn joins_tracks_of_one_rate_seamlessly_while_resampling() {
    let mut rig = Rig::new(48_000);
    let tone = |offset: u32| {
        move |frame: u32| {
            let phase = f64::from(offset + frame) * 440.0 / 44_100.0;
            ((phase * std::f64::consts::TAU).sin() * 8_000.0) as i16
        }
    };
    rig.engine
        .load(source(1, wav(44_100, 22_050, tone(0)), "wav"), 0, true);
    rig.engine
        .preload(Some(source(2, wav(44_100, 22_050, tone(22_050)), "wav")));
    let heard = left(&rig.play_out());

    assert!((47_990..=48_010).contains(&heard.len()), "{}", heard.len());
    // A gap or a click would show as a jump larger than the tone ever makes.
    let steepest = heard[100..heard.len() - 100]
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .max()
        .unwrap();
    assert!(steepest < 600, "jump of {steepest}");
}

#[test]
fn seeks_to_the_exact_frame() {
    let mut rig = Rig::new(44_100);
    rig.engine
        .load(source(1, wav(44_100, 44_100, ramp(0)), "wav"), 500, true);
    rig.settle(100);
    assert_eq!(left(&rig.pull(3)), [22_050, 22_051, 22_052]);

    rig.engine.seek(100);
    rig.wait_for(|event| {
        matches!(
            event,
            EngineEvent::Position {
                position_ms: 100,
                ..
            }
        )
    });
    let heard = left(&rig.play_out());
    assert_eq!(heard.first(), Some(&4_410));
    assert_eq!(heard.len(), 44_100 - 4_410);
}

#[test]
fn seeking_back_after_the_successor_is_buffered_replays_both() {
    let mut rig = Rig::new(44_100);
    // Shorter than the buffer: the successor is decoded before any is heard.
    rig.engine
        .load(source(1, wav(44_100, 4_410, ramp(0)), "wav"), 0, true);
    rig.engine
        .preload(Some(source(2, wav(44_100, 4_410, ramp(4_410)), "wav")));
    rig.settle(8_820);
    rig.engine.seek(50);
    rig.wait_for(|event| {
        matches!(
            event,
            EngineEvent::Position {
                position_ms: 50,
                ..
            }
        )
    });
    let heard = left(&rig.play_out());

    assert_eq!(heard.first(), Some(&2_205));
    assert_eq!(heard.last(), Some(&8_819));
    assert_eq!(heard.len(), 8_820 - 2_205);
}

#[test]
fn replacing_the_preload_never_plays_the_old_one() {
    let mut rig = Rig::new(44_100);
    rig.engine
        .load(source(1, wav(44_100, 4_410, ramp(0)), "wav"), 0, true);
    rig.engine
        .preload(Some(source(2, wav(44_100, 4_410, |_| -5_000), "wav")));
    rig.settle(8_820);
    rig.engine
        .preload(Some(source(3, wav(44_100, 4_410, |_| 7_000), "wav")));
    // Wait for the buffer to hold the new join.
    std::thread::sleep(Duration::from_millis(100));
    let heard = left(&rig.play_out());

    assert!(!heard.contains(&-5_000));
    assert_eq!(heard.len(), 8_820);
    assert_eq!(heard.iter().filter(|&&v| v == 7_000).count(), 4_410);

    // And discarding it leaves the current track alone.
    rig.engine
        .load(source(4, wav(44_100, 4_410, ramp(0)), "wav"), 0, true);
    rig.engine
        .preload(Some(source(5, wav(44_100, 4_410, |_| -5_000), "wav")));
    rig.settle(8_820);
    rig.engine.preload(None);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(rig.play_out().len() / 2, 4_410);
}

#[test]
fn pause_holds_the_buffer_and_volume_applies_at_once() {
    let rig = Rig::new(44_100);
    rig.engine
        .load(source(1, wav(44_100, 44_100, |_| 16_384), "wav"), 0, true);
    rig.settle(10_000);
    rig.engine.pause();
    assert_eq!(left(&rig.pull(4)), [0; 4]);

    rig.engine.play();
    rig.settle(10_000);
    assert_eq!(left(&rig.pull(4)), [16_384; 4]);
    rig.engine.set_volume(0.0);
    rig.pull(64);
    assert_eq!(left(&rig.pull(4)), [0; 4]);
}

#[test]
fn reports_sources_that_cannot_be_played() {
    let mut rig = Rig::new(44_100);
    rig.engine
        .load(source(7, b"not audio at all".to_vec(), "mp3"), 0, true);
    rig.wait_for(|event| matches!(event, EngineEvent::Failed { id: 7, .. }));

    // A bad successor leaves the current track playing.
    rig.engine
        .load(source(1, wav(44_100, 4_410, ramp(0)), "wav"), 0, true);
    rig.engine
        .preload(Some(source(2, b"junk".to_vec(), "flac")));
    rig.wait_for(|event| matches!(event, EngineEvent::Failed { id: 2, .. }));
    assert_eq!(rig.play_out().len() / 2, 4_410);
}

#[test]
fn follows_a_new_default_device_and_pauses_when_one_is_removed() {
    let mut rig = Rig::new(44_100);
    rig.engine
        .load(source(1, wav(44_100, 88_200, ramp(0)), "wav"), 0, true);
    rig.settle(10_000);
    rig.pull(4_410);

    let lose = |rig: &Rig, how| {
        let lost = rig.device.lock().unwrap().lost.clone().unwrap();
        lost.send(how).unwrap();
    };
    lose(&rig, Lost::Changed);
    rig.wait_for(|event| {
        matches!(
            event,
            EngineEvent::Position {
                position_ms: 100,
                ..
            }
        )
    });
    rig.settle(10_000);
    assert_eq!(left(&rig.pull(2)), [4_410, 4_411]);
    assert_eq!(rig.device.lock().unwrap().opened, 2);

    lose(&rig, Lost::Removed);
    rig.wait_for(|event| matches!(event, EngineEvent::Interrupted { .. }));
    let deadline = Instant::now() + PATIENCE;
    while rig.device.lock().unwrap().opened < 3 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(rig.engine.controls.is_paused());
}

#[test]
fn waits_for_a_device_without_failing_the_track() {
    let mut rig = Rig::new(44_100);
    rig.missing.store(true, Ordering::SeqCst);
    rig.engine
        .load(source(1, wav(44_100, 4_410, ramp(0)), "wav"), 0, true);
    rig.wait_for(|event| matches!(event, EngineEvent::Interrupted { message: Some(_) }));

    rig.missing.store(false, Ordering::SeqCst);
    rig.engine.play();
    assert_eq!(rig.play_out().len() / 2, 4_410);
}

#[test]
#[ignore = "benchmark: run with --release"]
fn bench_start_and_control_latency() {
    // Three minutes on disk, resampled for a 48 kHz device. Each half has its
    // own value, so the output shows where playback is.
    const RATE: u32 = 44_100;
    let file = tempfile::NamedTempFile::with_suffix(".wav").unwrap();
    let track = wav(RATE, RATE * 180, |frame| {
        if frame < RATE * 90 { 8_000 } else { -8_000 }
    });
    std::fs::write(file.path(), track).unwrap();
    let open = |id| Source {
        id,
        reader: Box::new(std::fs::File::open(file.path()).unwrap()),
        extension: Some("wav".into()),
        gain: 1.0,
        stream: None,
    };
    let rig = Rig::new(48_000);
    // Until the device, asking every 5 ms, is given what `wanted` describes.
    let heard = |what: &str, limit_ms: u64, wanted: &dyn Fn(f32) -> bool, start: Instant| {
        loop {
            std::thread::sleep(Duration::from_millis(5));
            if rig.pull(240).iter().any(|sample| wanted(*sample)) {
                break;
            }
            assert!(start.elapsed() < PATIENCE, "{what}: never heard");
        }
        let took = start.elapsed();
        println!("{what}: {took:?}");
        assert!(took < Duration::from_millis(limit_ms), "{what}: {took:?}");
    };

    let start = Instant::now();
    rig.engine.load(open(1), 0, true);
    heard("start a local track", 500, &|s| s > 0.1, start);
    rig.settle(4_800);

    let start = Instant::now();
    rig.engine.seek(100_000);
    heard("seek", 200, &|s| s < -0.1, start);

    let start = Instant::now();
    rig.engine.load(open(2), 0, true);
    heard("change track", 200, &|s| s > 0.1, start);
}

/// A download stood in for by two switches.
#[derive(Default)]
struct Arriving {
    here: std::sync::atomic::AtomicBool,
    cancelled: std::sync::atomic::AtomicBool,
}

impl Streamed for Arriving {
    fn ready(&self) -> bool {
        self.here.load(Ordering::SeqCst)
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}

#[test]
fn a_streamed_source_is_opened_once_it_arrives_and_given_up_when_replaced() {
    let mut rig = Rig::new(44_100);
    let download = std::sync::Arc::new(Arriving::default());
    let streamed = Source {
        stream: Some(download.clone()),
        ..source(1, wav(44_100, 4_410, ramp(0)), "wav")
    };
    rig.engine.load(streamed, 0, true);
    std::thread::sleep(Duration::from_millis(50));
    assert!(rig.events.try_recv().is_err(), "nothing has started");

    download.here.store(true, Ordering::SeqCst);
    rig.wait_for(ids(1));
    assert_eq!(rig.play_out().len() / 2, 4_410);

    let next = std::sync::Arc::new(Arriving::default());
    rig.engine.load(
        Source {
            stream: Some(next.clone()),
            ..source(2, wav(44_100, 10, ramp(0)), "wav")
        },
        0,
        true,
    );
    rig.engine
        .load(source(3, wav(44_100, 10, ramp(0)), "wav"), 0, true);
    assert!(next.cancelled.load(Ordering::SeqCst));
}
