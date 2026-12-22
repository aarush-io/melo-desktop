//! The mini-player: a small window that stays on top, in place of the main one.

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tracing::warn;

use crate::state::AppState;

pub const LABEL: &str = "mini";
/// Where the style is kept: not in the settings, which the main window saves as a whole and
/// would put back to what it last knew.
pub const STYLE_KEY: &str = "mini_style";

/// How the mini-player looks. The layouts are in src/screens/MiniPlayer.svelte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MiniStyle {
    #[default]
    Bar,
    Card,
    Record,
    Lyrics,
}

impl MiniStyle {
    fn name(self) -> &'static str {
        match self {
            Self::Bar => "bar",
            Self::Card => "card",
            Self::Record => "record",
            Self::Lyrics => "lyrics",
        }
    }

    /// The window's size.
    fn size(self) -> LogicalSize<f64> {
        let (w, h) = match self {
            Self::Bar => (420.0, 78.0),
            Self::Card => (264.0, 372.0),
            Self::Record => (280.0, 392.0),
            Self::Lyrics => (460.0, 210.0),
        };
        LogicalSize::new(w, h)
    }
}

pub fn style(app: &AppHandle) -> MiniStyle {
    app.try_state::<AppState>()
        .and_then(|s| {
            let db = s.db.lock().ok()?;
            db.cached("app", STYLE_KEY, i64::MAX).ok()?
        })
        .unwrap_or_default()
}

/// Where a window's edge goes so that all of it is on the screen, from `start` and `length`.
fn keep_inside(at: i32, size: i32, start: i32, length: i32) -> i32 {
    at.min(start + length - size).max(start)
}

/// Gives the open mini-player the size of `style`, moved if it would leave the screen.
pub fn fit(app: &AppHandle, style: MiniStyle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    // GTK ignores a new size on a window that cannot be resized.
    #[cfg(target_os = "linux")]
    let _ = window.set_resizable(true);
    if let Err(e) = window.set_size(style.size()) {
        warn!(error = %e, "could not resize the mini-player");
    }
    #[cfg(target_os = "linux")]
    let _ = window.set_resizable(false);
    keep_on_screen(&window, style.size());
}

/// Moves a window of `size` back if part of it left the screen it is on.
pub fn keep_on_screen(window: &WebviewWindow, size: LogicalSize<f64>) {
    let (Ok(Some(screen)), Ok(at)) = (window.current_monitor(), window.outer_position()) else {
        return;
    };
    let size = size.to_physical::<i32>(screen.scale_factor());
    let area = screen.work_area();
    let to = PhysicalPosition::new(
        keep_inside(at.x, size.width, area.position.x, area.size.width as i32),
        keep_inside(at.y, size.height, area.position.y, area.size.height as i32),
    );
    if to != at {
        let _ = window.set_position(to);
    }
}

pub fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL).is_some()
}

/// Opens the mini-player, or goes back to the main window when it is open.
pub fn toggle(app: &AppHandle) {
    if is_open(app) { close(app) } else { open(app) }
}

/// Opens the mini-player and hides the main window.
pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let style = style(app);
    let size = style.size();
    let page = format!("index.html?view=mini&style={}", style.name());
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page.into()))
        .title("Melo")
        .inner_size(size.width, size.height)
        .resizable(false)
        .maximizable(false)
        .decorations(false)
        .always_on_top(true)
        .build();
    match built {
        Ok(_) => {
            if let Some(main) = app.get_webview_window("main") {
                let _ = main.hide();
            }
        }
        Err(e) => warn!(error = %e, "could not open the mini-player"),
    }
}

/// Closes the mini-player and brings the main window back.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
    crate::tray::show_main_window(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_stays_on_its_screen() {
        // Where it is, when it fits there.
        assert_eq!(keep_inside(100, 400, 0, 1920), 100);
        // Pulled back from the right, and from the left on a second screen.
        assert_eq!(keep_inside(1800, 400, 0, 1920), 1520);
        assert_eq!(keep_inside(-2000, 400, -1920, 1920), -1920);
        // Bigger than the screen: its start is what shows.
        assert_eq!(keep_inside(50, 900, 0, 800), 0);
    }
}
