//! `melo://` links and a second launch of Melo: both bring the open window forward, and a
//! link is handed to the UI to act on.

use melo_models::MeloLink;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{info, warn};

/// Shows and focuses the main window.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Acts on links Melo was opened with.
pub fn open(app: &AppHandle, urls: impl IntoIterator<Item = String>) {
    for url in urls {
        match MeloLink::parse(&url) {
            Some(link) => {
                info!(?link, "opening a link");
                show_main(app);
                let _ = app.emit("app://link", link);
            }
            None => warn!(%url, "ignoring a link Melo doesn't understand"),
        }
    }
}
