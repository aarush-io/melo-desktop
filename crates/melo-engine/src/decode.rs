//! Turns an audio file into stereo `f32` frames at the file's own sample rate.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::{Error as SymphoniaError, SeekErrorKind};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

use crate::Error;

/// How far to step back when a seek inside the file's claimed length is refused.
const SEEK_BACKOFF_MS: u64 = 1_000;

/// Decodes one audio file, one packet at a time.
pub struct Decoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    sample_rate: u32,
    time_base: Option<TimeBase>,
    duration_frames: Option<u64>,
    /// Interleaved samples as the codec produced them.
    raw: Vec<f32>,
    /// The current block, always stereo.
    stereo: Vec<f32>,
    /// Frames to drop from the next blocks, to land exactly where a seek asked.
    skip_frames: u64,
    /// Set when a seek landed past the end of the file, so the track simply ends.
    past_end: bool,
}

impl Decoder {
    pub fn open(path: &Path) -> Result<Self, Error> {
        let file = File::open(path)?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(decode_error)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| Error::Decode("the file has no audio track".into()))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| Error::Decode("the audio track has no codec parameters".into()))?;
        let sample_rate = params
            .sample_rate
            .ok_or_else(|| Error::Decode("the audio track has no sample rate".into()))?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &AudioDecoderOptions::default().gapless(true))
            .map_err(decode_error)?;
        let track_id = track.id;
        let time_base = track.time_base;
        let duration_frames = track.num_frames;
        Ok(Self {
            format,
            decoder,
            track_id,
            sample_rate,
            time_base,
            duration_frames,
            raw: Vec::new(),
            stereo: Vec::new(),
            skip_frames: 0,
            past_end: false,
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Length of the track in milliseconds, when the container says.
    pub fn duration_ms(&self) -> Option<u64> {
        self.duration_frames
            .map(|frames| frames * 1000 / u64::from(self.sample_rate))
    }

    /// Decodes the next packet and returns its frames as interleaved stereo, or `None` at the end.
    pub fn next_block(&mut self) -> Result<Option<&[f32]>, Error> {
        if self.past_end {
            return Ok(None);
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => return Ok(None),
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(SymphoniaError::IoError(e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(None);
                }
                Err(e) => return Err(decode_error(e)),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let buf = match self.decoder.decode(&packet) {
                Ok(buf) => buf,
                // A damaged packet is skipped rather than ending the track.
                Err(SymphoniaError::DecodeError(e)) => {
                    tracing::debug!(error = e, "skipping a packet that failed to decode");
                    continue;
                }
                Err(e) => return Err(decode_error(e)),
            };
            let channels = buf.spec().channels().count().max(1);
            let frames = buf.frames();
            if frames == 0 {
                continue;
            }
            self.raw.resize(frames * channels, 0.0);
            buf.copy_to_slice_interleaved(&mut self.raw[..]);
            to_stereo(&self.raw, channels, &mut self.stereo);

            if self.skip_frames > 0 {
                let skip = (self.skip_frames as usize).min(frames);
                self.skip_frames -= skip as u64;
                self.stereo.drain(..skip * 2);
                if self.stereo.is_empty() {
                    continue;
                }
            }
            return Ok(Some(&self.stereo));
        }
    }

    /// Moves to `ms` from the start and returns the frame it landed on.
    ///
    /// A target after the end of the song just ends it. If the file claims to be longer than
    /// the point it will let us seek to, step back until a seek works, so the rest of the song
    /// is not thrown away because of a wrong length.
    pub fn seek(&mut self, ms: u64) -> Result<u64, Error> {
        let mut at = ms;
        let seeked = loop {
            let tried = self.format.seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from_millis_u64(at),
                    track_id: Some(self.track_id),
                },
            );
            match tried {
                Ok(seeked) => break seeked,
                Err(SymphoniaError::SeekError(SeekErrorKind::OutOfRange)) => {
                    match back_off(at, self.duration_ms()) {
                        Some(earlier) => at = earlier,
                        None => {
                            self.past_end = true;
                            return Ok(self.ms_to_frame(ms));
                        }
                    }
                }
                Err(e) => return Err(decode_error(e)),
            }
        };
        self.past_end = false;
        self.decoder.reset();
        // Land where the seek worked, which is earlier than asked for after a back-off.
        let target_frame = self.ms_to_frame(at);
        let actual_frame = self.ts_to_frame(seeked.actual_ts);
        self.skip_frames = target_frame.saturating_sub(actual_frame);
        Ok(target_frame.max(actual_frame))
    }

    fn ms_to_frame(&self, ms: u64) -> u64 {
        ms * u64::from(self.sample_rate) / 1000
    }

    fn ts_to_frame(&self, ts: Timestamp) -> u64 {
        let Some(tb) = self.time_base else {
            return ts.get().max(0) as u64;
        };
        let nanos = tb.calc_time_saturating(ts).as_nanos().max(0);
        (nanos * i128::from(self.sample_rate) / 1_000_000_000) as u64
    }
}

/// Mixes any channel layout down or up to interleaved stereo.
fn to_stereo(raw: &[f32], channels: usize, out: &mut Vec<f32>) {
    out.clear();
    match channels {
        1 => out.extend(raw.iter().flat_map(|&s| [s, s])),
        2 => out.extend_from_slice(raw),
        n => {
            // Keep front left and front right, which is what most surround files put first.
            for frame in raw.chunks_exact(n) {
                out.push(frame[0]);
                out.push(frame[1]);
            }
        }
    }
}

fn decode_error(e: SymphoniaError) -> Error {
    match e {
        SymphoniaError::IoError(io) => Error::Io(io),
        SymphoniaError::Unsupported(what) => Error::Unsupported(what.to_string()),
        other => Error::Decode(other.to_string()),
    }
}

/// Where to try next after the file refused a seek to `at` as out of range. A point inside the
/// length the file claims steps back a little, down to the very start; anything else is past
/// the end, and `None` says so.
fn back_off(at: u64, duration_ms: Option<u64>) -> Option<u64> {
    let inside = duration_ms.is_some_and(|d| at < d);
    (inside && at > 0).then_some(at.saturating_sub(SEEK_BACKOFF_MS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_becomes_stereo() {
        let mut out = Vec::new();
        to_stereo(&[0.1, 0.2], 1, &mut out);
        assert_eq!(out, vec![0.1, 0.1, 0.2, 0.2]);
    }

    #[test]
    fn surround_keeps_front_pair() {
        let mut out = Vec::new();
        to_stereo(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], 6, &mut out);
        assert_eq!(out, vec![1.0, 2.0]);
    }

    #[test]
    fn a_refused_seek_inside_the_length_steps_back() {
        assert_eq!(back_off(30_000, Some(214_000)), Some(29_000));
        assert_eq!(back_off(400, Some(214_000)), Some(0));
    }

    #[test]
    fn a_refused_seek_past_the_end_gives_up() {
        assert_eq!(back_off(214_000, Some(214_000)), None);
        assert_eq!(back_off(300_000, Some(214_000)), None);
        // Without a length there is no way to tell, so the track ends.
        assert_eq!(back_off(30_000, None), None);
        // Nothing earlier than the start to try.
        assert_eq!(back_off(0, Some(214_000)), None);
    }

    #[test]
    fn stepping_back_always_stops() {
        let mut at = 5_500;
        let mut tries = 0;
        while let Some(earlier) = back_off(at, Some(214_000)) {
            assert!(earlier < at);
            at = earlier;
            tries += 1;
        }
        assert_eq!((at, tries), (0, 6));
    }
}
