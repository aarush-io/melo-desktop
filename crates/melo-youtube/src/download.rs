//! Downloading a stream to a file.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::http::Http;
use crate::{Error, Result};

/// YouTube slows down single requests for whole files, so large files come in parts.
const CHUNK: u64 = 10 * 1024 * 1024;

/// Downloads `url` to `dest`, through a temporary file so `dest` only ever holds a whole song.
///
/// `progress` gets the bytes so far and the total, when known.
pub(crate) fn download(
    http: &Http,
    url: &str,
    headers: &[(&str, &str)],
    content_length: Option<u64>,
    dest: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<u64> {
    let part = dest.with_extension("part");
    let result =
        fetch(http, url, headers, content_length, &part, progress, cancel).and_then(|written| {
            fs::rename(&part, dest)?;
            Ok(written)
        });
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn fetch(
    http: &Http,
    url: &str,
    headers: &[(&str, &str)],
    content_length: Option<u64>,
    part: &Path,
    progress: &dyn Fn(u64, Option<u64>),
    cancel: &AtomicBool,
) -> Result<u64> {
    let mut out = BufWriter::new(File::create(part)?);
    let mut written = 0u64;
    match content_length {
        Some(total) => {
            for (start, end) in chunks(total, CHUNK) {
                let ranged = with_range(url, start, end);
                let (_, mut body) = http.get_reader(&ranged, headers)?;
                let got = copy(&mut body, &mut out, cancel, |n| {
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
            written = copy(&mut body, &mut out, cancel, |n| progress(n, total))?;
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
    cancel: &AtomicBool,
    progress: impl Fn(u64),
) -> Result<u64> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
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
        let cancel = AtomicBool::new(true);
        let mut out = Vec::new();
        let r = copy(&mut &b"abc"[..], &mut out, &cancel, |_| {});
        assert!(matches!(r, Err(Error::Cancelled)));
    }
}
