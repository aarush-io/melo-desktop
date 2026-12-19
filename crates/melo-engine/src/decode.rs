//! Turns an audio file into stereo `f32` frames at the file's own sample rate.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

use crate::Error;

/// A file on disk, whole or still downloading, as Symphonia reads it.
struct Source(melo_stream::Source);

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}

impl Seek for Source {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }
}

impl MediaSource for Source {
    fn is_seekable(&self) -> bool {
        // A download of unknown length can't be seeked from its end, so it's read straight through.
        self.0.len().is_some()
    }

    fn byte_len(&self) -> Option<u64> {
        // Symphonia looks for tags at the end of a file whose length it's given, which would
        // wait for the whole download. Formats that need the length seek to the end for it.
        match &self.0 {
            melo_stream::Source::File(_) => self.0.len(),
            melo_stream::Source::Growing(_) => None,
        }
    }
}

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
}

impl Decoder {
    pub fn open(path: &Path) -> Result<Self, Error> {
        // A song still downloading is read as it arrives, so it can start before it's all here.
        let source = Source(melo_stream::open(path)?);
        let mss = MediaSourceStream::new(Box::new(source), Default::default());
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
        let decoder = crate::opus::CODECS
            .make_audio_decoder(params, &AudioDecoderOptions::default().gapless(true))
            .map_err(decode_error)?;
        let track_id = track.id;
        let time_base = track.time_base;
        // MP4 and FLAC give the track's frame count; WebM only gives the whole file's duration.
        let duration_frames = track.num_frames.or_else(|| {
            let info = format.media_info();
            let nanos = info.time_base?.calc_duration(info.duration?)?.as_nanos();
            u64::try_from(nanos * i128::from(sample_rate) / 1_000_000_000).ok()
        });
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
    pub fn seek(&mut self, ms: u64) -> Result<u64, Error> {
        let target_frame = ms * u64::from(self.sample_rate) / 1000;
        let seeked = self
            .format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from_millis_u64(ms),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(decode_error)?;
        self.decoder.reset();
        let actual_frame = self.ts_to_frame(seeked.actual_ts);
        self.skip_frames = target_frame.saturating_sub(actual_frame);
        Ok(target_frame.max(actual_frame))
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

/// Opens the file and decodes its first moments, as playing it would. A file whose codec the
/// engine can't decode (such as HE-AAC labelled as plain AAC) fails here rather than when its
/// turn comes.
pub fn check_playable(path: &Path) -> Result<(), Error> {
    let mut decoder = Decoder::open(path)?;
    for _ in 0..4 {
        if decoder.next_block()?.is_none() {
            break;
        }
    }
    Ok(())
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
}
