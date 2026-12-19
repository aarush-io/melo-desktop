//! Turns an audio file into stereo `f32` frames at the file's own sample rate.

use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase, Timestamp};

use crate::Error;

/// How late a seek may land before it's tried again from earlier: a block or two.
const SEEK_SLACK_MS: u64 = 50;

/// A file on disk, whole or still downloading, as Symphonia reads it.
struct Source {
    file: melo_stream::Source,
    /// Read straight through from the start, without jumping ahead. See [`Decoder::open`].
    in_order: bool,
}

impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.file.read(buf)
    }
}

impl Seek for Source {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.file.seek(pos)
    }
}

impl MediaSource for Source {
    fn is_seekable(&self) -> bool {
        // A download of unknown length can't be seeked from its end, so it's read straight through.
        !self.in_order && self.file.len().is_some()
    }

    fn byte_len(&self) -> Option<u64> {
        // Symphonia looks for tags at the end of a file whose length it's given, which would
        // wait for the whole download. Formats that need the length seek to the end for it.
        match &self.file {
            melo_stream::Source::File(_) => self.file.len(),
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
    path: PathBuf,
    /// Read in order, without jumping ahead: see [`Decoder::open`].
    in_order: bool,
    /// Has read to the end of the file.
    ended: bool,
}

impl Decoder {
    /// Opens `path`. A song still downloading is read as it arrives, so it can start before
    /// it's all here.
    ///
    /// A WebM file may keep its seek index (cues) at the end, and Symphonia jumps there when
    /// it opens one, which would wait for the whole download. So a WebM still downloading is
    /// read in order, without jumping ahead; a seek opens it again and reads forward, with
    /// the index once the download is done.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let file = melo_stream::open(path)?;
        let is_webm = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("webm"));
        let in_order = is_webm && matches!(file, melo_stream::Source::Growing(_));
        let source = Source { file, in_order };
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
            path: path.to_path_buf(),
            in_order,
            ended: false,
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
        if self.ended {
            return Ok(None);
        }
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    self.ended = true;
                    return Ok(None);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(SymphoniaError::IoError(e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    self.ended = true;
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

    /// Moves to `ms` from the start and returns the frame it landed on. At or past the end,
    /// the track simply has nothing more to give.
    pub fn seek(&mut self, ms: u64) -> Result<u64, Error> {
        let rate = u64::from(self.sample_rate);
        if let Some(length) = self.duration_frames
            && ms * rate / 1000 >= length
        {
            self.ended = true;
            self.skip_frames = 0;
            return Ok(length);
        }
        if self.in_order || self.ended {
            // Read in order, it can only seek forward from where it is; and Symphonia's MP4
            // and WebM readers can't always seek back from the end. Start from the top.
            *self = Self::open(&self.path)?;
        }
        let first = match self.seek_here(ms, ms) {
            Ok(frame) => return Ok(frame),
            Err(e) => e,
        };
        // Symphonia can't always seek from where it is, such as from the end of a WebM file,
        // or back in a file that finished downloading while it was read; nor to a time after
        // the last entry in a WebM index, which covers a song's last seconds. So open the
        // file afresh and ask for earlier times, further back each time, then decode forward
        // to the point.
        tracing::debug!(error = %first, "seeking again from earlier in a freshly opened file");
        let mut back = 0;
        loop {
            *self = Self::open(&self.path)?;
            let ask = ms.saturating_sub(back);
            if ask == 0 {
                self.skip_frames = ms * rate / 1000;
                return Ok(self.skip_frames);
            }
            if let Ok(frame) = self.seek_here(ask, ms) {
                return Ok(frame);
            }
            back = (back * 2).max(1_000);
        }
    }

    /// Seeks the reader to `ask` and sets up decoding to drop frames up to `ms`.
    fn seek_here(&mut self, ask: u64, ms: u64) -> Result<u64, Error> {
        let rate = u64::from(self.sample_rate);
        let target_frame = ms * rate / 1000;
        let late_ms = |actual_frame: u64| actual_frame.saturating_sub(target_frame) * 1000 / rate;
        let mut actual_frame = self.seek_format(ask)?;
        // Symphonia's seeks through some WebM indexes land at the end of the cluster holding
        // the asked-for time, and leave the reader landing there for every later seek too.
        // So when a seek lands late, open the file afresh and ask for an earlier time,
        // further back each time, until it lands before the point; decoding then skips
        // forward to the exact frame.
        let mut step = late_ms(actual_frame);
        while step > SEEK_SLACK_MS {
            let earlier = ask.saturating_sub(step);
            *self = Self::open(&self.path)?;
            actual_frame = self.seek_format(earlier)?;
            if late_ms(actual_frame) <= SEEK_SLACK_MS || earlier == 0 {
                break;
            }
            step *= 2;
        }
        self.decoder.reset();
        self.skip_frames = target_frame.saturating_sub(actual_frame);
        Ok(target_frame.max(actual_frame))
    }

    /// Asks the format reader to seek, and returns the frame it landed on.
    fn seek_format(&mut self, ms: u64) -> Result<u64, Error> {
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
        Ok(self.ts_to_frame(seeked.actual_ts))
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
