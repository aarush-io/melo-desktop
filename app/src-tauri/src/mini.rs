//! The mini-player: a small window that stays on top, in place of the main one.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tracing::warn;

pub const LABEL: &str = "mini";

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
    let built =
        WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html?view=mini".into()))
            .title("Melo")
            .inner_size(400.0, 124.0)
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
