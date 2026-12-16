//! The Tauri shell. It only turns UI calls into core calls and back; all logic
//! lives in the workspace crates, which never import Tauri.

// Hide the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod logging;
mod state;

use tauri::Manager;
use tracing::{error, info};

fn main() {
    let result = tauri::Builder::default()
        .setup(|app| {
            let paths = state::Paths::resolve(app.handle())?;
            let guard = logging::init(&paths.log_dir)?;
            info!(version = env!("CARGO_PKG_VERSION"), data_dir = %paths.data_dir.display(), "starting Melo");

            let state = state::AppState::open(paths, Some(guard)).inspect_err(|e| {
                error!(error = %e, "could not open the database");
            })?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::app_info,
        ])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        error!(error = %e, "Melo stopped with an error");
        eprintln!("Melo stopped with an error: {e}");
        std::process::exit(1);
    }
}
