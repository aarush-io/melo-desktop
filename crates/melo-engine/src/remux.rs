//! Moves Opus out of WebM into an Ogg file, without decoding it. WebM can't hold the tags a
//! saved song needs (title, artist, cover, lyrics), and Ogg Opus can.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::Error;

/// Writes the Opus in the WebM file `src` to `dst` as Ogg Opus, packet for packet.
pub fn webm_opus_to_ogg(src: &Path, dst: &Path) -> Result<(), Error> {
    let file = File::open(src)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("webm");
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|e| Error::Decode(e.to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| Error::Decode("the file has no audio track".into()))?;
    let track_id = track.id;
    let head = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .and_then(|p| p.extra_data.clone())
        .filter(|h| h.starts_with(b"OpusHead"))
        .ok_or_else(|| Error::Decode("the file isn't Opus".into()))?;

    let mut out = Ogg::new(BufWriter::new(File::create(dst)?), serial(src));
    out.page(&[&head], 0, FIRST)?;
    out.page(&[&tags_header()], 0, 0)?;

    // Packets go out a page at a time, each page about a second of audio, stamped with the
    // samples (at 48 kHz, counting the pre-skip) finished by its last packet.
    let mut granule: u64 = 0;
    let mut held: Vec<Box<[u8]>> = Vec::new();
    let mut held_samples = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(e) => return Err(Error::Decode(e.to_string())),
        };
        if packet.track_id != track_id || packet.data.is_empty() {
            continue;
        }
        let samples = packet_samples(&packet.data);
        if !held.is_empty() && (held_samples + samples > 48_000 || held.len() >= 200) {
            let parts: Vec<&[u8]> = held.iter().map(|p| &p[..]).collect();
            out.page(&parts, granule, 0)?;
            held.clear();
            held_samples = 0;
        }
        granule += samples;
        held_samples += samples;
        held.push(packet.data);
    }
    let parts: Vec<&[u8]> = held.iter().map(|p| &p[..]).collect();
    out.page(&parts, granule, LAST)?;
    out.finish()
}

const FIRST: u8 = 0x02;
const LAST: u8 = 0x04;

/// An Opus comment header with no comments; the tagger fills it in.
fn tags_header() -> Vec<u8> {
    let vendor = b"Melo";
    let mut v = b"OpusTags".to_vec();
    v.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    v.extend_from_slice(vendor);
    v.extend_from_slice(&0u32.to_le_bytes());
    v
}

/// The samples one Opus packet holds at 48 kHz, from its table-of-contents byte (RFC 6716, 3.1).
pub(crate) fn packet_samples(packet: &[u8]) -> u64 {
    let Some(&toc) = packet.first() else { return 0 };
    let config = toc >> 3;
    let frame: u64 = match config {
        0..=11 => [480, 960, 1920, 2880][usize::from(config % 4)],
        12..=15 => [480, 960][usize::from(config % 2)],
        _ => [120, 240, 480, 960][usize::from(config % 4)],
    };
    let frames: u64 = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => packet.get(1).map_or(0, |b| u64::from(b & 0x3f)),
    };
    frame * frames
}

/// A stream serial number that differs between files.
fn serial(path: &Path) -> u32 {
    path.to_string_lossy().bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// Writes Ogg pages for one logical stream.
struct Ogg<W: Write> {
    out: W,
    serial: u32,
    sequence: u32,
}

impl<W: Write> Ogg<W> {
    fn new(out: W, serial: u32) -> Self {
        Self {
            out,
            serial,
            sequence: 0,
        }
    }

    /// Writes `packets` on one or more pages. Every page that a packet finishes on carries
    /// `granule`; a page where none finishes carries -1, as the format asks.
    fn page(&mut self, packets: &[&[u8]], granule: u64, flags: u8) -> Result<(), Error> {
        // Lacing values for all the packets, then cut into pages of at most 255 segments.
        let mut lacing: Vec<(u8, bool)> = Vec::new();
        for packet in packets {
            let mut left = packet.len();
            loop {
                let take = left.min(255);
                left -= take;
                let ends = take < 255;
                lacing.push((take as u8, ends));
                if ends {
                    break;
                }
            }
        }
        let body: Vec<u8> = packets.concat();
        let mut at = 0;
        let mut continued = false;
        let chunks: Vec<&[(u8, bool)]> = lacing.chunks(255).collect();
        for (i, segments) in chunks.iter().enumerate() {
            let size: usize = segments.iter().map(|(n, _)| usize::from(*n)).sum();
            let last_chunk = i + 1 == chunks.len();
            let finishes = segments.iter().any(|(_, ends)| *ends);
            let mut flag = if continued { 0x01 } else { 0 };
            if i == 0 {
                flag |= flags & FIRST;
            }
            if last_chunk {
                flag |= flags & LAST;
            }
            let page_granule = if finishes { granule } else { u64::MAX };
            let mut page = Vec::with_capacity(27 + segments.len() + size);
            page.extend_from_slice(b"OggS");
            page.push(0);
            page.push(flag);
            page.extend_from_slice(&page_granule.to_le_bytes());
            page.extend_from_slice(&self.serial.to_le_bytes());
            page.extend_from_slice(&self.sequence.to_le_bytes());
            page.extend_from_slice(&[0; 4]);
            page.push(segments.len() as u8);
            page.extend(segments.iter().map(|(n, _)| *n));
            page.extend_from_slice(&body[at..at + size]);
            let crc = crc32(&page);
            page[22..26].copy_from_slice(&crc.to_le_bytes());
            self.out.write_all(&page)?;
            self.sequence += 1;
            at += size;
            continued = !segments.last().is_some_and(|(_, ends)| *ends);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<(), Error> {
        self.out.flush()?;
        Ok(())
    }
}

/// Ogg's CRC-32: polynomial 0x04c11db7, not reflected, starting from zero.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in data {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opus_packet_lengths() {
        // CELT 20 ms, one frame.
        assert_eq!(packet_samples(&[31 << 3]), 960);
        // SILK 60 ms, two frames.
        assert_eq!(packet_samples(&[(3 << 3) | 1]), 5760);
        // Hybrid 10 ms, a counted three frames.
        assert_eq!(packet_samples(&[(12 << 3) | 3, 3]), 1440);
        assert_eq!(packet_samples(&[]), 0);
    }

    #[test]
    fn crc_matches_the_ogg_reference() {
        // Ogg uses the plain, unreflected polynomial.
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(&[0x00]), 0);
        assert_eq!(crc32(&[0x01]), 0x04c1_1db7);
    }
}
