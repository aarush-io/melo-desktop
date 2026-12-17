//! Streaming sample-rate conversion that keeps a track's exact length, so tracks still join
//! without a gap after resampling.

use audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Indexing, Resampler};

const CHANNELS: usize = 2;
const CHUNK: usize = 1024;

/// Converts interleaved stereo from one rate to another, a block at a time.
pub enum StreamResampler {
    /// Rates already match.
    Passthrough,
    Convert(Box<Converter>),
}

pub struct Converter {
    inner: Fft<f32>,
    from: u64,
    to: u64,
    pending: Vec<f32>,
    scratch: Vec<f32>,
    delay_left: usize,
    frames_in: u64,
    frames_out: u64,
}

impl StreamResampler {
    pub fn new(from: u32, to: u32) -> Self {
        if from == to {
            return Self::Passthrough;
        }
        match Fft::<f32>::new(
            from as usize,
            to as usize,
            CHUNK,
            CHANNELS,
            FixedSync::Input,
        ) {
            Ok(inner) => {
                let scratch = vec![0.0; inner.output_frames_max() * CHANNELS];
                let delay_left = inner.output_delay();
                Self::Convert(Box::new(Converter {
                    inner,
                    from: u64::from(from),
                    to: u64::from(to),
                    pending: Vec::with_capacity(CHUNK * CHANNELS * 2),
                    scratch,
                    delay_left,
                    frames_in: 0,
                    frames_out: 0,
                }))
            }
            Err(e) => {
                tracing::warn!(error = %e, from, to, "could not make a resampler, playing at the wrong speed");
                Self::Passthrough
            }
        }
    }

    /// Feeds input and appends whatever output is ready to `out`.
    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        match self {
            Self::Passthrough => out.extend_from_slice(input),
            Self::Convert(c) => {
                c.frames_in += (input.len() / CHANNELS) as u64;
                c.pending.extend_from_slice(input);
                while c.pending.len() >= c.inner.input_frames_next() * CHANNELS {
                    c.run(None, out);
                }
            }
        }
    }

    /// Flushes the tail, so the output holds exactly `input × ratio` frames.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let Self::Convert(c) = self else { return };
        let expected = (c.frames_in * c.to).div_ceil(c.from);
        let mut guard = 0;
        while c.frames_out < expected && guard < 64 {
            let have = c.pending.len() / CHANNELS;
            c.run(Some(have), out);
            guard += 1;
        }
        if c.frames_out > expected {
            let extra = (c.frames_out - expected) as usize * CHANNELS;
            out.truncate(out.len().saturating_sub(extra));
            c.frames_out = expected;
        }
    }
}

impl Converter {
    fn run(&mut self, partial: Option<usize>, out: &mut Vec<f32>) {
        let needed = self.inner.input_frames_next();
        let available = self.pending.len() / CHANNELS;
        let frames = available.min(needed);
        // The adapter must cover a full chunk even when only part of it is real audio.
        if self.pending.len() < needed * CHANNELS {
            self.pending.resize(needed * CHANNELS, 0.0);
        }
        let indexing = Indexing {
            input_offset: 0,
            output_offset: 0,
            partial_len: partial.map(|p| p.min(needed)),
            active_channels_mask: None,
        };
        let input = InterleavedSlice::new(&self.pending[..needed * CHANNELS], CHANNELS, needed)
            .expect("input buffer is sized for the chunk");
        let out_frames_max = self.scratch.len() / CHANNELS;
        let mut output = InterleavedSlice::new_mut(&mut self.scratch[..], CHANNELS, out_frames_max)
            .expect("scratch buffer is sized for the largest chunk");
        let produced = match self
            .inner
            .process_into_buffer(&input, &mut output, Some(&indexing))
        {
            Ok((_, produced)) => produced,
            Err(e) => {
                tracing::warn!(error = %e, "resampling failed for one block");
                0
            }
        };
        self.pending.drain(..frames * CHANNELS);
        // After a partial chunk the padding we added is not real input.
        if partial.is_some() {
            self.pending.clear();
        }
        let skip = self.delay_left.min(produced);
        self.delay_left -= skip;
        let kept = produced - skip;
        out.extend_from_slice(&self.scratch[skip * CHANNELS..produced * CHANNELS]);
        self.frames_out += kept as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frames: usize, rate: f32) -> Vec<f32> {
        (0..frames)
            .flat_map(|i| {
                let s = (i as f32 * 440.0 * std::f32::consts::TAU / rate).sin() * 0.5;
                [s, s]
            })
            .collect()
    }

    #[test]
    fn keeps_exact_length_across_odd_blocks() {
        let input = sine(44_100, 44_100.0);
        let mut r = StreamResampler::new(44_100, 48_000);
        let mut out = Vec::new();
        for block in input.chunks(1152 * 2) {
            r.push(block, &mut out);
        }
        r.finish(&mut out);
        assert_eq!(out.len() / 2, 48_000);
    }

    #[test]
    fn output_is_the_same_tone() {
        let input = sine(44_100, 44_100.0);
        let mut r = StreamResampler::new(44_100, 48_000);
        let mut out = Vec::new();
        r.push(&input, &mut out);
        r.finish(&mut out);
        let expected = sine(48_000, 48_000.0);
        // Skip the edges, where the filter rings.
        let worst = out[4_000..90_000]
            .iter()
            .zip(&expected[4_000..90_000])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(worst < 0.01, "largest difference {worst}");
    }

    #[test]
    fn same_rate_passes_through() {
        let mut r = StreamResampler::new(48_000, 48_000);
        let mut out = Vec::new();
        r.push(&[0.1, 0.2], &mut out);
        r.finish(&mut out);
        assert_eq!(out, vec![0.1, 0.2]);
    }
}
