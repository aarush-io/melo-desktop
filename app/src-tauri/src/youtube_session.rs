//! Signing in to YouTube Music.
//!
//! A window shows Google's own sign-in page; Melo never sees the password. Once the window
//! reaches YouTube Music signed in, Melo reads the cookies Google left and uses them for its
//! requests. They are kept encrypted on disk, with the key in the system's keychain (or, where
//! there is none, in a file only this user can read), so the session lasts across restarts.

use std::path::Path;
use std::time::Duration;

use melo_models::{YouTubeAccount, YouTubeSession};
use melo_youtube::Auth;
use serde_json::json;
use tauri::{
    AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry,
    webview::PageLoadEvent,
};
use tracing::{debug, info, warn};

use crate::secret_store::SecretStore;
use crate::youtube::YouTubeService;

const SIGN_IN_WINDOW: &str = "youtube-sign-in";
const REFRESH_WINDOW: &str = "youtube-refresh";
const MUSIC_URL: &str = "https://music.youtube.com/";
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
/// Makes Google's windows give another browser name, to find out which ones Google accepts.
/// Only for testing: normally each window gives the name of the web view it really is. A name
/// that doesn't fit the web view (Edge on Windows, said by a Mac) is itself a reason for Google
/// to turn a sign-in away.
const AGENT_OVERRIDE: &str = "MELO_SIGN_IN_AGENT";
/// How often the sign-in window's address is looked at, to notice when Google refuses.
const ADDRESS_CHECK: Duration = Duration::from_millis(400);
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
    if let Some(auth) = Auth::for_test_server() {
        warn!("using a stand-in for YouTube Music");
        service.yt.set_auth(Some(auth));
        return;
    }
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
    if let Some(auth) = Auth::for_test_server() {
        app.state::<YouTubeService>().yt.set_auth(Some(auth));
        return app.emit("youtube://session", ());
    }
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
    let window = with_agent(builder)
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
    watch_for_refusal(window);
    Ok(())
}

/// Gives the window the browser name being tested, if there is one.
fn with_agent(
    builder: WebviewWindowBuilder<'_, Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    match std::env::var(AGENT_OVERRIDE) {
        Ok(agent) if !agent.trim().is_empty() => {
            info!(
                agent,
                "Google's windows give a browser name picked for testing"
            );
            builder.user_agent(agent.trim())
        }
        _ => builder,
    }
}

/// Follows the sign-in window's address until it closes. If Google turns the sign-in away, the
/// window closes and the main one explains. Google changes the address without loading a new
/// page, so page loads alone would miss it. Only the address is read, never the page.
fn watch_for_refusal(window: WebviewWindow) {
    std::thread::spawn(move || {
        let app = window.app_handle().clone();
        let mut last = String::new();
        loop {
            std::thread::sleep(ADDRESS_CHECK);
            if app.get_webview_window(SIGN_IN_WINDOW).is_none() {
                return;
            }
            // There is no address for a moment while a page is being opened.
            let Ok(url) = window.url() else { continue };
            // Without the rest of the address, which can say who is signing in.
            let place = format!("{}{}", url.host_str().unwrap_or_default(), url.path());
            if place != last {
                debug!(place, "the sign-in window moved");
                last = place;
            }
            if is_refused(&url) {
                break;
            }
        }
        warn!(place = last, "Google turned the sign-in away");
        // The sign-in window always stays in front of the main one, so it has to go before the
        // main one can explain.
        if let Err(e) = window.close() {
            warn!(error = %e, "could not close the sign-in window");
        }
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.unminimize();
            let _ = main.show();
            let _ = main.set_focus();
        }
        let _ = app.emit("youtube://sign-in-refused", ());
    });
}

/// Loads YouTube Music out of sight, so Google can renew the session's cookies.
fn open_hidden_refresh(app: &AppHandle) -> tauri::Result<()> {
    if app.get_webview_window(REFRESH_WINDOW).is_some() {
        return Ok(());
    }
    let url: Url = MUSIC_URL
        .parse()
        .map_err(|_| tauri::Error::InvalidWebviewUrl("music"))?;
    let builder = WebviewWindowBuilder::new(app, REFRESH_WINDOW, WebviewUrl::External(url))
        .visible(false)
        .skip_taskbar(true);
    with_agent(builder)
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

/// Whether this is Google's "This browser or app may not be secure" page, such as
/// `accounts.google.com/v3/signin/rejected`.
fn is_refused(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str() == Some("accounts.google.com")
        && url
            .path()
            .trim_end_matches('/')
            .ends_with("/signin/rejected")
}

/// Reads the window's cookies for YouTube Music and, if they hold a session, uses and saves
/// it. The account picked before is kept.
fn take_cookies(app: &AppHandle, label: &str) -> bool {
    let Some(window) = app.get_webview_window(label) else {
        return false;
    };
    // All of them, picked here: `cookies_for_url` drops the sign-in cookies on macOS.
    let cookies = match window.cookies() {
        Ok(c) => c,
        Err(e) => {
            warn!(error = %e, "could not read YouTube Music's cookies");
            return false;
        }
    };
    let pairs: Vec<(String, String)> = cookies
        .iter()
        .filter(|c| c.domain().is_some_and(melo_youtube::is_music_cookie))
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
    // Changes already made belong to this account, so they go first.
    app.state::<crate::account::AccountChanges>()
        .finish(app, crate::account::LAST_CHANGES);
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

    fn refused(url: &str) -> bool {
        is_refused(&url.parse().unwrap())
    }

    #[test]
    fn googles_refusal_page_is_recognised() {
        assert!(refused(
            "https://accounts.google.com/v3/signin/rejected?continue=https%3A%2F%2Fmusic.youtube.com%2F&rrk=46"
        ));
        assert!(refused("https://accounts.google.com/signin/rejected"));
        assert!(refused("https://accounts.google.com/v3/signin/rejected/"));
    }

    #[test]
    fn other_pages_are_not_a_refusal() {
        assert!(!refused(SIGN_IN_URL));
        assert!(!refused(MUSIC_URL));
        // A wrong password or a second step is Google's to explain.
        assert!(!refused(
            "https://accounts.google.com/v3/signin/challenge/pwd"
        ));
        // Only the page itself counts, not an address that mentions it.
        assert!(!refused(
            "https://accounts.google.com/v3/signin/identifier?continue=/signin/rejected"
        ));
        assert!(!refused("https://example.com/v3/signin/rejected"));
        assert!(!refused("http://accounts.google.com/v3/signin/rejected"));
    }
}
