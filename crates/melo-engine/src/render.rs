//! The audio-thread side: pulls ready chunks and writes them to the device buffer.
//!
//! Nothing here blocks or allocates in normal running, so it is safe to call from the
//! device callback.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};

use crate::eq::Equalizer;
use crate::shared::{Chunk, ChunkKind, Shared};

/// Feeds the output device. One exists per open output stream.
pub struct Renderer {
    rx: Receiver<Chunk>,
    recycle: Sender<Vec<f32>>,
    shared: Arc<Shared>,
    cur: Option<Chunk>,
    /// Index into `cur.samples`.
    pos: usize,
    eq: Equalizer,
}

impl Renderer {
    pub(crate) fn new(rx: Receiver<Chunk>, recycle: Sender<Vec<f32>>, shared: Arc<Shared>) -> Self {
        Self {
            rx,
            recycle,
            shared,
            cur: None,
            pos: 0,
            eq: Equalizer::new(),
        }
    }

    /// A second renderer on the same queue, for when the device has to be reopened.
    pub(crate) fn fork(&self) -> Self {
        Self::new(self.rx.clone(), self.recycle.clone(), self.shared.clone())
    }

    /// Fills `out` (interleaved, `channels` wide) and returns how many frames held music.
    pub fn render(&mut self, out: &mut [f32], channels: usize) -> usize {
        self.render_inner(out, channels, None)
    }

    /// Like [`render`](Self::render), but waits up to `wait` for each missing chunk. For tests
    /// and offline rendering, never for a device callback.
    pub fn render_waiting(&mut self, out: &mut [f32], channels: usize, wait: Duration) -> usize {
        self.render_inner(out, channels, Some(wait))
    }

    fn render_inner(&mut self, out: &mut [f32], channels: usize, wait: Option<Duration>) -> usize {
        let channels = channels.max(1);
        let frames = out.len() / channels;
        if self.shared.paused.load(Ordering::Acquire) {
            out.fill(0.0);
            return 0;
        }
        let epoch = self.shared.epoch.load(Ordering::Acquire);
        if self.cur.as_ref().is_some_and(|c| c.epoch < epoch) {
            self.drop_current();
        }
        let out_rate = self.shared.out_rate.load(Ordering::Relaxed);
        // Bit-perfect output passes the samples through untouched.
        let bit_perfect = self.shared.exclusive_open.load(Ordering::Acquire);
        let volume = if bit_perfect {
            1.0
        } else {
            self.shared.volume()
        };
        self.eq.update(&self.shared.eq, out_rate);
        let mut written = 0;
        while written < frames {
            if !self.ensure_chunk(epoch, wait) {
                break;
            }
            let chunk = self.cur.as_ref().expect("ensure_chunk left a chunk");
            // A track at another rate waits, silent, while the device switches to its rate.
            if bit_perfect && chunk.rate != out_rate {
                break;
            }
            let available = (chunk.samples.len() - self.pos) / 2;
            let take = available.min(frames - written);
            for i in 0..take {
                let (l, r) = (
                    chunk.samples[self.pos + i * 2],
                    chunk.samples[self.pos + i * 2 + 1],
                );
                let (l, r) = if bit_perfect {
                    (l, r)
                } else {
                    self.eq.process(l, r)
                };
                let (l, r) = (l * volume, r * volume);
                let frame = &mut out[(written + i) * channels..(written + i + 1) * channels];
                if channels == 1 {
                    frame[0] = ((l + r) * 0.5).clamp(-1.0, 1.0);
                } else {
                    frame[0] = l.clamp(-1.0, 1.0);
                    frame[1] = r.clamp(-1.0, 1.0);
                    frame[2..].fill(0.0);
                }
            }
            self.pos += take * 2;
            written += take;
            self.shared
                .position_frames
                .store(chunk.start_frame + (self.pos / 2) as u64, Ordering::Release);
        }
        if written < frames {
            out[written * channels..].fill(0.0);
            if self.shared.playing_seq.load(Ordering::Acquire) != 0
                && self.shared.ended_seq.load(Ordering::Acquire)
                    != self.shared.playing_seq.load(Ordering::Acquire)
            {
                self.shared.underruns.fetch_add(1, Ordering::Relaxed);
            }
        }
        written
    }

    /// Makes sure `cur` has samples left, moving to the next chunk when needed.
    fn ensure_chunk(&mut self, epoch: u64, wait: Option<Duration>) -> bool {
        loop {
            if let Some(cur) = &self.cur
                && self.pos < cur.samples.len()
            {
                return true;
            }
            self.drop_current();
            let next = match wait {
                Some(wait) => self.rx.recv_timeout(wait).ok(),
                None => self.rx.try_recv().ok(),
            };
            let Some(chunk) = next else { return false };
            if chunk.epoch < epoch {
                let _ = self.recycle.try_send(chunk.samples);
                continue;
            }
            match chunk.kind {
                ChunkKind::End => {
                    self.shared
                        .ended_id
                        .store(chunk.track_id, Ordering::Release);
                    self.shared.ended_seq.store(chunk.seq, Ordering::Release);
                    let _ = self.recycle.try_send(chunk.samples);
                }
                ChunkKind::Audio => {
                    self.shared.track_rate.store(chunk.rate, Ordering::Relaxed);
                    if self.shared.playing_seq.load(Ordering::Acquire) != chunk.seq {
                        self.shared
                            .playing_id
                            .store(chunk.track_id, Ordering::Release);
                        self.shared.playing_seq.store(chunk.seq, Ordering::Release);
                    }
                    self.pos = 0;
                    self.cur = Some(chunk);
                }
            }
        }
    }

    fn drop_current(&mut self) {
        if let Some(chunk) = self.cur.take() {
            let _ = self.recycle.try_send(chunk.samples);
        }
        self.pos = 0;
    }
}
