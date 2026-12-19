//! Saving an add-on's file while it plays.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Where a download writes until it is whole.
pub fn part_path(dest: &Path) -> PathBuf {
    dest.with_extension("part")
}

/// The file's size, from a one-byte ranged request, to tell a preview from a whole song.
pub fn size(http: &melo_net::Http, url: &str) -> Option<u64> {
    let reply = http.get_reader(url, &[("Range", "bytes=0-0")]).ok()?;
    match reply.status {
        206 => reply.total,
        200 => reply.length,
        _ => None,
    }
}

/// Downloads `url` to `dest`. While it arrives, `dest` can be opened through `melo-stream`
/// and read as it grows. `check` runs on the first bytes; once it passes, `ready` is
/// called so the song can start. A file that fails the check stops downloading.
pub fn save(
    http: &melo_net::Http,
    url: &str,
    dest: &Path,
    check: &(dyn Fn(&Path) -> Result<(), String> + Sync),
    ready: &(dyn Fn() + Sync),
    progress: &(dyn Fn(u64, Option<u64>) + Sync),
) -> Result<u64, String> {
    let reply = http.get_reader(url, &[]).map_err(|e| e.to_string())?;
    if !(200..300).contains(&reply.status) {
        return Err(format!("the add-on's file answered HTTP {}", reply.status));
    }
    let total = reply.length;
    let part = part_path(dest);
    let mut out = File::create(&part).map_err(|e| e.to_string())?;
    let growing = melo_stream::Growing::new(&part, total);
    melo_stream::register(dest, growing.clone());
    let refused = AtomicBool::new(false);
    let mut body = reply.body;
    let (written, checked) = std::thread::scope(|scope| {
        let checker = scope.spawn(|| {
            let checked = check(dest);
            match &checked {
                Ok(()) => ready(),
                Err(_) => refused.store(true, Ordering::Relaxed),
            }
            checked
        });
        let copied = copy(&mut body, &mut out, &refused, |n| {
            growing.advance(n);
            progress(n, total);
        });
        let copied = copied.and_then(|n| {
            if total.is_some_and(|t| t != n) {
                Err("the download stopped early".to_owned())
            } else if n == 0 {
                Err("the add-on sent an empty file".to_owned())
            } else {
                Ok(n)
            }
        });
        match &copied {
            Ok(_) => growing.finish(),
            Err(e) => growing.fail(e.clone()),
        }
        let checked = checker
            .join()
            .unwrap_or_else(|_| Err("the check stopped unexpectedly".into()));
        (copied, checked)
    });
    let result = match (written, checked) {
        (_, Err(reason)) => Err(format!("the add-on's file won't play: {reason}")),
        (Err(e), _) => Err(e),
        (Ok(n), Ok(())) => fs::rename(&part, dest)
            .map(|()| n)
            .map_err(|e| e.to_string()),
    };
    melo_stream::unregister(dest);
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn copy(
    from: &mut dyn Read,
    to: &mut File,
    stop: &AtomicBool,
    progress: impl Fn(u64),
) -> Result<u64, String> {
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let n = match from.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        };
        to.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        total += n as u64;
        progress(total);
    }
    to.flush().map_err(|e| e.to_string())?;
    Ok(total)
}
