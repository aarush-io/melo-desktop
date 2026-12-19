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

impl Deck {
    /// Output frames left before the end, when the file says how long it is.
    fn frames_left(&self, out_rate: u32) -> Option<u64> {
        let total = self.decoder.duration_ms()? * u64::from(out_rate) / 1000;
        Some(total.saturating_sub(self.out_frame))
    }
}

/// The song on its way out during a crossfade, mixed under the one coming in.
struct Fade {
    out: Deck,
    /// Its decoded frames waiting to be mixed, interleaved stereo.
    waiting: VecDeque<f32>,
    /// It has no more audio.
    drained: bool,
    /// Frames the fade lasts, and frames already mixed.
    length: u64,
    done: u64,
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
    fade: Option<Fade>,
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
            fade: None,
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
        // A load, seek or stop ends a crossfade where it is.
        self.fade = None;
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
        let in_rate = decoder.sample_rate();
        let out_rate = self.out_rate();
        tracing::info!(track = source.id, rate = in_rate, out_rate, "track opened");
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

    /// Decodes one block of the current deck, moving to the next deck at the end, or
    /// fading into it when a crossfade is set.
    fn produce(&mut self) {
        self.maybe_start_fade();
        let mut buf = self.recycle_rx.try_recv().unwrap_or_default();
        buf.clear();
        let epoch = self.epoch;
        let events = self.events.clone();
        let Some(deck) = self.current.as_mut() else {
            return;
        };
        let bit_perfect = self.shared.exclusive.load(Ordering::Relaxed);
        let finished = decode_block(deck, &mut buf, &events, bit_perfect);
        if let Some(fade) = self.fade.as_mut() {
            mix_fade(fade, &mut buf, &events);
            if fade.done >= fade.length || (fade.drained && fade.waiting.is_empty()) {
                self.fade = None;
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
                rate: deck.decoder.sample_rate(),
            });
            deck.out_frame += frames;
        }
        if finished {
            self.fade = None;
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
                    rate: 0,
                }),
            }
        }
    }

    /// Starts fading into the next song once the current one is within the crossfade of its
    /// end. From then on the next song is the one playing, with the old one under it.
    fn maybe_start_fade(&mut self) {
        let fade_ms = self.shared.crossfade_ms.load(Ordering::Relaxed);
        if fade_ms == 0 || self.fade.is_some() || self.shared.exclusive.load(Ordering::Relaxed) {
            return;
        }
        let (Some(current), Some(next)) = (self.current.as_ref(), self.next.as_ref()) else {
            return;
        };
        if current.source.album.is_some() && current.source.album == next.source.album {
            return;
        }
        let out_rate = self.out_rate();
        let fade_frames = u64::from(fade_ms) * u64::from(out_rate) / 1000;
        let Some(left) = current.frames_left(out_rate) else {
            return;
        };
        if left > fade_frames {
            return;
        }
        let out = self.current.take().expect("checked above");
        let next = self.next.take().expect("checked above");
        let id = next.source.id;
        self.current = Some(next);
        self.previous = None;
        self.fade = Some(Fade {
            out,
            waiting: VecDeque::new(),
            drained: false,
            length: left.max(1),
            done: 0,
        });
        (self.events)(EngineEvent::NextTaken { id });
    }
}

/// Decodes one block of `deck` into `buf`, resampled and with its gain, unless the output is
/// bit-perfect. Returns whether the deck has finished.
fn decode_block(
    deck: &mut Deck,
    buf: &mut Vec<f32>,
    events: &EventSink,
    bit_perfect: bool,
) -> bool {
    let finished = match deck.decoder.next_block() {
        Ok(Some(block)) => {
            deck.resampler.push(block, buf);
            false
        }
        Ok(None) => {
            deck.resampler.finish(buf);
            true
        }
        Err(e) => {
            tracing::warn!(track = deck.source.id, error = %e, "decoding stopped early");
            events(EngineEvent::TrackFailed {
                id: deck.source.id,
                message: e.to_string(),
            });
            deck.resampler.finish(buf);
            true
        }
    };
    if deck.gain != 1.0 && !bit_perfect {
        for s in buf.iter_mut() {
            *s *= deck.gain;
        }
    }
    finished
}

/// Mixes the outgoing song under `buf`, the incoming one, along equal-power curves, so the
/// loudness holds steady through the fade.
fn mix_fade(fade: &mut Fade, buf: &mut [f32], events: &EventSink) {
    let frames = buf.len() / 2;
    let mut scratch = Vec::new();
    while fade.waiting.len() < frames * 2 && !fade.drained {
        scratch.clear();
        fade.drained = decode_block(&mut fade.out, &mut scratch, events, false);
        fade.waiting.extend(scratch.iter().copied());
    }
    for i in 0..frames {
        let at = (fade.done + i as u64).min(fade.length) as f32 / fade.length as f32;
        let angle = at * std::f32::consts::FRAC_PI_2;
        let (gain_out, gain_in) = (angle.cos(), angle.sin());
        let (l, r) = match (fade.waiting.pop_front(), fade.waiting.pop_front()) {
            (Some(l), Some(r)) if at < 1.0 => (l * gain_out, r * gain_out),
            _ => (0.0, 0.0),
        };
        buf[i * 2] = buf[i * 2] * gain_in + l;
        buf[i * 2 + 1] = buf[i * 2 + 1] * gain_in + r;
    }
    fade.done += frames as u64;
}

pub(crate) fn db_to_gain(db: f32) -> f32 {
    if db == 0.0 {
        1.0
    } else {
        10f32.powf(db / 20.0)
    }
}
