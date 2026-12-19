//! Signing in to YouTube Music.
//!
//! A window shows Google's own sign-in page; Melo never sees the password. Once the window
//! reaches YouTube Music signed in, Melo reads the cookies Google left and uses them for its
//! requests. They are kept encrypted on disk, with the key in the system's keychain (or, where
//! there is none, in a file only this user can read), so the session lasts across restarts.

use std::path::Path;

use melo_models::{YouTubeAccount, YouTubeSession};
use melo_youtube::Auth;
use serde_json::json;
use tauri::{
    AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder, webview::PageLoadEvent,
};
use tracing::{info, warn};

use crate::secret_store::SecretStore;
use crate::youtube::YouTubeService;

const SIGN_IN_WINDOW: &str = "youtube-sign-in";
const REFRESH_WINDOW: &str = "youtube-refresh";
const MUSIC_URL: &str = "https://music.youtube.com/";
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
/// Google turns away sign-ins from pages it thinks are embedded in an app, so the window says
/// it is a desktop browser.
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/138.0.0.0 Safari/537.36 Edg/138.0.0.0";
const KEYCHAIN_ENTRY: &str = "YouTube Music session key";
/// Marks the session file's format.
const MAGIC: &[u8] = b"MELOYT1";

/// The saved session, encrypted.
pub struct SessionStore(SecretStore);

impl SessionStore {
    pub fn new(data_dir: &Path) -> Self {
        Self(SecretStore {
            file: data_dir.join("youtube-session.bin"),
            key_file: data_dir.join("youtube-session.key"),
            keychain_entry: KEYCHAIN_ENTRY,
            magic: MAGIC,
        })
    }

    pub fn load(&self) -> Option<Auth> {
        let plain = self.0.load()?;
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
        let plain = json!({
            "cookies": auth.cookies,
            "sapisid": auth.sapisid,
            "auth_user": auth.auth_user,
            "page_id": auth.page_id,
        })
        .to_string();
        if let Err(e) = self.0.save(plain.as_bytes()) {
            warn!(error = %e, "could not save the YouTube Music session");
        }
    }

    pub fn clear(&self) {
        self.0.clear();
    }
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
