//! The tray icon: play controls, and a way back to the window when it is closed to the tray.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::desktop_lyrics::{Change, DesktopLyrics};
use crate::playback::Playback;

const TRAY_ID: &str = "melo";

/// Kept so the play/pause label can follow the player.
pub struct TrayMenu {
    toggle: MenuItem<Wry>,
    lyrics: CheckMenuItem<Wry>,
    lyrics_lock: CheckMenuItem<Wry>,
}

pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Play", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next", true, None::<&str>)?;
    let previous = MenuItem::with_id(app, "previous", "Previous", true, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", "Show Melo", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", "Mini-player", true, None::<&str>)?;
    let lyrics =
        CheckMenuItem::with_id(app, "lyrics", "Desktop lyrics", true, false, None::<&str>)?;
    // The way to unlock them: a locked window lets every click through.
    let lyrics_lock = CheckMenuItem::with_id(
        app,
        "lyrics_lock",
        "Lock desktop lyrics",
        false,
        false,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit Melo", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &toggle,
            &next,
            &previous,
            &PredefinedMenuItem::separator(app)?,
            &show,
            &mini,
            &lyrics,
            &lyrics_lock,
            &quit,
        ],
    )?;

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Melo")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "toggle" if crate::together::allow(app, crate::together::Op::Toggle) => {
                with_player(app, |p| p.toggle())
            }
            "next" if crate::together::allow(app, crate::together::Op::Skip) => {
                with_player(app, |p| p.next())
            }
            "previous" if crate::together::allow(app, crate::together::Op::Skip) => {
                with_player(app, |p| p.previous())
            }
            "show" if crate::mini::is_open(app) => crate::mini::close(app),
            "show" => show_main_window(app),
            "mini" => crate::mini::toggle(app),
            "lyrics" => {
                let on = Some(!crate::desktop_lyrics::get(app).on);
                crate::desktop_lyrics::change_later(
                    app,
                    Change {
                        on,
                        ..Default::default()
                    },
                );
            }
            "lyrics_lock" => {
                let locked = Some(!crate::desktop_lyrics::get(app).locked);
                crate::desktop_lyrics::change_later(
                    app,
                    Change {
                        locked,
                        ..Default::default()
                    },
                );
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if crate::mini::is_open(app) {
                    crate::mini::close(app);
                } else {
                    show_main_window(app);
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(TrayMenu {
        toggle,
        lyrics,
        lyrics_lock,
    });
    Ok(())
}

fn with_player(app: &AppHandle, act: impl FnOnce(&melo_player::Player)) {
    if let Some(playback) = app.try_state::<Playback>() {
        act(&playback.player);
    }
}

/// Brings the main window back, from the tray or the media controls.
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Keeps the desktop lyrics' items in step with them.
pub fn update_lyrics(app: &AppHandle, now: &DesktopLyrics) {
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.lyrics.set_checked(now.on);
        let _ = menu.lyrics_lock.set_enabled(now.on);
        let _ = menu.lyrics_lock.set_checked(now.on && now.locked);
    }
}

/// Keeps the tray's play/pause item in step with the player.
pub fn update(app: &AppHandle, playing: bool) {
    if let Some(menu) = app.try_state::<TrayMenu>() {
        let _ = menu.toggle.set_text(if playing { "Pause" } else { "Play" });
    }
}
