//! The Tauri shell. It only turns UI calls into core calls and back; all logic
//! lives in the workspace crates, which never import Tauri.

// Hide the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod library;
mod logging;
mod media_controls;
mod playback;
mod state;
mod tray;
mod youtube;
mod youtube_session;

use tauri::{Manager, WindowEvent};
use tracing::{error, info, warn};

fn main() {
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol(library::ART_SCHEME, |ctx, request| {
            let app = ctx.app_handle();
            let art_dir = app.state::<state::AppState>().paths.art_dir();
            library::serve_art(&art_dir, request.uri().path())
        })
        .setup(|app| {
            let paths = state::Paths::resolve(app.handle())?;
            let guard = logging::init(&paths.log_dir)?;
            info!(version = env!("CARGO_PKG_VERSION"), data_dir = %paths.data_dir.display(), "starting Melo");

            let db_path = paths.database();
            let art_dir = paths.art_dir();
            app.manage(youtube::YouTubeService::new(
                paths.youtube_dir(),
                art_dir.clone(),
                &paths.data_dir,
            ));
            let state = state::AppState::open(paths, Some(guard)).inspect_err(|e| {
                error!(error = %e, "could not open the database");
            })?;
            let settings = state
                .db
                .lock()
                .map_err(|_| "the database lock is poisoned")?
                .settings()
                .unwrap_or_default();
            app.manage(state);

            let library = library::LibraryService::start(app.handle().clone(), db_path, art_dir);
            // Pick up files added or changed while Melo was closed.
            library.scan_all();
            app.manage(library);
            let playback = playback::Playback::start(app.handle().clone(), &settings);
            playback.player.set_preparer(
                app.state::<youtube::YouTubeService>()
                    .preparer(app.handle().clone()),
            );
            app.manage(playback);
            youtube_session::restore(app.handle());
            app.state::<youtube::YouTubeService>().prepare_in_background();

            if let Err(e) = tray::init(app.handle()) {
                warn!(error = %e, "no tray icon");
            }
            media_controls::init(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                let to_tray = window
                    .app_handle()
                    .state::<state::AppState>()
                    .db
                    .lock()
                    .ok()
                    .and_then(|db| db.settings().ok())
                    .is_some_and(|s| s.close_to_tray);
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::app_info,
            commands::library_folders,
            commands::add_library_folder,
            commands::remove_library_folder,
            commands::rescan_library,
            commands::library_albums,
            commands::album_tracks,
            commands::library_tracks,
            commands::player_state,
            commands::player_queue,
            commands::play_tracks,
            commands::play_album,
            commands::enqueue,
            commands::play_next,
            commands::remove_from_queue,
            commands::move_in_queue,
            commands::clear_queue,
            commands::jump_to,
            commands::toggle_play,
            commands::next_track,
            commands::previous_track,
            commands::seek,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::youtube_search,
            commands::youtube_suggestions,
            commands::youtube_browse,
            commands::youtube_more,
            commands::youtube_play,
            commands::youtube_play_playlist,
            commands::youtube_radio,
            commands::youtube_session,
            commands::youtube_sign_in,
            commands::youtube_sign_out,
            commands::youtube_accounts,
            commands::youtube_use_account,
        ])
        .run(tauri::generate_context!());

    if let Err(e) = result {
        error!(error = %e, "Melo stopped with an error");
        eprintln!("Melo stopped with an error: {e}");
        std::process::exit(1);
    }
}
