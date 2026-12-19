//! Logging to the terminal and to a daily log file in the app's log folder.
//!
//! The level comes from `MELO_LOG` (same syntax as `RUST_LOG`), defaulting to
//! `info`. Panics are logged too, and each one also leaves a `crash-<time>.txt` report with
//! a backtrace beside the logs, so testers can send it with "Export logs".

use std::path::Path;

use tracing::error;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

/// How many daily log files to keep.
const KEEP_FILES: usize = 7;

pub fn init(log_dir: &Path) -> Result<WorkerGuard, Box<dyn std::error::Error>> {
    std::fs::create_dir_all(log_dir)?;
    let file = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("melo")
        .filename_suffix("log")
        .max_log_files(KEEP_FILES)
        .build(log_dir)?;
    let (file_writer, guard) = tracing_appender::non_blocking(file);

    let filter = EnvFilter::try_from_env("MELO_LOG").unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_target(true))
        .with(fmt::layer().with_ansi(false).with_writer(file_writer))
        .try_init()?;

    let default_hook = std::panic::take_hook();
    let crash_dir = log_dir.to_path_buf();
    std::panic::set_hook(Box::new(move |info| {
        error!(panic = %info, "Melo panicked");
        crate::crash::write_report(&crash_dir, &info.to_string());
        default_hook(info);
    }));

    Ok(guard)
}
