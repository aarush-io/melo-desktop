//! Desktop lyrics: the line being sung, in a see-through window over everything else. Unlocked,
//! it is dragged where it should be; locked, clicks go through it to what is underneath.
//!
//! What it looks like is kept apart from the settings, which the main window saves as a whole
//! and would put back to what it last knew. The page is src/screens/DesktopLyrics.svelte.

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use tracing::warn;

use crate::state::AppState;

pub const LABEL: &str = "desktop-lyrics";
const KEY: &str = "desktop_lyrics";
/// The room left under it, above the taskbar, before it is first moved.
const ABOVE_EDGE: f64 = 48.0;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DesktopLyrics {
    pub on: bool,
    pub locked: bool,
    /// Percent of the usual size, 60 to 200.
    pub size: u16,
    /// `#rrggbb`, or empty to follow the cover.
    pub colour: String,
    /// Where it was left, in screen pixels.
    pub at: Option<(i32, i32)>,
}

impl Default for DesktopLyrics {
    fn default() -> Self {
        Self {
            on: false,
            locked: false,
            size: 100,
            colour: String::new(),
            at: None,
        }
    }
}

/// What to change; the rest stays.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Change {
    pub on: Option<bool>,
    pub locked: Option<bool>,
    pub size: Option<u16>,
    pub colour: Option<String>,
}

impl DesktopLyrics {
    fn with(mut self, change: Change) -> Self {
        // Turned on, it can always be moved first: a locked window has no buttons.
        if change.on == Some(true) && !self.on {
            self.locked = false;
        }
        self.on = change.on.unwrap_or(self.on);
        self.locked = change.locked.unwrap_or(self.locked);
        self.size = change.size.unwrap_or(self.size).clamp(60, 200);
        self.colour = change.colour.unwrap_or(self.colour);
        self
    }

    /// The window's size: two rows of words, and the buttons above them.
    fn window(&self) -> LogicalSize<f64> {
        let k = f64::from(self.size) / 100.0;
        LogicalSize::new((820.0 * k).max(460.0), 104.0 * k + 52.0)
    }
}

pub fn get(app: &AppHandle) -> DesktopLyrics {
    app.try_state::<AppState>()
        .and_then(|s| {
            let db = s.db.lock().ok()?;
            db.cached("app", KEY, i64::MAX).ok()?
        })
        .unwrap_or_default()
}

fn keep(app: &AppHandle, value: &DesktopLyrics) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Ok(db) = state.db.lock() else { return };
    if let Err(e) = db.put_cached("app", KEY, value) {
        warn!(error = %e, "could not keep the desktop lyrics");
    }
}

/// Changes it and shows the change. Not on the main thread: a window made there stays blank
/// on Windows.
pub fn change(app: &AppHandle, change: Change) -> DesktopLyrics {
    let before = get(app);
    let now = before.clone().with(change);
    keep(app, &now);
    if !now.on {
        close(app);
    } else if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.set_ignore_cursor_events(now.locked);
        if now.size != before.size {
            #[cfg(target_os = "linux")]
            let _ = window.set_resizable(true);
            let _ = window.set_size(now.window());
            #[cfg(target_os = "linux")]
            let _ = window.set_resizable(false);
            crate::mini::keep_on_screen(&window, now.window());
        }
    } else {
        open(app, &now);
    }
    crate::tray::update_lyrics(app, &now);
    let _ = app.emit("desktop-lyrics://changed", &now);
    now
}

/// The same from the tray, whose menu runs on the main thread.
pub fn change_later(app: &AppHandle, what: Change) {
    let app = app.clone();
    std::thread::spawn(move || change(&app, what));
}

/// Its key: locks or unlocks it, or shows it when it is off.
pub fn hotkey(app: &AppHandle) {
    let now = get(app);
    let what = if now.on {
        Change {
            locked: Some(!now.locked),
            ..Default::default()
        }
    } else {
        Change {
            on: Some(true),
            ..Default::default()
        }
    };
    change_later(app, what);
}

/// Shows it again if it was on when Melo last ran.
pub fn restore(app: &AppHandle) {
    let now = get(app);
    crate::tray::update_lyrics(app, &now);
    if now.on {
        let app = app.clone();
        std::thread::spawn(move || open(&app, &now));
    }
}

/// Takes the window away, leaving it on for the next start.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.destroy();
    }
}

/// It was dragged: remembers where it is.
pub fn moved(app: &AppHandle) {
    if let Some(at) = app
        .get_webview_window(LABEL)
        .and_then(|w| w.outer_position().ok())
    {
        let mut now = get(app);
        now.at = Some((at.x, at.y));
        keep(app, &now);
    }
}

fn open(app: &AppHandle, now: &DesktopLyrics) {
    let size = now.window();
    let page = WebviewUrl::App("index.html?view=desktop-lyrics".into());
    let built = WebviewWindowBuilder::new(app, LABEL, page)
        .title("Melo lyrics")
        .inner_size(size.width, size.height)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        // It never takes the keyboard from the app in use.
        .focused(false)
        .focusable(false)
        .visible(false)
        .build();
    match built {
        Ok(window) => {
            place(&window, now);
            let _ = window.set_ignore_cursor_events(now.locked);
            let _ = window.show();
        }
        Err(e) => warn!(error = %e, "could not open the desktop lyrics"),
    }
}

/// Where it was left if that is still on a screen, or low in the middle of the main one.
fn place(window: &WebviewWindow, now: &DesktopLyrics) {
    let on_a_screen = |(x, y): (i32, i32)| {
        window.available_monitors().is_ok_and(|all| {
            all.iter().any(|m| {
                let (at, size) = (m.position(), m.size());
                (at.x - 40..at.x + size.width as i32 - 40).contains(&x)
                    && (at.y - 40..at.y + size.height as i32 - 40).contains(&y)
            })
        })
    };
    if let Some((x, y)) = now.at.filter(|at| on_a_screen(*at)) {
        let _ = window.set_position(PhysicalPosition::new(x, y));
        crate::mini::keep_on_screen(window, now.window());
    } else if let Ok(Some(screen)) = window.primary_monitor() {
        let size = now.window().to_physical::<i32>(screen.scale_factor());
        let area = screen.work_area();
        let gap = (ABOVE_EDGE * screen.scale_factor()) as i32;
        let _ = window.set_position(PhysicalPosition::new(
            area.position.x + (area.size.width as i32 - size.width) / 2,
            area.position.y + area.size.height as i32 - size.height - gap,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_keeps_the_rest() {
        let now = DesktopLyrics {
            on: true,
            locked: true,
            at: Some((5, 6)),
            ..Default::default()
        };
        let next = now.clone().with(Change {
            size: Some(900),
            ..Default::default()
        });
        assert_eq!(next, DesktopLyrics { size: 200, ..now });
    }

    #[test]
    fn it_opens_unlocked() {
        let was = DesktopLyrics {
            locked: true,
            ..Default::default()
        };
        let on = |b| Change {
            on: Some(b),
            ..Default::default()
        };
        assert!(!was.clone().with(on(true)).locked);
        // Already on: turning it on again changes nothing.
        let locked = DesktopLyrics { on: true, ..was };
        assert!(locked.with(on(true)).locked);
    }
}
