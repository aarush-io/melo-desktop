//! Counts this app in Melo's live listener count while it is open or playing, as the
//! Android app does, unless the setting is off.

use std::time::{Duration, Instant};

use melo_models::PlaybackStatus;
use melo_net::Http;
use tauri::{AppHandle, Manager};
use tracing::{debug, info};

use crate::playback::Playback;
use crate::state::AppState;

/// How often to look at whether Melo is open or playing.
const LOOK_EVERY: Duration = Duration::from_secs(15);

pub fn start(app: AppHandle) {
    // Development builds aren't real listeners.
    if cfg!(debug_assertions) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("melo-live-count".into())
        .spawn(move || run(&app));
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "could not start the live count");
    }
}

/// A random id made the first time Melo runs, kept so a restart isn't counted twice.
fn install_id(app: &AppHandle) -> Option<String> {
    let state = app.state::<AppState>();
    let db = state.db.lock().ok()?;
    if let Ok(Some(id)) = db.cached::<String>("app", "install_id", i64::MAX) {
        return Some(id);
    }
    let id = uuid::Uuid::new_v4().to_string();
    db.put_cached("app", "install_id", &id).ok()?;
    Some(id)
}

/// Whether Melo counts as open: its window is showing or music is playing.
fn is_open(app: &AppHandle) -> bool {
    let window = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    let playing = app
        .try_state::<Playback>()
        .is_some_and(|p| p.player.state().status == PlaybackStatus::Playing);
    window || playing
}

fn run(app: &AppHandle) {
    let http = Http::new();
    let Some(id) = install_id(app) else {
        return;
    };
    let mut counted = false;
    let mut next_ping = Instant::now();
    loop {
        let settings = app.state::<AppState>().settings();
        let wanted = settings.live_count && !settings.offline_mode;
        let open = wanted && is_open(app);
        let due = open && Instant::now() >= next_ping;
        // Say so once when Melo stops counting, so it drops out at once.
        let leaving = counted && !open;
        if due || leaving {
            match melo_net::stats::ping(&http, &id, open) {
                Ok(secs) => {
                    if counted != open {
                        info!(open, "live count updated");
                    }
                    counted = open;
                    next_ping = Instant::now() + Duration::from_secs(secs);
                }
                Err(e) => {
                    debug!(error = %e, "live count ping failed");
                    if leaving {
                        counted = false;
                    }
                    next_ping = Instant::now() + Duration::from_secs(60);
                }
            }
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

/// Says Melo is closing, so it stops counting at once. Called on exit.
pub fn leave(app: &AppHandle) {
    if cfg!(debug_assertions) || !app.state::<AppState>().settings().live_count {
        return;
    }
    if let Some(id) = install_id(app) {
        let _ = melo_net::stats::ping(&Http::new(), &id, false);
    }
}
