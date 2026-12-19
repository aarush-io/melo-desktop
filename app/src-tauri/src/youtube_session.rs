//! Signing in to YouTube Music.
//!
//! A window shows Google's own sign-in page; Melo never sees the password. Once the window
//! reaches YouTube Music signed in, Melo reads the cookies Google left and uses them for its
//! requests. They are kept encrypted on disk, with the key in the system's keychain (or, where
//! there is none, in a file only this user can read), so the session lasts across restarts.

use std::path::{Path, PathBuf};

use chacha20poly1305::aead::{Aead, KeyInit, OsRng};
use chacha20poly1305::{AeadCore, ChaCha20Poly1305, Key, Nonce};
use melo_models::{YouTubeAccount, YouTubeSession};
use melo_youtube::Auth;
use serde_json::json;
use tauri::{
    AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder, webview::PageLoadEvent,
};
use tracing::{info, warn};

use crate::youtube::YouTubeService;

const SIGN_IN_WINDOW: &str = "youtube-sign-in";
const REFRESH_WINDOW: &str = "youtube-refresh";
const MUSIC_URL: &str = "https://music.youtube.com/";
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
/// Google turns away sign-ins from pages it thinks are embedded in an app, so the window says
/// it is a desktop browser.
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36 Edg/138.0.0.0";
const KEYCHAIN_SERVICE: &str = "Melo Desktop";
const KEYCHAIN_ENTRY: &str = "YouTube Music session key";
/// Marks the session file's format.
const MAGIC: &[u8] = b"MELOYT1";

/// The saved session, encrypted.
pub struct SessionStore {
    file: PathBuf,
    /// Holds the key where there is no keychain.
    key_file: PathBuf,
}

impl SessionStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            file: data_dir.join("youtube-session.bin"),
            key_file: data_dir.join("youtube-session.key"),
        }
    }

    pub fn load(&self) -> Option<Auth> {
        let bytes = std::fs::read(&self.file).ok()?;
        let key = self.key(false)?;
        let plain = decrypt(&key, &bytes)?;
        let value: serde_json::Value = serde_json::from_slice(&plain).ok()?;
        Some(Auth {
            cookies: value["cookies"].as_str()?.to_string(),
            sapisid: value["sapisid"].as_str()?.to_string(),
            auth_user: value["auth_user"]
                .as_u64()
                .and_then(|u| u32::try_from(u).ok())
                .unwrap_or(0),
            page_id: value["page_id"].as_str().map(str::to_string),
        })
    }

    pub fn save(&self, auth: &Auth) {
        let Some(key) = self.key(true) else {
            warn!("no key to protect the YouTube Music session; it won't be remembered");
            return;
        };
        let plain = json!({
            "cookies": auth.cookies,
            "sapisid": auth.sapisid,
            "auth_user": auth.auth_user,
            "page_id": auth.page_id,
        })
        .to_string();
        let Some(bytes) = encrypt(&key, plain.as_bytes()) else {
            return;
        };
        if let Some(dir) = self.file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = write_private(&self.file, &bytes) {
            warn!(error = %e, "could not save the YouTube Music session");
        }
    }

    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.file);
        let _ = std::fs::remove_file(&self.key_file);
        if let Ok(entry) = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ENTRY) {
            let _ = entry.delete_credential();
        }
    }

    /// The encryption key: from the keychain, or the key file where there is no keychain.
    /// `create` makes one when there is none yet.
    fn key(&self, create: bool) -> Option<[u8; 32]> {
        match keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_ENTRY) {
            Ok(entry) => match entry.get_password() {
                Ok(hex) => return from_hex(&hex),
                Err(keyring::Error::NoEntry) if create => {
                    let key = new_key();
                    if entry.set_password(&to_hex(&key)).is_ok() {
                        return Some(key);
                    }
                }
                Err(keyring::Error::NoEntry) => {}
                Err(e) => warn!(error = %e, "the system keychain is unavailable"),
            },
            Err(e) => warn!(error = %e, "the system keychain is unavailable"),
        }
        if let Some(key) = std::fs::read_to_string(&self.key_file)
            .ok()
            .and_then(|hex| from_hex(hex.trim()))
        {
            return Some(key);
        }
        if !create {
            return None;
        }
        let key = new_key();
        if let Some(dir) = self.key_file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        write_private(&self.key_file, to_hex(&key).as_bytes()).ok()?;
        Some(key)
    }
}

fn new_key() -> [u8; 32] {
    ChaCha20Poly1305::generate_key(&mut OsRng).into()
}

fn encrypt(key: &[u8; 32], plain: &[u8]) -> Option<Vec<u8>> {
    let cipher = ChaCha20Poly1305::new(Key::from_slice(key));
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let sealed = cipher.encrypt(&nonce, plain).ok()?;
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Some(out)
}

fn decrypt(key: &[u8; 32], bytes: &[u8]) -> Option<Vec<u8>> {
    let rest = bytes.strip_prefix(MAGIC)?;
    if rest.len() < 12 {
        return None;
    }
    let (nonce, sealed) = rest.split_at(12);
    ChaCha20Poly1305::new(Key::from_slice(key))
        .decrypt(Nonce::from_slice(nonce), sealed)
        .ok()
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(out)
}

/// Writes a file only this user can read.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&tmp)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(tmp, path)
}

/// Picks up the saved session when Melo starts, then lets Google refresh its cookies in the
/// background.
pub fn restore(app: &AppHandle) {
    let service = app.state::<YouTubeService>();
    let Some(auth) = service.store.load() else {
        return;
    };
    info!("YouTube Music session restored");
    service.yt.set_auth(Some(auth));
    if let Err(e) = open_hidden_refresh(app) {
        warn!(error = %e, "could not refresh the YouTube Music session");
    }
}

/// Opens Google's sign-in page in its own window.
pub fn open_sign_in(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(SIGN_IN_WINDOW) {
        window.unminimize()?;
        return window.set_focus();
    }
    let url: Url = SIGN_IN_URL
        .parse()
        .map_err(|_| tauri::Error::InvalidWebviewUrl("sign-in"))?;
    let mut builder = WebviewWindowBuilder::new(app, SIGN_IN_WINDOW, WebviewUrl::External(url))
        .title("Sign in to YouTube Music")
        .inner_size(480.0, 720.0)
        .center();
    // Owned by the main window, so it stays in front of it when the main window is clicked,
    // and minimizes with it.
    if let Some(main) = app.get_webview_window("main") {
        builder = builder.parent(&main)?;
    }
    builder
        .user_agent(BROWSER_USER_AGENT)
        .on_navigation(|url| url.scheme() == "https")
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished && is_music(payload.url()) {
                let app = window.app_handle().clone();
                // Cookies are read off the UI thread; WebView2 deadlocks otherwise.
                std::thread::spawn(move || {
                    if take_cookies(&app, SIGN_IN_WINDOW) {
                        if let Some(w) = app.get_webview_window(SIGN_IN_WINDOW) {
                            let _ = w.close();
                        }
                        let _ = app.emit("youtube://session", ());
                    }
                });
            }
        })
        .build()?;
    Ok(())
}

/// Loads YouTube Music out of sight, so Google can renew the session's cookies.
fn open_hidden_refresh(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(REFRESH_WINDOW).is_some() {
        return Ok(());
    }
    let url: Url = MUSIC_URL
        .parse()
        .map_err(|_| tauri::Error::InvalidWebviewUrl("music"))?;
    WebviewWindowBuilder::new(app, REFRESH_WINDOW, WebviewUrl::External(url))
        .visible(false)
        .skip_taskbar(true)
        .user_agent(BROWSER_USER_AGENT)
        .on_navigation(|url| url.scheme() == "https")
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished && is_music(payload.url()) {
                let app = window.app_handle().clone();
                std::thread::spawn(move || {
                    take_cookies(&app, REFRESH_WINDOW);
                    if let Some(w) = app.get_webview_window(REFRESH_WINDOW) {
                        let _ = w.close();
                    }
                });
            }
        })
        .build()?;
    Ok(())
}

fn is_music(url: &Url) -> bool {
    url.scheme() == "https" && url.host_str() == Some("music.youtube.com")
}

/// Reads the window's cookies for YouTube Music and, if they hold a session, uses and saves
/// it. The account picked before is kept.
fn take_cookies(app: &AppHandle, label: &str) -> bool {
    let Some(window) = app.get_webview_window(label) else {
        return false;
    };
    let Ok(url) = MUSIC_URL.parse::<Url>() else {
        return false;
    };
    let cookies = match window.cookies_for_url(url) {
        Ok(c) => c,
        Err(e) => {
            warn!(error = %e, "could not read YouTube Music's cookies");
            return false;
        }
    };
    let pairs: Vec<(String, String)> = cookies
        .iter()
        .map(|c| (c.name().to_string(), c.value().to_string()))
        .collect();
    let Some(mut auth) = Auth::from_cookies(&pairs) else {
        return false;
    };
    let service = app.state::<YouTubeService>();
    if let Some(old) = service.yt.auth() {
        auth.auth_user = old.auth_user;
        auth.page_id = old.page_id;
    }
    service.store.save(&auth);
    service.yt.set_auth(Some(auth));
    info!(window = label, "YouTube Music session saved");
    true
}

/// Who is signed in, as YouTube Music says.
pub fn session(service: &YouTubeService) -> YouTubeSession {
    if !service.yt.signed_in() {
        return YouTubeSession::default();
    }
    let account = service
        .yt
        .accounts()
        .inspect_err(|e| warn!(error = %e, "could not read YouTube Music's accounts"))
        .ok()
        .and_then(|list| list.into_iter().find(|a| a.selected));
    YouTubeSession {
        signed_in: true,
        account,
    }
}

/// Switches to another account the session can use, such as a brand account.
pub fn use_account(service: &YouTubeService, account: &YouTubeAccount) {
    let Some(mut auth) = service.yt.auth() else {
        return;
    };
    auth.auth_user = account.auth_user;
    auth.page_id.clone_from(&account.page_id);
    service.store.save(&auth);
    service.yt.set_auth(Some(auth));
}

/// Forgets the session and removes Google's cookies from Melo's web views.
pub fn sign_out(app: &AppHandle) {
    let service = app.state::<YouTubeService>();
    service.yt.set_auth(None);
    service.store.clear();
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match window.cookies() {
        Ok(cookies) => {
            for cookie in cookies {
                let google = cookie.domain().is_some_and(|d| {
                    let d = d.trim_start_matches('.');
                    d == "google.com"
                        || d.ends_with(".google.com")
                        || d == "youtube.com"
                        || d.ends_with(".youtube.com")
                });
                if google {
                    let _ = window.delete_cookie(cookie);
                }
            }
        }
        Err(e) => warn!(error = %e, "could not clear Google's cookies"),
    }
    info!("signed out of YouTube Music");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_sessions_open_only_with_their_key() {
        let key = new_key();
        let sealed = encrypt(&key, b"cookies").unwrap();
        assert!(sealed.starts_with(MAGIC));
        assert!(!sealed.windows(7).any(|w| w == b"cookies"));
        assert_eq!(decrypt(&key, &sealed).unwrap(), b"cookies");
        assert!(decrypt(&new_key(), &sealed).is_none());
        assert!(decrypt(&key, b"MELOYT1short").is_none());
    }

    #[test]
    fn keys_round_trip_through_hex() {
        let key = new_key();
        assert_eq!(from_hex(&to_hex(&key)), Some(key));
        assert_eq!(from_hex("zz"), None);
    }

    #[test]
    fn the_session_file_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        write_private(&path, b"x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
    }
}
