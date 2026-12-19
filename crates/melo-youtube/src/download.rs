//! Downloading a stream to a file.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::http::Http;
use crate::{Error, Result};

/// YouTube slows down single requests for whole files, so large files come in parts.
const CHUNK: u64 = 10 * 1024 * 1024;

/// Downloads `url` to `dest`, through a temporary file so `dest` only ever holds a whole song.
///
/// `progress` gets the bytes so far and the total, when known. Every byte it counts is
/// already in the file, so a reader can play the song while it arrives. The download stops
/// with [`Error::Cancelled`] once `stop` says so.
pub(crate) fn download(
    http: &Http,
    url: &str,
    headers: &[(&str, &str)],
    content_length: Option<u64>,
    dest: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    stop: &dyn Fn() -> bool,
) -> Result<u64> {
    let part = part_path(dest);
    let result =
        fetch(http, url, headers, content_length, &part, progress, stop).and_then(|written| {
            fs::rename(&part, dest)?;
            Ok(written)
        });
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// Where [`download`] writes until the song is whole.
pub(crate) fn part_path(dest: &Path) -> PathBuf {
    dest.with_extension("part")
}

fn fetch(
    http: &Http,
    url: &str,
    headers: &[(&str, &str)],
    content_length: Option<u64>,
    part: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    stop: &dyn Fn() -> bool,
) -> Result<u64> {
    // Unbuffered: the copy already writes 64 KB at a time, and a reader must find on disk
    // every byte that progress has reported.
    let mut out = File::create(part)?;
    let mut written = 0u64;
    match content_length {
        Some(total) => {
            for (start, end) in chunks(total, CHUNK) {
                let ranged = with_range(url, start, end);
                let (_, mut body) = http.get_reader(&ranged, headers)?;
                let got = copy(&mut body, &mut out, stop, |n| {
                    progress(written + n, Some(total))
                })?;
                if got != end - start + 1 {
                    return Err(Error::Network(format!(
                        "YouTube sent {got} of {} bytes",
                        end - start + 1
                    )));
                }
                written += got;
            }
        }
        None => {
            let (total, mut body) = http.get_reader(url, headers)?;
            written = copy(&mut body, &mut out, stop, |n| progress(n, total))?;
            if total.is_some_and(|t| t != written) {
                return Err(Error::Network("the download stopped early".into()));
            }
        }
    }
    out.flush()?;
    if written == 0 {
        return Err(Error::Network("YouTube sent an empty stream".into()));
    }
    Ok(written)
}

fn copy(
    from: &mut impl Read,
    to: &mut impl Write,
    stop: &dyn Fn() -> bool,
    progress: impl Fn(u64),
) -> Result<u64> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        if stop() {
            return Err(Error::Cancelled);
        }
        let n = match from.read(&mut buf) {
            Ok(0) => return Ok(total),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::Network(e.to_string())),
        };
        to.write_all(&buf[..n])?;
        total += n as u64;
        progress(total);
    }
}

/// Inclusive byte ranges covering `total` bytes.
fn chunks(total: u64, size: u64) -> impl Iterator<Item = (u64, u64)> {
    (0..total)
        .step_by(size as usize)
        .map(move |start| (start, (start + size).min(total) - 1))
}

/// YouTube's stream servers take the range in the address, as its own players send it.
fn with_range(url: &str, start: u64, end: u64) -> String {
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}range={start}-{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_cover_every_byte_once() {
        let got: Vec<_> = chunks(25, 10).collect();
        assert_eq!(got, vec![(0, 9), (10, 19), (20, 24)]);
        assert_eq!(chunks(10, 10).collect::<Vec<_>>(), vec![(0, 9)]);
        assert_eq!(chunks(0, 10).count(), 0);
    }

    #[test]
    fn range_is_added_to_the_query() {
        assert_eq!(
            with_range("https://x.invalid/videoplayback?a=1", 0, 9),
            "https://x.invalid/videoplayback?a=1&range=0-9"
        );
    }

    #[test]
    fn copy_stops_when_cancelled() {
        let mut out = Vec::new();
        let r = copy(&mut &b"abc"[..], &mut out, &|| true, |_| {});
        assert!(matches!(r, Err(Error::Cancelled)));
    }
}
