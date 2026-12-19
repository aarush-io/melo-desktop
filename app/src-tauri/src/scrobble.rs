//! Scrobbling, wired to the player: accounts kept encrypted, a thread that watches the player
//! and queues listens, and the web sign-in for Last.fm and Libre.fm.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use melo_models::PlaybackStatus;
use melo_net::Http;
use melo_scrobble::lastfm::{NowPlaying, TOKEN_NOT_AUTHORIZED};
use melo_scrobble::outbox::{Delivery, Outbox, Pending};
use melo_scrobble::tracker::{Outcome, Reading, Rules, Tracker};
use melo_scrobble::{Account, Error, Service, listenbrainz, primary_artist};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tracing::{info, warn};

use crate::playback::Playback;
use crate::secret_store::SecretStore;
use crate::state::AppState;

const SIGN_IN_WINDOW: &str = "scrobble-sign-in";
/// How long an approval on the website is waited for.
const SIGN_IN_WAIT: Duration = Duration::from_secs(5 * 60);
const READ_EVERY: Duration = Duration::from_secs(1);
const DRAIN_EVERY: Duration = Duration::from_secs(60);

/// An account as the settings show it. No credential leaves this module.
#[derive(Debug, Clone, Serialize)]
pub struct AccountView {
    pub service: Service,
    pub label: &'static str,
    pub username: String,
    pub enabled: bool,
    /// Listens waiting to be sent.
    pub pending: usize,
}

/// A service the settings can offer, and whether it can be connected from here.
#[derive(Debug, Clone, Serialize)]
pub struct ServiceView {
    pub service: Service,
    pub label: &'static str,
    /// Signs in on the service's website; otherwise with a token.
    pub web_sign_in: bool,
    /// This build carries a key for it, so no key needs pasting.
    pub has_key: bool,
}

/// The app's scrobbler. Managed by Tauri.
pub struct Scrobbler {
    accounts: Mutex<Vec<Account>>,
    store: SecretStore,
    outbox: Arc<Outbox>,
    http: Http,
    /// Bumped by each sign-in, so an older wait gives up.
    sign_in: Mutex<u64>,
}

impl Scrobbler {
    pub fn start(app: AppHandle, data_dir: &Path) -> Self {
        let store = SecretStore {
            file: data_dir.join("scrobble-accounts.bin"),
            key_file: data_dir.join("scrobble-accounts.key"),
            keychain_entry: "Scrobbling accounts key",
            magic: b"MELOSC1",
        };
        let accounts: Vec<Account> = store
            .load()
            .and_then(|plain| serde_json::from_slice(&plain).ok())
            .unwrap_or_default();
        let outbox = Arc::new(Outbox::new(&data_dir.join("scrobble-queue.json")));
        let spawned = std::thread::Builder::new()
            .name("melo-scrobble".into())
            .spawn(move || run(&app));
        if let Err(e) = spawned {
            warn!(error = %e, "scrobbling can't watch the player");
        }
        Self {
            accounts: Mutex::new(accounts),
            store,
            outbox,
            http: Http::new(),
            sign_in: Mutex::new(0),
        }
    }

    fn active(&self) -> Vec<Account> {
        self.accounts()
            .into_iter()
            .filter(|a| a.enabled && !a.secret.is_empty())
            .collect()
    }

    fn accounts(&self) -> Vec<Account> {
        self.accounts.lock().map(|a| a.clone()).unwrap_or_default()
    }

    pub fn views(&self) -> Vec<AccountView> {
        self.accounts()
            .into_iter()
            .map(|a| AccountView {
                service: a.service,
                label: a.service.label(),
                pending: self.outbox.pending_for(&a.outbox_id()),
                username: a.username,
                enabled: a.enabled,
            })
            .collect()
    }

    pub fn services() -> Vec<ServiceView> {
        Service::ALL
            .into_iter()
            .map(|s| ServiceView {
                service: s,
                label: s.label(),
                web_sign_in: s.endpoint().is_some(),
                has_key: s.endpoint().is_none() || s.built_in_key().is_some(),
            })
            .collect()
    }

    fn change(&self, app: &AppHandle, f: impl FnOnce(&mut Vec<Account>)) {
        if let Ok(mut accounts) = self.accounts.lock() {
            f(&mut accounts);
            match serde_json::to_vec(&*accounts) {
                Ok(plain) => {
                    if let Err(e) = self.store.save(&plain) {
                        warn!(error = %e, "couldn't keep the scrobbling accounts");
                    }
                }
                Err(e) => warn!(error = %e, "couldn't keep the scrobbling accounts"),
            }
            let ids: Vec<String> = accounts.iter().map(Account::outbox_id).collect();
            self.outbox.retain_accounts(&ids);
        }
        let _ = app.emit("scrobble://accounts", ());
    }

    fn save_account(&self, app: &AppHandle, account: Account) {
        info!(
            service = account.service.label(),
            "scrobbling account connected"
        );
        self.change(app, |accounts| {
            accounts.retain(|a| a.service != account.service);
            accounts.push(account);
            accounts.sort_by_key(|a| a.service);
        });
    }

    pub fn set_enabled(&self, app: &AppHandle, service: Service, enabled: bool) {
        self.change(app, |accounts| {
            for a in accounts.iter_mut().filter(|a| a.service == service) {
                a.enabled = enabled;
            }
        });
    }

    pub fn sign_out(&self, app: &AppHandle, service: Service) {
        self.change(app, |accounts| accounts.retain(|a| a.service != service));
    }

    /// Connects ListenBrainz with the person's token.
    pub fn connect_listenbrainz(&self, app: &AppHandle, token: &str) -> Result<String, String> {
        let token = token.trim();
        if token.is_empty() {
            return Err("Paste your ListenBrainz token first.".into());
        }
        let username = listenbrainz::validate(&self.http, token).map_err(|e| e.to_string())?;
        self.save_account(
            app,
            Account {
                service: Service::ListenBrainz,
                username: username.clone(),
                secret: token.to_string(),
                enabled: true,
                api_key: String::new(),
                api_secret: String::new(),
            },
        );
        Ok(username)
    }

    /// Opens the service's approval page and waits, off this thread, for the person to allow
    /// Melo. A pasted key is used when this build has none.
    pub fn web_sign_in(
        &self,
        app: &AppHandle,
        service: Service,
        api_key: &str,
        api_secret: &str,
    ) -> Result<(), String> {
        let client = melo_scrobble::lastfm::LastFm::for_service(service, api_key, api_secret)
            .ok_or_else(|| format!("{} needs an API key to sign in.", service.label()))?;
        let token = client.get_token().map_err(|e| e.to_string())?;
        let url = client.auth_url(&token);
        open_window(app, service, &url).map_err(|e| e.to_string())?;
        let attempt = {
            let mut n = self.sign_in.lock().map_err(|_| "busy".to_string())?;
            *n += 1;
            *n
        };
        let app = app.clone();
        let (key, secret) = (api_key.trim().to_string(), api_secret.trim().to_string());
        std::thread::spawn(move || {
            let deadline = Instant::now() + SIGN_IN_WAIT;
            while Instant::now() < deadline {
                std::thread::sleep(Duration::from_secs(3));
                let Some(me) = app.try_state::<Scrobbler>() else {
                    return;
                };
                if me.sign_in.lock().map(|n| *n != attempt).unwrap_or(true) {
                    return;
                }
                match client.get_session(&token) {
                    Ok(session) => {
                        me.save_account(
                            &app,
                            Account {
                                service,
                                username: session.name,
                                secret: session.key,
                                enabled: true,
                                api_key: key,
                                api_secret: secret,
                            },
                        );
                        if let Some(w) = app.get_webview_window(SIGN_IN_WINDOW) {
                            let _ = w.close();
                        }
                        return;
                    }
                    Err(Error::Service { code, .. }) if code == TOKEN_NOT_AUTHORIZED => {}
                    Err(Error::Network(_)) => {}
                    Err(e) => {
                        let _ = app.emit("scrobble://error", e.to_string());
                        return;
                    }
                }
                // The person closed the page without allowing: stop waiting.
                if app.get_webview_window(SIGN_IN_WINDOW).is_none() {
                    return;
                }
            }
        });
        Ok(())
    }
}

fn open_window(app: &AppHandle, service: Service, url: &str) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(SIGN_IN_WINDOW) {
        let _ = w.close();
    }
    let url = url
        .parse()
        .map_err(|_| tauri::Error::InvalidWebviewUrl("scrobble sign-in"))?;
    let mut builder = WebviewWindowBuilder::new(app, SIGN_IN_WINDOW, WebviewUrl::External(url))
        .title(format!("Connect {}", service.label()))
        .inner_size(520.0, 720.0)
        .center();
    if let Some(main) = app.get_webview_window("main") {
        builder = builder.parent(&main)?;
    }
    builder.on_navigation(|u| u.scheme() == "https").build()?;
    Ok(())
}

fn wall_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Watches the player once a second, queues what counts and sends the queue.
fn run(app: &AppHandle) {
    let started = Instant::now();
    let mut tracker = Tracker::new(Rules::default());
    let mut next_drain = Instant::now() + Duration::from_secs(10);
    loop {
        std::thread::sleep(READ_EVERY);
        let (Some(me), Some(playback), Some(state)) = (
            app.try_state::<Scrobbler>(),
            app.try_state::<Playback>(),
            app.try_state::<AppState>(),
        ) else {
            continue;
        };
        let active = me.active();
        if active.is_empty() {
            continue;
        }
        let settings = state.settings();
        let player = &playback.player;
        let now = player.state();
        let reading = match &now.track {
            Some(track) => Reading {
                key: player.current_key(),
                artist: if settings.scrobble_primary_artist_only {
                    primary_artist(&track.artist)
                } else {
                    track.artist.clone()
                },
                title: track.title.clone(),
                album: track.album.clone(),
                duration_ms: track.duration_ms,
                position_ms: player.position_ms(),
                playing: now.status == PlaybackStatus::Playing && player.audible(),
            },
            None => Reading::default(),
        };
        let mut counted = false;
        for outcome in tracker.update(&reading, started.elapsed().as_millis() as i64, wall_secs()) {
            match outcome {
                Outcome::NowPlaying(listen)
                    if settings.scrobble_now_playing && !settings.offline_mode =>
                {
                    let listen = NowPlaying {
                        artist: listen.artist,
                        track: listen.track,
                        album: listen.album,
                        duration_secs: listen.duration_secs,
                    };
                    for account in &active {
                        announce(&me.http, account, &listen);
                    }
                }
                Outcome::NowPlaying(_) => {}
                Outcome::Count(listen) => {
                    for account in &active {
                        me.outbox.enqueue(Pending {
                            service: account.service,
                            account: account.outbox_id(),
                            artist: listen.artist.clone(),
                            track: listen.track.clone(),
                            album: listen.album.clone(),
                            duration_secs: listen.duration_secs,
                            timestamp_secs: listen.started_at_secs,
                            attempts: 0,
                            next_attempt_at_ms: 0,
                            last_error: None,
                        });
                    }
                    counted = true;
                }
            }
        }
        if (counted || Instant::now() >= next_drain) && !settings.offline_mode {
            next_drain = Instant::now() + DRAIN_EVERY;
            drain(&me, &active);
            let _ = app.emit("scrobble://accounts", ());
        }
    }
}

/// Best effort: a missed now-playing isn't worth a retry.
fn announce(http: &Http, account: &Account, listen: &NowPlaying) {
    let result = match account.service {
        Service::ListenBrainz => listenbrainz::playing_now(http, &account.secret, listen),
        _ => match account.lastfm() {
            Some(client) => client.update_now_playing(&account.secret, listen),
            None => return,
        },
    };
    if let Err(e) = result {
        info!(service = account.service.label(), error = %e, "now playing not sent");
    }
}

fn drain(me: &Scrobbler, active: &[Account]) {
    let ids: Vec<String> = active.iter().map(Account::outbox_id).collect();
    let result = me.outbox.drain(&ids, wall_ms(), |pending| {
        let Some(account) = active.iter().find(|a| a.outbox_id() == pending.account) else {
            return Delivery::Permanent("signed out".into());
        };
        let listen = pending.listen();
        match account.service {
            Service::ListenBrainz => {
                listenbrainz::submit(&me.http, &account.secret, &listen, pending.timestamp_secs)
            }
            _ => match account.lastfm() {
                Some(client) => client.scrobble(&account.secret, &listen, pending.timestamp_secs),
                None => Delivery::Permanent("no API key".into()),
            },
        }
    });
    if result.sent + result.dropped + result.retrying > 0 {
        info!(
            sent = result.sent,
            dropped = result.dropped,
            retrying = result.retrying,
            "scrobble queue sent"
        );
    }
}
