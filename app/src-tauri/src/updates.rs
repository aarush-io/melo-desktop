//! Signed auto-update through Tauri's updater: release builds carry a public key, and every
//! update package must be signed with the matching private key or it is refused.
//!
//! Stable copies read the `latest.json` of melo-desktop's newest GitHub release. Copies on
//! the private beta also ask the Melo update service, which hands betas only to devices
//! that joined with a code, and take whichever of the two is newer. A beta check that fails
//! (no network, the service is down, the device was removed from the beta) quietly falls
//! back to stable updates.
//!
//! Builds made without a key (local and pull-request builds) say updates aren't set up.

use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use melo_models::{Settings, UpdateChannel};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_updater::{Update, UpdaterExt};
use tracing::{info, warn};

use crate::secret_store::SecretStore;
use crate::state::AppState;

/// How often Melo looks again while it stays open.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const KEYCHAIN_ENTRY: &str = "Beta updates key";
/// Marks the beta token file's format.
const MAGIC: &[u8] = b"MELOBT1";

/// Managed by Tauri: the update found by the last check, ready to install.
#[derive(Default)]
pub struct Updates {
    found: Mutex<Option<Update>>,
    /// The last version the background check told the UI about, so "Later" holds until
    /// a newer one comes out or Melo restarts.
    announced: Mutex<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

impl UpdateInfo {
    fn of(update: &Update) -> Self {
        Self {
            version: update.version.clone(),
            notes: update.body.clone(),
        }
    }
}

/// The Melo update service that serves betas, set when the release workflow builds Melo
/// (`MELO_BETA_SERVICE`). Builds without it offer no beta.
pub fn beta_service() -> Option<&'static str> {
    service_address(option_env!("MELO_BETA_SERVICE"))
}

fn service_address(raw: Option<&'static str>) -> Option<&'static str> {
    raw.map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| s.starts_with("https://"))
}

/// Whether this build of Melo is itself a beta, such as 1.1.0-beta.2.
pub fn is_prerelease(version: &str) -> bool {
    semver::Version::parse(version).is_ok_and(|v| !v.pre.is_empty())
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

// The beta

/// The device token the update service gave this computer when it joined the beta. It is
/// kept encrypted, with the key in the system keychain, like the YouTube Music session.
pub struct BetaToken(SecretStore);

impl BetaToken {
    pub fn new(data_dir: &Path) -> Self {
        Self(SecretStore {
            file: data_dir.join("beta-token.bin"),
            key_file: data_dir.join("beta-token.key"),
            keychain_entry: KEYCHAIN_ENTRY,
            magic: MAGIC,
        })
    }

    pub fn load(&self) -> Option<String> {
        let plain = self.0.load()?;
        let token = String::from_utf8(plain).ok()?;
        let token = token.trim();
        (!token.is_empty()).then(|| token.to_owned())
    }

    fn save(&self, token: &str) -> std::io::Result<()> {
        self.0.save(token.as_bytes())
    }
}

/// What the Settings screen shows about the beta.
#[derive(Debug, Clone, Serialize)]
pub struct BetaStatus {
    /// This build can update itself and knows the update service, so it can join.
    pub offered: bool,
    /// This computer has joined with a code.
    pub joined: bool,
    /// The running Melo is itself a beta.
    pub prerelease: bool,
}

pub fn beta_status(app: &AppHandle) -> BetaStatus {
    BetaStatus {
        offered: configured(app) && beta_service().is_some(),
        joined: app.state::<BetaToken>().load().is_some(),
        prerelease: is_prerelease(env!("CARGO_PKG_VERSION")),
    }
}

#[derive(Serialize)]
struct Activation<'a> {
    code: &'a str,
    /// The kind of computer, so the beta's list of devices says more than a code. No name,
    /// account or address.
    system: String,
}

#[derive(Deserialize)]
struct Activated {
    token: String,
}

/// Turns a code from Discord into this computer's place on the beta. Blocking.
pub fn join(app: &AppHandle, code: &str) -> Result<(), String> {
    let Some(service) = beta_service() else {
        return Err("this build of Melo can't join the beta".into());
    };
    let code = code.trim();
    if code.is_empty() {
        return Err("enter the code you were given".into());
    }
    let body = serde_json::to_vec(&Activation {
        code,
        system: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    })
    .map_err(|e| e.to_string())?;
    let reply = melo_net::Http::new()
        .raw(
            "POST",
            &format!("{service}/beta/activate"),
            &[("Content-Type", "application/json")],
            Some(&body),
        )
        .map_err(|e| format!("could not reach Melo's update service: {e}"))?;
    if reply.status != 200 {
        return Err(join_refusal(reply.status).into());
    }
    let activated: Activated = serde_json::from_slice(&reply.body)
        .map_err(|_| "Melo's update service sent an answer Melo doesn't understand")?;
    app.state::<BetaToken>()
        .save(&activated.token)
        .map_err(|e| format!("could not save your beta place: {e}"))?;
    info!("joined the private beta");
    Ok(())
}

/// What to tell the tester when the update service turns a code down.
fn join_refusal(status: u16) -> &'static str {
    match status {
        400 | 404 => "That code isn't right. Check it against the one you were given.",
        409 => {
            "That code has already been used. Each code works on one computer, so ask for a new one."
        }
        403 => "That code has been turned off. Ask for a new one.",
        429 => "Too many tries. Wait a minute and try again.",
        _ => "Melo's update service couldn't take the code just now. Try again later.",
    }
}

// Looking for updates

/// The newer of the stable and beta answers. A beta check that failed counts as no beta,
/// so testers keep getting stable updates; only a failed stable check with nothing from
/// the beta is an error.
fn pick_newer<T>(
    stable: Result<Option<T>, String>,
    beta: Option<Result<Option<T>, String>>,
    version: impl Fn(&T) -> semver::Version,
) -> Result<Option<T>, String> {
    let beta = match beta {
        Some(Ok(found)) => found,
        Some(Err(e)) => {
            warn!(error = %e, "could not look for a beta, so only stable updates were checked");
            None
        }
        None => None,
    };
    match (stable, beta) {
        (Ok(Some(s)), Some(b)) => Ok(Some(if version(&b) > version(&s) { b } else { s })),
        (Ok(s), b) => Ok(b.or(s)),
        (Err(e), Some(b)) => {
            warn!(error = %e, "could not look for a stable update");
            Ok(Some(b))
        }
        (Err(e), None) => Err(e),
    }
}

fn version_of(update: &Update) -> semver::Version {
    semver::Version::parse(&update.version).unwrap_or(semver::Version::new(0, 0, 0))
}

fn beta_endpoint(service: &str) -> Result<Url, String> {
    Url::parse(&format!("{service}/beta/latest.json")).map_err(|e| e.to_string())
}

/// Asks the update service for the newest beta, when this computer is on the beta.
async fn check_beta(
    app: &AppHandle,
    settings: &Settings,
) -> Option<Result<Option<Update>, String>> {
    if settings.update_channel != UpdateChannel::Beta {
        return None;
    }
    let service = beta_service()?;
    let token = app.state::<BetaToken>().load()?;
    let endpoint = match beta_endpoint(service) {
        Ok(endpoint) => endpoint,
        Err(e) => return Some(Err(e)),
    };
    let updater = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .and_then(|b| b.header("Authorization", format!("Bearer {token}")))
        .and_then(|b| b.build());
    Some(match updater {
        Ok(updater) => updater.check().await.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    })
}

pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !configured(app) {
        return Err("updates aren't set up in this build".into());
    }
    let settings = app.state::<AppState>().settings();
    // The stable check carries no beta token: it goes to GitHub, not to Melo's service.
    let stable = match app.updater() {
        Ok(updater) => updater.check().await.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    let beta = check_beta(app, &settings).await;
    let update = pick_newer(stable, beta, version_of)?;
    remember(app, update)
}

/// Looks for the newest stable version even though it is older than this beta, for a
/// tester who left the beta and wants stable back now instead of waiting for the next
/// stable release to pass their beta.
pub async fn check_stable_to_go_back(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !configured(app) {
        return Err("updates aren't set up in this build".into());
    }
    if !is_prerelease(env!("CARGO_PKG_VERSION")) {
        return Err("this is already a stable version of Melo".into());
    }
    let updater = app
        .updater_builder()
        .version_comparator(|current, remote| remote.version != current)
        .build()
        .map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    remember(app, update)
}

fn remember(app: &AppHandle, update: Option<Update>) -> Result<Option<UpdateInfo>, String> {
    let info = update.as_ref().map(UpdateInfo::of);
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
    // Shown once by the new version, as "What's new".
    let notes = UpdateInfo::of(&update);
    if let Ok(db) = app.state::<AppState>().db.lock() {
        let _ = db.put_cached("app", "whats_new", &notes);
    }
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

/// The notes of the update that installed this version, once: the first time this version
/// asks after the update.
pub fn whats_new(app: &AppHandle) -> Option<UpdateInfo> {
    let state = app.state::<AppState>();
    let db = state.db.lock().ok()?;
    let saved: UpdateInfo = db.cached("app", "whats_new", i64::MAX).ok()??;
    if saved.version != env!("CARGO_PKG_VERSION") {
        // An install that didn't finish; the next install replaces it.
        return None;
    }
    let _ = db.remove_cached("app", "whats_new");
    Some(saved)
}

/// Looks for an update a little after start and then every few hours, while the setting is
/// on, and tells the UI about each new version once.
pub fn check_in_background(app: AppHandle) {
    if !configured(&app) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio_sleep(Duration::from_secs(30)).await;
        loop {
            let settings = app.state::<AppState>().settings();
            if settings.check_updates && !settings.offline_mode {
                match check(&app).await {
                    Ok(Some(info)) => announce(&app, info),
                    Ok(None) => info!("Melo is up to date"),
                    Err(e) => warn!(error = %e, "could not look for updates"),
                }
            }
            tokio_sleep(CHECK_EVERY).await;
        }
    });
}

fn announce(app: &AppHandle, info: UpdateInfo) {
    let updates = app.state::<Updates>();
    let Ok(mut announced) = updates.announced.lock() else {
        return;
    };
    if announced.as_deref() == Some(info.version.as_str()) {
        return;
    }
    *announced = Some(info.version.clone());
    let _ = app.emit("app://update", info);
}

async fn tokio_sleep(d: Duration) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &&str) -> semver::Version {
        semver::Version::parse(s).unwrap()
    }

    fn found(s: &'static str) -> Result<Option<&'static str>, String> {
        Ok(Some(s))
    }

    #[test]
    fn only_a_plain_appimage_replaces_itself() {
        assert!(self_replacing(|n| n == "APPIMAGE"));
        assert!(!self_replacing(|_| false));
        assert!(!self_replacing(|n| n == "FLATPAK_ID"));
        assert!(!self_replacing(|_| true));
    }

    #[test]
    fn betas_are_told_apart_from_stable_versions() {
        assert!(is_prerelease("1.0.0-beta.1"));
        assert!(is_prerelease("1.1.0-beta.12"));
        assert!(!is_prerelease("1.0.0"));
        assert!(!is_prerelease("not a version"));
    }

    #[test]
    fn the_newer_of_stable_and_beta_wins() {
        assert_eq!(
            pick_newer(found("1.0.0"), Some(found("1.1.0-beta.1")), v),
            found("1.1.0-beta.1")
        );
        // A stable release passes every beta of its own version.
        assert_eq!(
            pick_newer(found("1.1.0"), Some(found("1.1.0-beta.3")), v),
            found("1.1.0")
        );
        // beta.10 comes after beta.9, not before beta.2.
        assert_eq!(
            pick_newer(found("1.1.0-beta.9"), Some(found("1.1.0-beta.10")), v),
            found("1.1.0-beta.10")
        );
        assert_eq!(
            pick_newer(Ok(None), Some(found("1.1.0-beta.1")), v),
            found("1.1.0-beta.1")
        );
        assert_eq!(
            pick_newer(found("1.0.1"), Some(Ok(None)), v),
            found("1.0.1")
        );
        assert_eq!(pick_newer::<&str>(Ok(None), None, v), Ok(None));
    }

    #[test]
    fn a_failed_beta_check_falls_back_to_stable() {
        assert_eq!(
            pick_newer(found("1.0.1"), Some(Err("401".into())), v),
            found("1.0.1")
        );
        assert_eq!(
            pick_newer(Err("offline".into()), Some(found("1.1.0-beta.1")), v),
            found("1.1.0-beta.1")
        );
        assert_eq!(
            pick_newer::<&str>(Err("offline".into()), Some(Err("offline".into())), v),
            Err("offline".into())
        );
    }

    #[test]
    fn only_an_https_service_counts() {
        assert_eq!(
            service_address(Some(" https://melo-updates.example.workers.dev/ ")),
            Some("https://melo-updates.example.workers.dev")
        );
        assert_eq!(service_address(Some("")), None);
        assert_eq!(service_address(Some("http://insecure.example")), None);
        assert_eq!(service_address(None), None);
        assert_eq!(
            beta_endpoint("https://melo-updates.example.workers.dev")
                .unwrap()
                .as_str(),
            "https://melo-updates.example.workers.dev/beta/latest.json"
        );
    }

    #[test]
    fn refused_codes_get_a_plain_reason() {
        assert!(join_refusal(409).contains("already been used"));
        assert!(join_refusal(404).contains("isn't right"));
        assert!(join_refusal(500).contains("Try again later"));
    }
}
