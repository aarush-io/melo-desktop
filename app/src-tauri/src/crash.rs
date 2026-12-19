//! Crash reports and "Export logs": one zip with the recent logs, any crash reports and a
//! short description of this computer, for testers to send.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tracing::{info, warn};
use zip::write::SimpleFileOptions;

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Writes a crash report beside the logs. Runs inside the panic hook, so it never panics.
pub fn write_report(dir: &Path, panic: &str) {
    let path = dir.join(format!("crash-{}.txt", unix_secs()));
    let backtrace = std::backtrace::Backtrace::force_capture();
    let thread = std::thread::current();
    let text = format!(
        "Melo {} crashed on {} ({})\nThread: {}\n\n{panic}\n\nBacktrace:\n{backtrace}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        thread.name().unwrap_or("unnamed"),
    );
    if let Ok(mut f) = File::create(path) {
        let _ = f.write_all(text.as_bytes());
    }
}

/// The newest crash report, if Melo crashed since the user last dismissed one.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CrashInfo {
    /// When it happened, in Unix seconds.
    pub at: u64,
    /// The panic message, first line only.
    pub summary: String,
}

fn crash_files(dir: &Path) -> Vec<(u64, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let at = name
                .strip_prefix("crash-")?
                .strip_suffix(".txt")?
                .parse()
                .ok()?;
            Some((at, e.path()))
        })
        .collect();
    out.sort();
    out
}

pub fn last_crash(dir: &Path, seen_until: u64) -> Option<CrashInfo> {
    let (at, path) = crash_files(dir).pop().filter(|(at, _)| *at > seen_until)?;
    let text = std::fs::read_to_string(path).ok()?;
    // The panic message follows the blank line after the header.
    let summary = text
        .split("\n\n")
        .nth(1)
        .and_then(|p| p.lines().next())
        .unwrap_or("Melo closed unexpectedly")
        .chars()
        .take(300)
        .collect();
    Some(CrashInfo { at, summary })
}

/// Zips the logs and crash reports in `log_dir`, plus `report`, into `out`.
pub fn write_bundle(out: &Path, log_dir: &Path, report: &str) -> std::io::Result<usize> {
    let file = File::create(out)?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("about-this-computer.txt", options)
        .map_err(std::io::Error::other)?;
    zip.write_all(report.as_bytes())?;
    let mut count = 0;
    let mut entries: Vec<PathBuf> = std::fs::read_dir(log_dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("melo") || n.starts_with("crash-"))
        })
        .collect();
    entries.sort();
    for path in entries {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mut data = Vec::new();
        if File::open(&path)
            .and_then(|mut f| f.read_to_end(&mut data))
            .is_err()
        {
            warn!(file = %path.display(), "could not read a log file");
            continue;
        }
        zip.start_file(name, options)
            .map_err(std::io::Error::other)?;
        zip.write_all(&data)?;
        count += 1;
    }
    zip.finish().map_err(std::io::Error::other)?;
    info!(files = count, out = %out.display(), "logs exported");
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_newest_unseen_crash() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(last_crash(dir.path(), 0), None);
        std::fs::write(
            dir.path().join("crash-100.txt"),
            "Melo crashed\nThread: main\n\nold panic\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("crash-200.txt"),
            "Melo crashed\nThread: main\n\npanicked at src/x.rs: boom\nmore\n",
        )
        .unwrap();
        let crash = last_crash(dir.path(), 0).unwrap();
        assert_eq!(crash.at, 200);
        assert_eq!(crash.summary, "panicked at src/x.rs: boom");
        assert_eq!(last_crash(dir.path(), 200), None);
    }

    #[test]
    fn bundles_logs_and_reports() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("melo.2026-12-19.log"), "hello").unwrap();
        std::fs::write(dir.path().join("crash-1.txt"), "boom").unwrap();
        std::fs::write(dir.path().join("unrelated.txt"), "no").unwrap();
        let out = dir.path().join("out.zip");
        assert_eq!(write_bundle(&out, dir.path(), "report").unwrap(), 2);
        let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let mut names: Vec<_> = (0..zip.len())
            .map(|i| zip.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "about-this-computer.txt",
                "crash-1.txt",
                "melo.2026-12-19.log"
            ]
        );
    }
}
