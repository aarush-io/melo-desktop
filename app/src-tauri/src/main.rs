//! The Tauri shell. It only turns UI calls into core calls and back; all logic
//! lives in the workspace crates, which never import Tauri.

// Hide the extra console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod account;
mod addons;
mod commands;
mod crash;
mod desktop_lyrics;
mod discord;
mod downloads;
mod hotkeys;
mod library;
mod links;
mod logging;
mod lyrics;
mod media_controls;
mod mini;
mod network;
mod packs;
mod playback;
mod queue_state;
mod scrobble;
mod secret_store;
mod similar;
mod spotify;
mod state;
mod stats;
mod together;
mod tray;
mod updates;
mod youtube;
mod youtube_session;

use tauri::{Manager, RunEvent, WindowEvent};
use tauri_plugin_deep_link::DeepLinkExt;
use tracing::{error, info, warn};

fn main() {
    let app = tauri::Builder::default()
        // First, so a second launch hands over its link and quits before doing anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            info!("Melo was started again; showing the open window");
            links::show_main(app);
            // A link in the new launch's arguments is not handled here: with its deep-link
            // feature, this plugin passes it on to the deep-link plugin, whose `on_open_url`
            // below acts on it. Handling it here too would open every link twice.
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(hotkeys::plugin())
        .plugin(tauri_plugin_updater::Builder::new().build())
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
            let data_dir = paths.data_dir.clone();
            let art_dir = paths.art_dir();
            app.manage(lyrics::LyricsService::new());
            app.manage(spotify::SpotifyService::new(&paths.data_dir));
            app.manage(addons::AddonService::new(
                &paths.data_dir,
                paths.cache_dir.join("addons"),
            ));
            app.manage(updates::Updates::default());
            app.manage(updates::BetaToken::new(&paths.data_dir));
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
            app.manage(discord::Discord::start(settings.discord_presence));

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
            let together = together::TogetherService::start(app.handle().clone(), &data_dir);
            together.set_name(&settings.together_name);
            app.manage(together);
            app.manage(scrobble::Scrobbler::start(app.handle().clone(), &data_dir));
            app.manage(downloads::DownloadService::start(
                app.handle().clone(),
                data_dir.join("downloads"),
            ));
            account::start(app.handle());
            queue_state::start(app.handle());
            similar::start(app.handle());
            app.state::<together::TogetherService>().restore();
            youtube_session::restore(app.handle());
            app.state::<youtube::YouTubeService>().prepare_in_background();

            if let Err(e) = tray::init(app.handle()) {
                warn!(error = %e, "no tray icon");
            }
            desktop_lyrics::restore(app.handle());
            media_controls::init(app.handle());
            app.manage(hotkeys::Hotkeys::default());
            hotkeys::apply(app.handle(), &settings);
            stats::start(app.handle().clone());
            updates::check_in_background(app.handle().clone());

            // Links clicked while Melo runs, and the one it was started with.
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                links::open(&handle, event.urls().into_iter().map(|u| u.to_string()));
            });
            #[cfg(any(windows, target_os = "linux"))]
            if let Err(e) = app.deep_link().register_all() {
                warn!(error = %e, "could not register melo:// links");
            }
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                links::open(app.handle(), urls.into_iter().map(|u| u.to_string()));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the mini-player any way brings the main window back.
            if let WindowEvent::Destroyed = event
                && window.label() == mini::LABEL
            {
                tray::show_main_window(window.app_handle());
            }
            // Melo quits when its last window closes, which floating lyrics must not hold up.
            if let WindowEvent::Destroyed = event
                && window.label() == "main"
            {
                desktop_lyrics::close(window.app_handle());
            }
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
                    // Nobody is looking at its Undo any more.
                    let app = window.app_handle();
                    app.state::<account::AccountChanges>()
                        .send_removal(app, None);
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::pins,
            commands::pin,
            commands::unpin,
            commands::move_pin,
            commands::recent_plays,
            commands::most_played,
            commands::preview_sound,
            commands::downloads_list,
            commands::download_youtube,
            commands::download_spotify,
            commands::download_remove,
            commands::download_retry,
            commands::downloads_play,
            commands::scrobble_services,
            commands::scrobble_accounts,
            commands::scrobble_web_sign_in,
            commands::scrobble_listenbrainz,
            commands::scrobble_set_enabled,
            commands::scrobble_sign_out,
            commands::together_state,
            commands::together_create,
            commands::together_join,
            commands::together_preview,
            commands::together_rooms,
            commands::together_leave,
            commands::together_end,
            commands::together_kick,
            commands::together_make_host,
            commands::together_set_guests_can_queue,
            commands::together_links,
            commands::spotify_session,
            commands::spotify_sign_in,
            commands::spotify_enter_code,
            commands::spotify_sign_out,
            commands::spotify_liked,
            commands::spotify_playlists,
            commands::spotify_playlist,
            commands::spotify_search,
            commands::spotify_play,
            commands::get_settings,
            commands::save_settings,
            commands::app_info,
            commands::system_accent,
            commands::cover_image,
            commands::cover_failed,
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
            commands::similar_songs,
            commands::keep_similar,
            commands::jump_to,
            commands::toggle_play,
            commands::next_track,
            commands::previous_track,
            commands::seek,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::set_sleep_timer,
            commands::lyrics,
            commands::lyrics_candidates,
            commands::choose_lyrics,
            commands::lyrics_from_text,
            commands::lyrics_offset,
            commands::set_lyrics_offset,
            commands::cover_colour,
            commands::crash_report,
            commands::dismiss_crash,
            commands::export_logs,
            packs::packs_list,
            packs::packs_pick,
            packs::packs_save,
            packs::packs_remove,
            packs::store_fetch,
            commands::backup_export,
            commands::save_picture,
            commands::mini_player,
            commands::desktop_lyrics,
            commands::change_desktop_lyrics,
            commands::desktop_lyrics_moved,
            commands::mini_style,
            commands::set_mini_style,
            commands::addons_list,
            commands::addon_add,
            commands::addon_remove,
            commands::addon_set_enabled,
            commands::addon_set_quality,
            commands::addon_move,
            commands::addon_search,
            commands::addon_play,
            commands::hotkey_problems,
            commands::backup_import,
            commands::check_update,
            commands::install_update,
            commands::whats_new,
            commands::beta_status,
            commands::join_beta,
            commands::set_update_channel,
            commands::find_stable_to_go_back,
            commands::youtube_play_id,
            commands::youtube_search,
            commands::youtube_suggestions,
            commands::youtube_browse,
            commands::youtube_more,
            commands::youtube_like,
            commands::youtube_liked,
            commands::playlist_choices,
            commands::playlist_add,
            commands::playlist_create,
            commands::playlist_rename,
            commands::playlist_delete,
            commands::playlist_hold_removal,
            commands::playlist_keep,
            commands::playlist_send_removal,
            commands::playlist_remove,
            commands::youtube_play,
            commands::youtube_play_playlist,
            commands::youtube_play_rest,
            commands::spotify_play_rest,
            commands::youtube_radio,
            commands::youtube_session,
            commands::youtube_sign_in,
            commands::youtube_sign_out,
            commands::youtube_accounts,
            commands::youtube_use_account,
        ])
        .build(tauri::generate_context!());

    match app {
        Ok(app) => app.run(|app, event| {
            if let RunEvent::Exit = event {
                // First: telling the live count goes over the network, and can be slow.
                queue_state::close(app);
                app.state::<account::AccountChanges>()
                    .finish(app, account::LAST_CHANGES);
                stats::leave(app);
            }
        }),
        Err(e) => {
            error!(error = %e, "Melo stopped with an error");
            eprintln!("Melo stopped with an error: {e}");
            std::process::exit(1);
        }
    }
}
