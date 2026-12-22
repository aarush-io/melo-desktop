//! Background library work: scanning folders, measuring loudness, and serving cover art to
//! the web UI.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use melo_library::Database;
use melo_models::ScanProgress;
use serde::Serialize;
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, Emitter};
use tracing::{info, warn};

/// The URI scheme the UI loads covers from.
pub const ART_SCHEME: &str = "melo-art";

/// Scan progress is sent at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

enum ScanJob {
    Folder(i64),
    All,
}

/// Library work that runs off the UI's thread.
pub struct LibraryService {
    art_dir: PathBuf,
    jobs: Sender<ScanJob>,
}

#[derive(Debug, Clone, Serialize)]
struct LibraryChanged {
    scan: ScanProgress,
}

impl LibraryService {
    /// Starts the scan and loudness threads. Each opens its own connection to the database,
    /// so long scans never hold up the UI.
    pub fn start(app: AppHandle, db_path: PathBuf, art_dir: PathBuf) -> Self {
        let (jobs, job_rx) = channel();
        let (loudness, loudness_rx) = channel();
        {
            let db_path = db_path.clone();
            let art_dir = art_dir.clone();
            std::thread::Builder::new()
                .name("melo-scan".into())
                .spawn(move || run_scans(app, &db_path, &art_dir, job_rx, loudness))
                .expect("could not start the scan thread");
        }
        std::thread::Builder::new()
            .name("melo-loudness".into())
            .spawn(move || run_loudness(&db_path, loudness_rx))
            .expect("could not start the loudness thread");
        Self { art_dir, jobs }
    }

    pub fn scan_folder(&self, id: i64) {
        let _ = self.jobs.send(ScanJob::Folder(id));
    }

    pub fn scan_all(&self) {
        let _ = self.jobs.send(ScanJob::All);
    }

    /// The file for a cover name from the database, if the name is one Melo made.
    pub fn art_path(&self, name: &str) -> Option<PathBuf> {
        art_file(&self.art_dir, name)
    }
}

/// Accepts only names the scanner writes (hex, a dot and an image extension), so a request
/// can never reach outside the art folder.
fn art_file(art_dir: &Path, name: &str) -> Option<PathBuf> {
    let (stem, ext) = name.split_once('.')?;
    let stem_ok =
        !stem.is_empty() && stem.len() <= 64 && stem.bytes().all(|b| b.is_ascii_hexdigit());
    let ext_ok = matches!(ext, "jpg" | "png" | "gif" | "bmp" | "webp");
    (stem_ok && ext_ok).then(|| art_dir.join(name))
}

/// Serves `melo-art://localhost/<name>` from the art folder.
pub fn serve_art(art_dir: &Path, path: &str) -> Response<Vec<u8>> {
    let name = path.trim_start_matches('/');
    let Some(file) = art_file(art_dir, name) else {
        return status(StatusCode::NOT_FOUND);
    };
    match std::fs::read(&file) {
        Ok(bytes) => {
            let mime = match name.rsplit('.').next() {
                Some("png") => "image/png",
                Some("gif") => "image/gif",
                Some("bmp") => "image/bmp",
                Some("webp") => "image/webp",
                _ => "image/jpeg",
            };
            Response::builder()
                .header(header::CONTENT_TYPE, mime)
                // Names are content hashes, so a cover never changes.
                .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
                // The page reads a cover's pixels for its colours (and the dot display); in
                // development it is served from another origin than this scheme.
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(bytes)
                .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR))
        }
        Err(_) => status(StatusCode::NOT_FOUND),
    }
}

fn status(code: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = code;
    response
}

fn run_scans(
    app: AppHandle,
    db_path: &Path,
    art_dir: &Path,
    jobs: Receiver<ScanJob>,
    loudness: Sender<()>,
) {
    let mut db = match Database::open(db_path) {
        Ok(db) => db,
        Err(e) => {
            warn!(error = %e, "the scanner could not open the database");
            return;
        }
    };
    while let Ok(job) = jobs.recv() {
        let folders = match job {
            ScanJob::Folder(id) => vec![id],
            ScanJob::All => match db.folders() {
                Ok(f) => f.into_iter().map(|f| f.id).collect(),
                Err(e) => {
                    warn!(error = %e, "could not list library folders");
                    continue;
                }
            },
        };
        for id in folders {
            let started = Instant::now();
            let mut last_sent = Instant::now() - PROGRESS_EVERY;
            let result = db.scan_folder(id, art_dir, |progress| {
                if progress.done || last_sent.elapsed() >= PROGRESS_EVERY {
                    last_sent = Instant::now();
                    let _ = app.emit("library://scan", progress);
                }
            });
            match result {
                Ok(report) => {
                    info!(
                        folder = %report.folder,
                        seen = report.seen,
                        added = report.added,
                        updated = report.updated,
                        removed = report.removed,
                        failed = report.failed,
                        took_ms = started.elapsed().as_millis() as u64,
                        "scanned a folder"
                    );
                    let _ = app.emit("library://changed", LibraryChanged { scan: report });
                }
                Err(e) => warn!(folder = id, error = %e, "scan failed"),
            }
        }
        let _ = loudness.send(());
    }
}

/// Measures tracks that have no ReplayGain tags, a few at a time, whenever there are some.
fn run_loudness(db_path: &Path, wake: Receiver<()>) {
    let db = match Database::open(db_path) {
        Ok(db) => db,
        Err(e) => {
            warn!(error = %e, "the loudness thread could not open the database");
            return;
        }
    };
    loop {
        let todo = db.tracks_needing_loudness(25).unwrap_or_else(|e| {
            warn!(error = %e, "could not list tracks to measure");
            Vec::new()
        });
        if todo.is_empty() {
            // Look again now and then in case a wake was missed.
            match wake.recv_timeout(Duration::from_secs(600)) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        for (id, path) in todo {
            let measured = melo_engine::analyze_loudness(Path::new(&path));
            let (lufs, peak) = match measured {
                Ok(l) => (Some(l.integrated_lufs), f64::from(l.peak)),
                Err(e) => {
                    warn!(%path, error = %e, "could not measure loudness");
                    (None, 0.0)
                }
            };
            if let Err(e) = db.set_loudness(id, lufs, peak) {
                warn!(error = %e, "could not save a loudness measurement");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_scanner_made_names_are_served() {
        let dir = Path::new("/art");
        assert_eq!(
            art_file(dir, "0a1b2c.jpg"),
            Some(PathBuf::from("/art/0a1b2c.jpg"))
        );
        for bad in [
            "../secret.jpg",
            "a/b.jpg",
            "abc.exe",
            ".jpg",
            "abc",
            "zz.jpg",
            "ab..jpg",
        ] {
            assert_eq!(art_file(dir, bad), None, "{bad}");
        }
    }

    #[test]
    fn missing_art_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            serve_art(dir.path(), "/abcd.png").status(),
            StatusCode::NOT_FOUND
        );
        std::fs::write(dir.path().join("abcd.png"), b"png").unwrap();
        let ok = serve_art(dir.path(), "/abcd.png");
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(ok.headers()[header::CONTENT_TYPE], "image/png");
    }
}
