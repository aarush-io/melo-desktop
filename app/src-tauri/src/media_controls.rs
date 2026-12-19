//! The operating system's media controls: media keys, and the now-playing panel on
//! Windows, macOS and Linux (MPRIS).
//!
//! Some platforms want the controls made and used on the main thread, so they live there and
//! updates are sent over with `run_on_main_thread`.

use std::cell::RefCell;
use std::time::Duration;

use melo_models::{PlaybackStatus, PlayerState};
use melo_player::Player;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use tauri::{AppHandle, Manager, Url};
use tracing::{info, warn};

use crate::library::LibraryService;
use crate::playback::Playback;

/// How far the seek buttons on some keyboards and headsets jump.
const SEEK_STEP: Duration = Duration::from_secs(10);

thread_local! {
    static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

/// Whether a D-Bus session bus is there to publish MPRIS on. Without one the controls' own
/// thread would fail as soon as it starts.
#[cfg(all(unix, not(target_os = "macos")))]
fn session_bus_available() -> bool {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|a| !a.is_empty()) {
        return true;
    }
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .is_some_and(|dir| dir.join("bus").exists())
}

/// Sets up the controls. Call on the main thread once the window exists.
pub fn init(app: &AppHandle) {
    #[cfg(all(unix, not(target_os = "macos")))]
    if !session_bus_available() {
        warn!("no D-Bus session bus, so media keys and the now-playing panel are off");
        return;
    }

    #[cfg(windows)]
    let hwnd = match app.get_webview_window("main").map(|w| w.hwnd()) {
        Some(Ok(hwnd)) => Some(hwnd.0),
        _ => {
            warn!("no window handle, so media keys are off");
            return;
        }
    };
    #[cfg(not(windows))]
    let hwnd = None;

    let config = PlatformConfig {
        display_name: "Melo",
        dbus_name: "in.melo",
        hwnd,
    };
    let mut controls = match MediaControls::new(config) {
        Ok(c) => c,
        Err(e) => {
            warn!(error = ?e, "media controls are unavailable");
            return;
        }
    };
    let handle = app.clone();
    if let Err(e) = controls.attach(move |event| on_event(&handle, event)) {
        warn!(error = ?e, "could not listen for media keys");
        return;
    }
    CONTROLS.with(|c| *c.borrow_mut() = Some(controls));
    info!("media controls ready");
}

fn on_event(app: &AppHandle, event: MediaControlEvent) {
    let Some(playback) = app.try_state::<Playback>() else {
        return;
    };
    let player: &Player = &playback.player;
    use crate::together::{Op, allow};
    let op = match &event {
        MediaControlEvent::Play => Some(Op::Play),
        MediaControlEvent::Pause => Some(Op::Pause),
        MediaControlEvent::Toggle => Some(Op::Toggle),
        MediaControlEvent::Next | MediaControlEvent::Previous | MediaControlEvent::Stop => {
            Some(Op::Skip)
        }
        MediaControlEvent::Seek(_)
        | MediaControlEvent::SeekBy(..)
        | MediaControlEvent::SetPosition(_) => Some(Op::Seek),
        _ => None,
    };
    if op.is_some_and(|op| !allow(app, op)) {
        return;
    }
    match event {
        MediaControlEvent::Play => player.play(),
        MediaControlEvent::Pause => player.pause(),
        MediaControlEvent::Toggle => player.toggle(),
        MediaControlEvent::Next => player.next(),
        MediaControlEvent::Previous => player.previous(),
        MediaControlEvent::Stop => player.stop(),
        MediaControlEvent::Seek(direction) => seek_by(player, direction, SEEK_STEP),
        MediaControlEvent::SeekBy(direction, by) => seek_by(player, direction, by),
        MediaControlEvent::SetPosition(MediaPosition(at)) => player.seek(at.as_millis() as u64),
        MediaControlEvent::SetVolume(v) => player.set_volume(v as f32),
        MediaControlEvent::SetShuffle(on) => player.set_shuffle(on),
        MediaControlEvent::Raise => crate::tray::show_main_window(app),
        MediaControlEvent::Quit => app.exit(0),
        _ => {}
    }
}

fn seek_by(player: &Player, direction: SeekDirection, by: Duration) {
    let now = player.state().position_ms;
    let by = by.as_millis() as u64;
    let to = match direction {
        SeekDirection::Forward => now.saturating_add(by),
        SeekDirection::Backward => now.saturating_sub(by),
    };
    player.seek(to);
}

/// The cover's address as the OS panel wants it. On Windows, souvlaki cuts `file://` off and
/// opens what is left as a path, so a real file URL (`file:///C:/...`) would leave `/C:/...`,
/// which Windows refuses as an invalid path (0x800700A1) and drops the whole update with it.
fn cover_url(path: &std::path::Path) -> Option<String> {
    if cfg!(windows) {
        Some(format!("file://{}", path.display()))
    } else {
        Url::from_file_path(path).ok().map(String::from)
    }
}

/// Shows the player's state in the OS. Safe to call from any thread.
pub fn update(app: &AppHandle, state: &PlayerState) {
    let cover_url = state
        .track
        .as_ref()
        .and_then(|t| t.art.as_deref())
        .and_then(|art| app.try_state::<LibraryService>()?.art_path(art))
        .and_then(|path| cover_url(&path));
    let state = state.clone();
    let result = app.run_on_main_thread(move || {
        CONTROLS.with(|c| {
            let mut c = c.borrow_mut();
            let Some(controls) = c.as_mut() else {
                return;
            };
            let progress = Some(MediaPosition(Duration::from_millis(state.position_ms)));
            let playback = match state.status {
                PlaybackStatus::Playing => MediaPlayback::Playing { progress },
                PlaybackStatus::Paused => MediaPlayback::Paused { progress },
                PlaybackStatus::Stopped => MediaPlayback::Stopped,
            };
            let metadata = match &state.track {
                Some(t) => MediaMetadata {
                    title: Some(&t.title),
                    artist: Some(&t.artist),
                    album: t.album.as_deref(),
                    cover_url: cover_url.as_deref(),
                    duration: Some(Duration::from_millis(t.duration_ms)),
                },
                None => MediaMetadata::default(),
            };
            if let Err(e) = controls.set_metadata(metadata) {
                warn!(error = ?e, "could not update the now-playing info");
            }
            if let Err(e) = controls.set_playback(playback) {
                warn!(error = ?e, "could not update the playback status");
            }
        });
    });
    if let Err(e) = result {
        warn!(error = %e, "could not reach the main thread");
    }
}
