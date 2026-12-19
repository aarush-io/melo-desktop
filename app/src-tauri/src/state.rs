use std::path::PathBuf;
use std::sync::Mutex;

use melo_library::Database;
use tauri::{AppHandle, Manager};
use tracing_appender::non_blocking::WorkerGuard;

/// Where Melo keeps its files on this machine.
pub struct Paths {
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    /// Files Melo can download again, like YouTube songs.
    pub cache_dir: PathBuf,
}

impl Paths {
    pub fn resolve(app: &AppHandle) -> tauri::Result<Self> {
        Ok(Self {
            data_dir: app.path().app_data_dir()?,
            log_dir: app.path().app_log_dir()?,
            cache_dir: app.path().app_cache_dir()?,
        })
    }

    pub fn database(&self) -> PathBuf {
        self.data_dir.join("melo.db")
    }

    /// Cover images taken from music files, named by their content.
    pub fn art_dir(&self) -> PathBuf {
        self.data_dir.join("art")
    }

    /// Songs downloaded from YouTube, kept so they play again without the network.
    pub fn youtube_dir(&self) -> PathBuf {
        self.cache_dir.join("youtube")
    }
}

/// Everything the commands share. Managed by Tauri for the app's lifetime.
pub struct AppState {
    pub db: Mutex<Database>,
    pub paths: Paths,
    // Flushes buffered log lines when the app exits.
    _log_guard: Option<WorkerGuard>,
}

impl AppState {
    pub fn open(paths: Paths, log_guard: Option<WorkerGuard>) -> melo_library::Result<Self> {
        let db = Database::open(&paths.database())?;
        Ok(Self {
            db: Mutex::new(db),
            paths,
            _log_guard: log_guard,
        })
    }
}

impl AppState {
    /// The saved settings, or the defaults if the database can't be read.
    pub fn settings(&self) -> melo_models::Settings {
        self.db
            .lock()
            .ok()
            .and_then(|db| db.settings().ok())
            .unwrap_or_default()
    }
}
