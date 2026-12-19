//! Melo's audio engine.
//!
//! A decode thread reads files with Symphonia, converts them to the device's rate and applies
//! the track's loudness gain. It holds two decks, the playing track and the next one, and runs
//! straight from one into the other, so albums play without gaps. The device callback only
//! copies ready blocks and applies the volume.
//!
//! The engine knows nothing about queues or libraries: it plays what it is told and reports
//! what it hears through [`EngineEvent`]s.

mod decode;
mod eq;
#[cfg(windows)]
mod exclusive;
mod loudness;
mod opus;
mod output;
mod remux;
mod render;
mod resample;
mod shared;
mod worker;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crossbeam_channel::{Sender, bounded, unbounded};

pub use decode::{Decoder, check_playable};
pub use eq::{EQ_BANDS_HZ, EQ_MAX_DB, EqSettings};
pub use loudness::{Loudness, analyze_loudness};
pub use remux::webm_opus_to_ogg;
pub use render::Renderer;

use shared::Shared;
use worker::{Cmd, Worker};

/// The longest crossfade, in ms.
pub const MAX_CROSSFADE_MS: u32 = 12_000;

/// Blocks waiting for the device. At 48 kHz and typical packet sizes this is well over a second.
const QUEUE_CHUNKS: usize = 48;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not read the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("could not decode the audio: {0}")]
    Decode(String),
    #[error("this format is not supported: {0}")]
    Unsupported(String),
    #[error("no audio output: {0}")]
    Output(String),
}

/// What to play.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackSource {
    /// The caller's id for the track; events carry it back.
    pub id: i64,
    pub path: PathBuf,
    /// Loudness correction in dB, 0 for none.
    pub gain_db: f32,
    /// The album, when known. Back-to-back songs from one album never crossfade, so an
    /// album that runs from song to song keeps doing so.
    pub album: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineEvent {
    /// A track became audible, either from a load or by running on from the one before.
    TrackStarted { id: i64 },
    /// The engine began decoding the prepared next track, ahead of when it is heard. This is
    /// the moment to prepare the track after it.
    NextTaken { id: i64 },
    /// The last loaded track finished and nothing was queued after it.
    Ended { id: i64 },
    /// A track could not be opened or stopped decoding early.
    TrackFailed { id: i64, message: String },
    /// Roughly four times a second while playing.
    Position { id: i64, position_ms: u64 },
    /// The audio device failed or could not be opened.
    OutputError { message: String },
}

pub(crate) type EventSink = Arc<dyn Fn(EngineEvent) + Send + Sync>;

pub struct Engine {
    cmd: Sender<Cmd>,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    monitor: Option<JoinHandle<()>>,
    output: Option<output::OutputHandle>,
}

impl Engine {
    /// Starts the engine on the system's default output device.
    ///
    /// When there is no device, the engine still starts and reports
    /// [`EngineEvent::OutputError`]; nothing is heard until a device appears.
    pub fn start(events: impl Fn(EngineEvent) + Send + Sync + 'static) -> Self {
        let events: EventSink = Arc::new(events);
        let (mut engine, renderer) = Self::build(48_000, events.clone());
        engine.output = Some(output::OutputHandle::spawn(
            renderer,
            engine.shared.clone(),
            engine.cmd.clone(),
            events,
        ));
        engine
    }

    /// Starts the engine without a device, for tests and offline rendering: the caller drives
    /// the returned [`Renderer`] at `rate`.
    pub fn start_manual(
        rate: u32,
        events: impl Fn(EngineEvent) + Send + Sync + 'static,
    ) -> (Self, Renderer) {
        Self::build(rate, Arc::new(events))
    }

    fn build(rate: u32, events: EventSink) -> (Self, Renderer) {
        let shared = Arc::new(Shared::new(rate));
        let (cmd_tx, cmd_rx) = unbounded();
        let (chunk_tx, chunk_rx) = bounded(QUEUE_CHUNKS);
        let (recycle_tx, recycle_rx) = bounded(QUEUE_CHUNKS * 2);
        let worker = Worker::new(cmd_rx, chunk_tx, recycle_rx, shared.clone(), events.clone());
        std::thread::Builder::new()
            .name("melo-decode".into())
            .spawn(move || worker.run())
            .expect("could not start the decode thread");
        let stop = Arc::new(AtomicBool::new(false));
        let monitor = {
            let shared = shared.clone();
            let stop = stop.clone();
            std::thread::Builder::new()
                .name("melo-engine-events".into())
                .spawn(move || monitor(shared, stop, events))
                .expect("could not start the engine event thread")
        };
        let renderer = Renderer::new(chunk_rx, recycle_tx, shared.clone());
        (
            Self {
                cmd: cmd_tx,
                shared,
                stop,
                monitor: Some(monitor),
                output: None,
            },
            renderer,
        )
    }

    /// Replaces whatever is loaded and starts at `start_ms`.
    pub fn load(&self, track: TrackSource, start_ms: u64, play: bool) {
        let epoch = self.new_epoch();
        self.shared.paused.store(!play, Ordering::Release);
        self.send(Cmd::Load {
            epoch,
            track,
            start_ms,
        });
    }

    /// Prepares the track that follows `after`, so it starts the instant `after` ends.
    ///
    /// The engine decodes a few seconds ahead of what you hear, so by the time this arrives it
    /// may already have moved past `after`; then the call does nothing. Answer
    /// [`EngineEvent::NextTaken`] with the track after that one.
    pub fn set_next(&self, after: i64, track: Option<TrackSource>) {
        self.send(Cmd::SetNext { after, track });
    }

    pub fn play(&self) {
        self.shared.paused.store(false, Ordering::Release);
    }

    pub fn pause(&self) {
        self.shared.paused.store(true, Ordering::Release);
    }

    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::Acquire)
    }

    pub fn stop(&self) {
        self.pause();
        let epoch = self.new_epoch();
        self.send(Cmd::Stop { epoch });
    }

    pub fn seek(&self, ms: u64) {
        let epoch = self.new_epoch();
        self.send(Cmd::Seek { epoch, ms });
    }

    /// Marks everything already queued as old, so the device stops hearing it at once.
    fn new_epoch(&self) -> u64 {
        self.shared.epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// 0 to 1, as a slider would give it.
    pub fn set_volume(&self, volume: f32) {
        self.shared.set_volume(volume);
    }

    pub fn position_ms(&self) -> u64 {
        self.shared.position_ms()
    }

    /// How long one song fades into the next, 0 for none. Songs still run on without a gap
    /// when it's 0. Applies from the next change of song.
    pub fn set_crossfade(&self, ms: u32) {
        self.shared
            .crossfade_ms
            .store(ms.min(MAX_CROSSFADE_MS), Ordering::Relaxed);
    }

    /// Asks for bit-perfect output: the device opened exclusively at each song's own rate, with
    /// no volume, gain, equalizer or crossfade. Windows only for now; elsewhere it does
    /// nothing. When the device refuses a rate, that song plays the usual way.
    pub fn set_bit_perfect(&self, on: bool) {
        self.shared.exclusive.store(on, Ordering::Relaxed);
    }

    /// Whether this system can play bit-perfect.
    pub fn bit_perfect_supported() -> bool {
        cfg!(windows)
    }

    /// Turns the equalizer on with these settings, or off with `None`. Heard at once.
    pub fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.shared.eq.set(eq);
    }

    /// Whether a device is open and taking audio.
    pub fn has_output(&self) -> bool {
        self.output.as_ref().is_some_and(|o| o.is_open())
    }

    /// How many times the device asked for audio that was not ready.
    pub fn underruns(&self) -> u64 {
        self.shared.underruns.load(Ordering::Relaxed)
    }

    fn send(&self, cmd: Cmd) {
        if self.cmd.send(cmd).is_err() {
            tracing::error!("the decode thread has stopped");
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(monitor) = self.monitor.take() {
            let _ = monitor.join();
        }
    }
}

/// Turns what the audio thread records into events.
fn monitor(shared: Arc<Shared>, stop: Arc<AtomicBool>, events: EventSink) {
    let mut last_seq = 0;
    let mut last_ended = 0;
    let mut last_position = u64::MAX;
    let mut tick = 0u32;
    while !stop.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(50));
        tick = tick.wrapping_add(1);
        let seq = shared.playing_seq.load(Ordering::Acquire);
        let id = shared.playing_id.load(Ordering::Acquire);
        if seq != last_seq {
            last_seq = seq;
            if seq != 0 {
                events(EngineEvent::TrackStarted { id });
            }
        }
        let ended = shared.ended_seq.load(Ordering::Acquire);
        if ended != last_ended {
            last_ended = ended;
            if ended != 0 {
                events(EngineEvent::Ended {
                    id: shared.ended_id.load(Ordering::Acquire),
                });
            }
        }
        if tick.is_multiple_of(5) && seq != 0 && !shared.paused.load(Ordering::Acquire) {
            let position_ms = shared.position_ms();
            if position_ms != last_position {
                last_position = position_ms;
                events(EngineEvent::Position { id, position_ms });
            }
        }
    }
}

#[cfg(test)]
mod tests;
