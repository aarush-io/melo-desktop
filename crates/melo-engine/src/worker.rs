//! The decode thread. It keeps two decks: the track that is playing and the one that follows,
//! and moves from one to the other inside the same stream of chunks, so there is no gap.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crossbeam_channel::{Receiver, SendTimeoutError, Sender, TryRecvError};

use crate::decode::Decoder;
use crate::resample::StreamResampler;
use crate::shared::{Chunk, ChunkKind, Shared};
use crate::{EngineEvent, EventSink, TrackSource};

pub(crate) enum Cmd {
    Load {
        epoch: u64,
        track: TrackSource,
        start_ms: u64,
    },
    SetNext {
        after: i64,
        track: Option<TrackSource>,
    },
    Seek {
        epoch: u64,
        ms: u64,
    },
    Stop {
        epoch: u64,
    },
    OutputRate(u32),
}

struct Deck {
    seq: u64,
    source: TrackSource,
    decoder: Decoder,
    resampler: StreamResampler,
    gain: f32,
    /// Output frames sent so far, counted from the start of the track.
    out_frame: u64,
}

pub(crate) struct Worker {
    cmd_rx: Receiver<Cmd>,
    chunk_tx: Sender<Chunk>,
    recycle_rx: Receiver<Vec<f32>>,
    shared: Arc<Shared>,
    events: EventSink,
    next_seq: u64,
    current: Option<Deck>,
    next: Option<Deck>,
    /// The deck that just finished decoding. It may still be what you hear, so a seek can
    /// need it back.
    previous: Option<(u64, TrackSource)>,
    pending: VecDeque<Chunk>,
    /// The epoch stamped on new chunks. It moves only when a command that replaces the audio
    /// is handled, so blocks decoded before that are still marked old.
    epoch: u64,
}

impl Worker {
    pub fn new(
        cmd_rx: Receiver<Cmd>,
        chunk_tx: Sender<Chunk>,
        recycle_rx: Receiver<Vec<f32>>,
        shared: Arc<Shared>,
        events: EventSink,
    ) -> Self {
        Self {
            cmd_rx,
            chunk_tx,
            recycle_rx,
            shared,
            events,
            next_seq: 1,
            current: None,
            next: None,
            previous: None,
            pending: VecDeque::new(),
            epoch: 1,
        }
    }

    pub fn run(mut self) {
        loop {
            let busy = self.current.is_some() || !self.pending.is_empty();
            let cmd = if busy {
                match self.cmd_rx.try_recv() {
                    Ok(cmd) => Some(cmd),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match self.cmd_rx.recv() {
                    Ok(cmd) => Some(cmd),
                    Err(_) => return,
                }
            };
            if let Some(cmd) = cmd {
                self.handle(cmd);
                continue;
            }
            if let Some(chunk) = self.pending.pop_front() {
                match self.chunk_tx.send_timeout(chunk, Duration::from_millis(10)) {
                    Ok(()) => {}
                    Err(SendTimeoutError::Timeout(chunk)) => self.pending.push_front(chunk),
                    Err(SendTimeoutError::Disconnected(_)) => return,
                }
                continue;
            }
            self.produce();
        }
    }

    fn out_rate(&self) -> u32 {
        self.shared.out_rate.load(Ordering::Relaxed)
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Load {
                epoch,
                track,
                start_ms,
            } => {
                self.flush(epoch);
                self.next = None;
                self.previous = None;
                let seq = self.take_seq();
                self.current = self.open(track, seq, start_ms);
            }
            Cmd::SetNext { after, track } => {
                // Only for the deck being decoded now; a late call about a track the worker
                // already finished must not put that track's successor in again.
                if self.current.as_ref().map(|d| d.source.id) != Some(after) {
                    return;
                }
                self.next = track.and_then(|s| {
                    let seq = self.take_seq();
                    self.open(s, seq, 0)
                });
            }
            Cmd::Seek { epoch, ms } => self.seek(epoch, ms),
            Cmd::Stop { epoch } => {
                self.flush(epoch);
                self.current = None;
                self.next = None;
                self.previous = None;
                self.shared.playing_seq.store(0, Ordering::Release);
                self.shared.position_frames.store(0, Ordering::Release);
            }
            Cmd::OutputRate(rate) => {
                let old = self.shared.out_rate.swap(rate, Ordering::AcqRel);
                if old != rate && self.current.is_some() {
                    let ms = self.shared.position_ms() * u64::from(old) / u64::from(rate.max(1));
                    let epoch = self.shared.epoch.fetch_add(1, Ordering::AcqRel) + 1;
                    self.seek(epoch, ms);
                }
                if let Some(next) = self.next.take() {
                    let seq = next.seq;
                    self.next = self.open(next.source, seq, 0);
                }
            }
        }
    }

    fn take_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        seq
    }

    /// Throws away everything queued for the audio thread. The control side has already moved
    /// the shared epoch, so the audio thread drops what it still holds.
    fn flush(&mut self, epoch: u64) {
        self.epoch = self.epoch.max(epoch);
        self.pending.clear();
    }

    fn open(&mut self, source: TrackSource, seq: u64, start_ms: u64) -> Option<Deck> {
        let mut decoder = match Decoder::open(&source.path) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(track = source.id, path = %source.path.display(), error = %e, "could not open a track");
                (self.events)(EngineEvent::TrackFailed {
                    id: source.id,
                    message: e.to_string(),
                });
                return None;
            }
        };
        if let Some(duration_ms) = decoder.duration_ms() {
            (self.events)(EngineEvent::Duration {
                id: source.id,
                duration_ms,
            });
        }
        let in_rate = decoder.sample_rate();
        let out_rate = self.out_rate();
        let mut out_frame = 0;
        if start_ms > 0 {
            match decoder.seek(start_ms) {
                Ok(frame) => out_frame = frame * u64::from(out_rate) / u64::from(in_rate.max(1)),
                Err(e) => {
                    tracing::warn!(track = source.id, error = %e, "could not start mid-track")
                }
            }
        }
        Some(Deck {
            seq,
            gain: db_to_gain(source.gain_db),
            source,
            decoder,
            resampler: StreamResampler::new(in_rate, out_rate),
            out_frame,
        })
    }

    fn seek(&mut self, epoch: u64, ms: u64) {
        let playing = self.shared.playing_seq.load(Ordering::Acquire);
        let current_seq = self.current.as_ref().map(|d| d.seq);
        if let Some((prev_seq, prev_source)) = self.previous.clone()
            && playing == prev_seq
            && current_seq != Some(prev_seq)
        {
            // What you hear is the track the worker already finished; bring it back and put the
            // following track back at its start.
            if let Some(cur) = self.current.take() {
                self.next = self.open(cur.source, cur.seq, 0);
            }
            self.current = self.open(prev_source, prev_seq, 0);
            self.previous = None;
        }
        self.flush(epoch);
        let Some(deck) = self.current.as_mut() else {
            return;
        };
        match deck.decoder.seek(ms) {
            Ok(frame) => {
                let out_rate = self.shared.out_rate.load(Ordering::Relaxed);
                let in_rate = deck.decoder.sample_rate();
                deck.resampler = StreamResampler::new(in_rate, out_rate);
                deck.out_frame = frame * u64::from(out_rate) / u64::from(in_rate.max(1));
                self.shared
                    .position_frames
                    .store(deck.out_frame, Ordering::Release);
            }
            Err(e) => tracing::warn!(track = deck.source.id, error = %e, "seek failed"),
        }
    }

    /// Decodes one block of the current deck, moving to the next deck at the end.
    fn produce(&mut self) {
        let mut buf = self.recycle_rx.try_recv().unwrap_or_default();
        buf.clear();
        let epoch = self.epoch;
        let Some(deck) = self.current.as_mut() else {
            return;
        };
        let finished = match deck.decoder.next_block() {
            Ok(Some(block)) => {
                deck.resampler.push(block, &mut buf);
                false
            }
            Ok(None) => {
                deck.resampler.finish(&mut buf);
                true
            }
            Err(e) => {
                tracing::warn!(track = deck.source.id, error = %e, "decoding stopped early");
                (self.events)(EngineEvent::TrackFailed {
                    id: deck.source.id,
                    message: e.to_string(),
                });
                deck.resampler.finish(&mut buf);
                true
            }
        };
        if deck.gain != 1.0 {
            for s in &mut buf {
                *s *= deck.gain;
            }
        }
        if !buf.is_empty() {
            let frames = (buf.len() / 2) as u64;
            self.pending.push_back(Chunk {
                epoch,
                seq: deck.seq,
                track_id: deck.source.id,
                start_frame: deck.out_frame,
                samples: buf,
                kind: ChunkKind::Audio,
            });
            deck.out_frame += frames;
        }
        if finished {
            let done = self.current.take().expect("current deck was checked above");
            self.previous = Some((done.seq, done.source.clone()));
            match self.next.take() {
                Some(next) => {
                    let id = next.source.id;
                    self.current = Some(next);
                    (self.events)(EngineEvent::NextTaken { id });
                }
                None => self.pending.push_back(Chunk {
                    epoch,
                    seq: done.seq,
                    track_id: done.source.id,
                    start_frame: done.out_frame,
                    samples: Vec::new(),
                    kind: ChunkKind::End,
                }),
            }
        }
    }
}

pub(crate) fn db_to_gain(db: f32) -> f32 {
    if db == 0.0 {
        1.0
    } else {
        10f32.powf(db / 20.0)
    }
}
