//! Signed auto-update through Tauri's updater: release builds carry a public key, and every
//! update package must be signed with the matching private key or it is refused.
//!
//! Builds made without a key (local and pull-request builds) say updates aren't set up.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};
use tracing::{info, warn};

use crate::state::AppState;

/// Managed by Tauri: the update found by the last check, ready to install.
#[derive(Default)]
pub struct Updates {
    found: Mutex<Option<Update>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

/// Whether this build can update itself: it carries a key and somewhere to look, and no
/// package manager looks after it. On Linux only the AppImage replaces itself; the deb, rpm
/// and Flatpak get new versions from the system's own updates.
pub fn configured(app: &AppHandle) -> bool {
    if cfg!(target_os = "linux") && !self_replacing(|name| std::env::var_os(name).is_some()) {
        return false;
    }
    let config = app.config().plugins.0.get("updater");
    let pubkey = config
        .and_then(|c| c.get("pubkey"))
        .and_then(|k| k.as_str())
        .unwrap_or_default();
    let endpoints = config
        .and_then(|c| c.get("endpoints"))
        .and_then(|e| e.as_array())
        .is_some_and(|e| !e.is_empty());
    !pubkey.trim().is_empty() && endpoints
}

/// On Linux: an AppImage that isn't running inside Flatpak.
fn self_replacing(has: impl Fn(&str) -> bool) -> bool {
    has("APPIMAGE") && !has("FLATPAK_ID")
}

pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !configured(app) {
        return Err("updates aren't set up in this build".into());
    }
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
    });
    if let Some(info) = &info {
        info!(version = %info.version, "an update is available");
    }
    *app.state::<Updates>()
        .found
        .lock()
        .map_err(|e| e.to_string())? = update;
    Ok(info)
}

/// Downloads and installs the update found by the last check, then restarts Melo.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let update = app
        .state::<Updates>()
        .found
        .lock()
        .map_err(|e| e.to_string())?
        .take()
        .ok_or("look for an update first")?;
    let progress = app.clone();
    let mut received = 0u64;
    update
        .download_and_install(
            move |chunk, total| {
                received += chunk as u64;
                let _ = progress.emit("app://update-progress", (received, total));
            },
            || info!("update downloaded"),
        )
        .await
        .map_err(|e| e.to_string())?;
    info!("update installed, restarting");
    app.restart();
}

/// Looks for an update a little after start, when the setting is on, and tells the UI.
pub fn check_in_background(app: AppHandle) {
    let settings = app.state::<AppState>().settings();
    if !configured(&app) || !settings.check_updates || settings.offline_mode {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio_sleep(Duration::from_secs(30)).await;
        match check(&app).await {
            Ok(Some(info)) => {
                let _ = app.emit("app://update", info);
            }
            Ok(None) => info!("Melo is up to date"),
            Err(e) => warn!(error = %e, "could not look for updates"),
        }
    });
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

#[cfg(test)]
mod tests {
    use super::self_replacing;

    #[test]
    fn only_a_plain_appimage_replaces_itself() {
        assert!(self_replacing(|n| n == "APPIMAGE"));
        assert!(!self_replacing(|_| false));
        assert!(!self_replacing(|n| n == "FLATPAK_ID"));
        assert!(!self_replacing(|_| true));
    }
}
