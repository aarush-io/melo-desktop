//! State shared between the control side, the decode worker and the audio thread.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChunkKind {
    Audio,
    /// Nothing follows this track: playback has reached the end of what was loaded.
    End,
}

/// A block of decoded, resampled, gain-adjusted stereo audio.
pub(crate) struct Chunk {
    /// Chunks from before the latest load, seek or stop are thrown away.
    pub epoch: u64,
    /// Which play of a track this is; every load and every gapless move gets a new one.
    pub seq: u64,
    pub track_id: i64,
    /// Output frame, counted from the start of the track, where this chunk begins.
    pub start_frame: u64,
    pub samples: Vec<f32>,
    pub kind: ChunkKind,
    /// The track's own sample rate, which bit-perfect output switches the device to.
    pub rate: u32,
}

pub(crate) struct Shared {
    pub epoch: AtomicU64,
    pub paused: AtomicBool,
    volume_bits: AtomicU32,
    pub out_rate: AtomicU32,
    pub playing_seq: AtomicU64,
    pub playing_id: AtomicI64,
    pub position_frames: AtomicU64,
    pub ended_seq: AtomicU64,
    pub ended_id: AtomicI64,
    pub underruns: AtomicU64,
    pub eq: crate::eq::EqControl,
    pub crossfade_ms: AtomicU32,
    /// Bit-perfect output is asked for: no gain, crossfade, volume or equalizer.
    pub exclusive: AtomicBool,
    /// A bit-perfect stream is open, at `out_rate`.
    pub exclusive_open: AtomicBool,
    /// The sample rate of the track the device is playing, for bit-perfect output to follow.
    pub track_rate: AtomicU32,
}

impl Shared {
    pub fn new(out_rate: u32) -> Self {
        Self {
            epoch: AtomicU64::new(1),
            paused: AtomicBool::new(true),
            volume_bits: AtomicU32::new(1.0f32.to_bits()),
            out_rate: AtomicU32::new(out_rate),
            playing_seq: AtomicU64::new(0),
            playing_id: AtomicI64::new(0),
            position_frames: AtomicU64::new(0),
            ended_seq: AtomicU64::new(0),
            ended_id: AtomicI64::new(0),
            underruns: AtomicU64::new(0),
            eq: crate::eq::EqControl::new(),
            crossfade_ms: AtomicU32::new(0),
            exclusive: AtomicBool::new(false),
            exclusive_open: AtomicBool::new(false),
            track_rate: AtomicU32::new(0),
        }
    }

    /// The gain the audio thread applies, already shaped for the ear.
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    /// Takes a slider value from 0 to 1. Loudness follows a curve, so the slider feels even.
    pub fn set_volume(&self, slider: f32) {
        let v = slider.clamp(0.0, 1.0);
        self.volume_bits
            .store((v * v * v).to_bits(), Ordering::Relaxed);
    }

    pub fn position_ms(&self) -> u64 {
        let rate = u64::from(self.out_rate.load(Ordering::Relaxed).max(1));
        self.position_frames.load(Ordering::Acquire) * 1000 / rate
    }
}
