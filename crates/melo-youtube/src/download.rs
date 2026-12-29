//! Downloading a stream to a file.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

/// When a stream address that opens late is tried, counted from when YouTube gave it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Opening {
    /// The first try.
    pub first: Duration,
    /// How long to leave between tries.
    pub every: Duration,
    /// After this, a refusal is taken as final.
    pub give_up: Duration,
}

/// YouTube's addresses opened 3 to 4 seconds after they were given when measured in December
/// 2026, however long the ad was.
pub(crate) const AFTER_AD: Opening = Opening {
    first: Duration::from_secs(3),
    every: Duration::from_millis(500),
    give_up: Duration::from_secs(10),
};

/// Waits until `url`, given at `given`, can be downloaded. When YouTube puts an ad before a
/// song, it answers HTTP 403 for the song until a few seconds have passed. Melo waits that
/// time out by asking for the first bytes. Any other answer ends the wait.
pub(crate) fn wait_until_open(
    http: &Http,
    url: &str,
    headers: &[(&str, &str)],
    given: Instant,
    opening: Opening,
    stop: &dyn Fn() -> bool,
) -> Result<()> {
    let first_bytes = with_range(url, 0, 1);
    let mut next = given + opening.first;
    loop {
        // In short steps, so skipping to another song doesn't wait.
        while Instant::now() < next {
            if stop() {
                return Err(Error::Cancelled);
            }
            let left = next.saturating_duration_since(Instant::now());
            std::thread::sleep(left.min(Duration::from_millis(50)));
        }
        match http.get_reader(&first_bytes, headers) {
            Err(Error::Status(403)) if given.elapsed() < opening.give_up => {
                next = Instant::now() + opening.every;
            }
            answer => return answer.map(|_| ()),
        }
    }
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
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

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

    /// Answers HTTP 403 until `opens`, then 200, and counts the requests.
    fn late_server(opens: Duration) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v?id=1", listener.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        let started = Instant::now();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                while reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                    line.clear();
                }
                count.fetch_add(1, Ordering::SeqCst);
                let status = if started.elapsed() < opens {
                    "403 Forbidden"
                } else {
                    "200 OK"
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                );
            }
        });
        (url, asked)
    }

    const QUICK: Opening = Opening {
        first: Duration::from_millis(50),
        every: Duration::from_millis(50),
        give_up: Duration::from_millis(1500),
    };

    #[test]
    fn an_address_that_opens_late_is_waited_for() {
        let (url, asked) = late_server(Duration::from_millis(300));
        let given = Instant::now();
        wait_until_open(&Http::new(), &url, &[], given, QUICK, &|| false).unwrap();
        assert!(given.elapsed() >= Duration::from_millis(250));
        assert!(asked.load(Ordering::SeqCst) > 1);
    }

    #[test]
    fn an_address_that_never_opens_is_refused_in_the_end() {
        let (url, _) = late_server(Duration::from_secs(3600));
        let opening = Opening {
            give_up: Duration::from_millis(200),
            ..QUICK
        };
        let result = wait_until_open(&Http::new(), &url, &[], Instant::now(), opening, &|| false);
        assert!(matches!(result, Err(Error::Status(403))), "{result:?}");
    }

    #[test]
    fn waiting_stops_when_cancelled() {
        let (url, asked) = late_server(Duration::ZERO);
        let given = Instant::now();
        let result = wait_until_open(&Http::new(), &url, &[], given, AFTER_AD, &|| true);
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert!(given.elapsed() < Duration::from_secs(1));
        assert_eq!(asked.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn copy_stops_when_cancelled() {
        let mut out = Vec::new();
        let r = copy(&mut &b"abc"[..], &mut out, &|| true, |_| {});
        assert!(matches!(r, Err(Error::Cancelled)));
    }
}
