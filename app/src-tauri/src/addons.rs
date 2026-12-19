//! The listener's add-ons: kept encrypted (their addresses can hold a personal token),
//! searched from the Search screen, and asked for each song when Direct Source Stream is on.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use melo_addons::{Addon, Ask, Client, Resolved, Source, Target, Tier};
use melo_models::{AddonRef, Settings, StreamQuality, Track};
use melo_net::Http;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{info, warn};

use crate::secret_store::SecretStore;

/// How long Direct Source Stream waits for the add-ons before playing from YouTube Music.
const DIRECT_DEADLINE: Duration = Duration::from_secs(12);
/// A song no add-on held is not looked for again for this long.
const MISS_TTL: Duration = Duration::from_secs(10 * 60);

type AddonClient = Client<Http>;

pub struct AddonService {
    http: Http,
    store: SecretStore,
    addons: Mutex<Vec<Addon>>,
    clients: Mutex<HashMap<String, Arc<AddonClient>>>,
    /// Songs no add-on held, by key, and when.
    missed: Mutex<HashMap<String, Instant>>,
    /// Where add-on files are saved while they play.
    cache_dir: PathBuf,
}

/// One row of the add-ons' search, with the add-on it came from.
#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct AddonRow {
    pub addon_id: String,
    pub addon_name: String,
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub artwork: Option<String>,
    pub lossless: bool,
    pub hi_res: bool,
}

/// An add-on as the Settings screen shows it.
#[derive(Debug, Clone, Serialize)]
pub struct AddonView {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Scheme and host only.
    pub host: String,
    pub enabled: bool,
    pub picked_quality: Option<String>,
    pub quality_options: Vec<melo_addons::QualityOption>,
    pub allow_downloads: bool,
}

fn tier(quality: StreamQuality) -> Tier {
    match quality {
        StreamQuality::Low => Tier::Low,
        StreamQuality::Normal => Tier::High,
        StreamQuality::High => Tier::Lossless,
    }
}

impl AddonService {
    pub fn new(data_dir: &Path, cache_dir: PathBuf) -> Self {
        let store = SecretStore {
            file: data_dir.join("addons.bin"),
            key_file: data_dir.join("addons.key"),
            keychain_entry: "Add-ons key",
            magic: b"MELOAD1",
        };
        let addons: Vec<Addon> = store
            .load()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            http: Http::new(),
            store,
            addons: Mutex::new(addons),
            clients: Mutex::new(HashMap::new()),
            missed: Mutex::new(HashMap::new()),
            cache_dir,
        }
    }

    pub fn all(&self) -> Vec<Addon> {
        self.addons.lock().map(|a| a.clone()).unwrap_or_default()
    }

    pub fn views(&self) -> Vec<AddonView> {
        self.all()
            .into_iter()
            .map(|a| AddonView {
                host: melo_addons::redact(&a.url)
                    .trim_end_matches("/***")
                    .to_owned(),
                id: a.id,
                name: a.name,
                version: a.version,
                enabled: a.enabled,
                picked_quality: a.picked_quality,
                quality_options: a.quality_options,
                allow_downloads: a.allow_downloads,
            })
            .collect()
    }

    fn save(&self, app: &AppHandle, change: impl FnOnce(&mut Vec<Addon>)) {
        let Ok(mut addons) = self.addons.lock() else {
            return;
        };
        change(&mut addons);
        match serde_json::to_vec(&*addons) {
            Ok(bytes) => {
                if let Err(e) = self.store.save(&bytes) {
                    warn!(error = %e, "could not keep the add-ons");
                }
            }
            Err(e) => warn!(error = %e, "could not write the add-ons"),
        }
        drop(addons);
        if let Ok(mut m) = self.missed.lock() {
            m.clear();
        }
        let _ = app.emit("addons://changed", ());
    }

    /// Every add-on, replaced: from a backup.
    pub fn replace_all(&self, app: &AppHandle, list: Vec<Addon>) {
        self.save(app, |a| *a = list);
    }

    fn client(&self, addon: &Addon) -> Arc<AddonClient> {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        let base = melo_addons::normalize_base(&addon.url);
        if let Some(c) = clients.get(&addon.id)
            && c.base() == base
            && c.picked() == addon.picked_quality.as_deref()
        {
            return c.clone();
        }
        let client = Arc::new(Client::new(
            self.http.clone(),
            &addon.url,
            addon.picked_quality.clone(),
        ));
        clients.insert(addon.id.clone(), client.clone());
        client
    }

    fn sources(&self, downloads_only: bool) -> Vec<Source<Http>> {
        self.all()
            .into_iter()
            .filter(|a| a.enabled && (!downloads_only || a.allow_downloads))
            .map(|addon| Source {
                client: self.client(&addon),
                addon,
            })
            .collect()
    }

    pub fn any_enabled(&self) -> bool {
        self.all().iter().any(|a| a.enabled)
    }

    /// Adds the add-on at `url`, after asking it what it is.
    pub fn add(&self, app: &AppHandle, url: &str) -> Result<AddonView, String> {
        let base = melo_addons::normalize_base(url);
        if self
            .all()
            .iter()
            .any(|a| melo_addons::normalize_base(&a.url).eq_ignore_ascii_case(&base))
        {
            return Err("That add-on is already in your list.".into());
        }
        let client = Client::new(self.http.clone(), &base, None);
        let manifest = melo_addons::identify(&client).map_err(|e| e.to_string())?;
        let mut addon = Addon {
            id: uuid::Uuid::new_v4().simple().to_string()[..12].to_owned(),
            url: base,
            name: String::new(),
            version: String::new(),
            enabled: true,
            picked_quality: None,
            quality_options: Vec::new(),
            allow_downloads: true,
            needs_lossless_output: false,
        };
        addon.refresh(&manifest);
        info!(addon = %addon.name, "add-on added");
        let id = addon.id.clone();
        self.save(app, |a| a.push(addon));
        self.views()
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(|| "The add-on went missing.".into())
    }

    pub fn remove(&self, app: &AppHandle, id: &str) {
        self.save(app, |a| a.retain(|x| x.id != id));
        if let Ok(mut c) = self.clients.lock() {
            c.remove(id);
        }
    }

    pub fn set_enabled(&self, app: &AppHandle, id: &str, enabled: bool) {
        self.save(app, |a| {
            if let Some(x) = a.iter_mut().find(|x| x.id == id) {
                x.enabled = enabled;
            }
        });
    }

    pub fn set_quality(&self, app: &AppHandle, id: &str, value: Option<String>) {
        self.save(app, |a| {
            if let Some(x) = a.iter_mut().find(|x| x.id == id) {
                x.picked_quality = value;
            }
        });
    }

    /// Moves an add-on one place up (-1) or down (+1) in the order they're asked in.
    pub fn shift(&self, app: &AppHandle, id: &str, by: i32) {
        self.save(app, |a| {
            if let Some(from) = a.iter().position(|x| x.id == id) {
                let to = from as i32 + by;
                if (0..a.len() as i32).contains(&to) {
                    let item = a.remove(from);
                    a.insert(to as usize, item);
                }
            }
        });
    }

    /// Every enabled add-on's rows for `query`, in the listener's order of add-ons.
    pub fn search(&self, query: &str, quality: StreamQuality) -> Vec<AddonRow> {
        let sources = self.sources(false);
        std::thread::scope(|scope| {
            let jobs: Vec<_> = sources
                .iter()
                .map(|s| scope.spawn(move || (s, s.client.search(query, tier(quality), "", ""))))
                .collect();
            jobs.into_iter()
                .filter_map(|j| j.join().ok())
                .flat_map(|(s, rows)| {
                    let rows = rows.unwrap_or_else(|e| {
                        warn!(addon = %s.addon.name, error = %e, "add-on search failed");
                        Vec::new()
                    });
                    rows.into_iter()
                        .filter(|r| !r.is_atmos())
                        .map(|r| AddonRow {
                            addon_id: s.addon.id.clone(),
                            addon_name: s.addon.name.clone(),
                            duration_ms: r.duration.map_or(0, |d| (d * 1000.0) as u64),
                            artwork: r.artwork().map(str::to_owned),
                            lossless: r.is_lossless(),
                            hi_res: r.is_hi_res(),
                            id: r.id,
                            title: r.title,
                            artist: r.artist,
                            album: r.album,
                        })
                })
                .collect()
        })
    }

    fn size_of(&self) -> melo_addons::SizeOf {
        let http = self.http.clone();
        Arc::new(move |url: &str| melo_addons::fetch::size(&http, url))
    }

    /// The add-on copy of a YouTube Music or Spotify song, when one holds it.
    fn direct(&self, track: &Track, settings: &Settings) -> Option<Resolved> {
        let key = track
            .spotify_uri
            .clone()
            .or_else(|| track.video_id.clone())?;
        if let Ok(missed) = self.missed.lock()
            && missed.get(&key).is_some_and(|at| at.elapsed() < MISS_TTL)
        {
            return None;
        }
        let sources = self.sources(false);
        if sources.is_empty() {
            return None;
        }
        let target = Target {
            title: track.title.clone(),
            artist: track.artist.clone(),
            duration_secs: (track.duration_ms > 0).then_some((track.duration_ms / 1000) as u32),
            album: track.album.clone(),
        };
        let ask = Ask {
            target: &target,
            tolerance_secs: u32::from(settings.addon_tolerance_secs.clamp(1, 15)),
            tier: Tier::Lossless,
            file_only: false,
        };
        let found = melo_addons::resolve::find(&sources, &ask, DIRECT_DEADLINE, self.size_of());
        if found.is_none()
            && let Ok(mut missed) = self.missed.lock()
        {
            missed.insert(key, Instant::now());
        }
        found
    }

    /// Opens a row picked from the add-ons' search.
    fn row(&self, addon: &AddonRef, quality: StreamQuality) -> Result<Resolved, String> {
        let source = self
            .sources(false)
            .into_iter()
            .find(|s| s.addon.id == addon.addon_id)
            .ok_or("That add-on is off or was removed.")?;
        let row = melo_addons::Track {
            id: addon.track_id.clone(),
            ..Default::default()
        };
        melo_addons::resolve::open(
            &source,
            &row,
            None,
            0,
            tier(quality),
            self.size_of().as_ref(),
        )
        .ok_or_else(|| format!("{} has no playable file for this song.", source.addon.name))
    }

    /// Saves the file and hands the song to `finish` once its first part plays.
    fn play(
        &self,
        track: &Track,
        found: &Resolved,
        finish: &(dyn Fn(Result<Track, String>) + Sync),
    ) -> Result<(), String> {
        std::fs::create_dir_all(&self.cache_dir).map_err(|e| e.to_string())?;
        let stem = format!(
            "{:x}",
            crate::youtube::track_id(&format!("{}/{}", found.addon_id, found.track_id))
                .unsigned_abs()
        );
        let dest = self
            .cache_dir
            .join(format!("{stem}.{}", found.stream.extension()));
        let quality = format!("{} from {}", found.format.summary(), found.addon_name)
            .trim()
            .to_owned();
        let ready_track = |path: &Path| Track {
            path: path.to_string_lossy().into_owned(),
            quality: Some(quality.clone()),
            duration_ms: melo_engine::Decoder::open(path)
                .ok()
                .and_then(|d| d.duration_ms())
                .filter(|ms| *ms > 0)
                .unwrap_or(track.duration_ms),
            ..track.clone()
        };
        if dest.exists() {
            finish(Ok(ready_track(&dest)));
            return Ok(());
        }
        let check = |path: &Path| {
            melo_engine::Decoder::open(path)
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        let ready = || finish(Ok(ready_track(&dest)));
        melo_addons::fetch::save(
            &self.http,
            &found.stream.url,
            &dest,
            &check,
            &ready,
            &|_, _| {},
        )
        .map(|bytes| info!(addon = %found.addon_name, bytes, "add-on file saved"))
    }
}

/// Plays `track` from an add-on when it is an add-on's song, or when Direct Source Stream
/// finds it in one. Returns `false` when YouTube Music should play it instead.
pub fn prepare(
    app: &AppHandle,
    track: &Track,
    finish: &(dyn Fn(Result<Track, String>) + Sync),
) -> bool {
    let Some(service) = app.try_state::<AddonService>() else {
        return false;
    };
    let settings = app
        .try_state::<crate::state::AppState>()
        .map(|s| s.settings())
        .unwrap_or_default();
    if let Some(addon) = &track.addon {
        let result = service
            .row(addon, settings.stream_quality)
            .and_then(|found| service.play(track, &found, finish));
        if let Err(e) = result {
            warn!(error = %e, "add-on song failed");
            finish(Err(e));
        }
        return true;
    }
    if !settings.direct_source_stream || !service.any_enabled() {
        return false;
    }
    let Some(found) = service.direct(track, &settings) else {
        return false;
    };
    info!(addon = %found.addon_name, format = %found.format.summary(), "playing from an add-on");
    let started = std::sync::atomic::AtomicBool::new(false);
    let finish_once = |result: Result<Track, String>| {
        started.store(true, std::sync::atomic::Ordering::Release);
        finish(result);
    };
    match service.play(track, &found, &finish_once) {
        Ok(()) => true,
        // Once the song has started, it's too late to swap it.
        Err(e) if started.load(std::sync::atomic::Ordering::Acquire) => {
            warn!(error = %e, "add-on copy failed while playing");
            true
        }
        Err(e) => {
            warn!(error = %e, "add-on copy failed; trying YouTube Music");
            false
        }
    }
}

/// The track the player gets for an add-on row.
pub fn track_of(row: &AddonRow) -> Track {
    Track {
        id: crate::youtube::track_id(&format!("addon:{}/{}", row.addon_id, row.id)),
        title: row.title.clone(),
        artist: row.artist.clone(),
        album: (!row.album.is_empty()).then(|| row.album.clone()),
        duration_ms: row.duration_ms,
        art_url: row.artwork.clone(),
        addon: Some(AddonRef {
            addon_id: row.addon_id.clone(),
            track_id: row.id.clone(),
        }),
        ..Default::default()
    }
}
