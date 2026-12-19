//! One add-on server and the three questions Melo asks it.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;

use crate::models::{Manifest, QUALITY_KEY, SearchAnswer, Stream, Track};
use crate::{Error, redact};

const MANIFEST_TTL: Duration = Duration::from_secs(10 * 60);
const SEARCH_TTL: Duration = Duration::from_secs(10 * 60);
/// Shorter: stream addresses are often signed and expire.
const STREAM_TTL: Duration = Duration::from_secs(5 * 60);
const MAX_RETRIES: u32 = 2;
const BACKOFF_BASE: Duration = Duration::from_millis(500);
const BACKOFF_CAP: Duration = Duration::from_secs(8);
/// A search used to check an add-on that has no manifest.
const PROBE_QUERY: &str = "music";

/// What the client needs from the network, so tests can answer for it.
pub trait Fetch: Send + Sync {
    /// GETs `url`: the status, the body, and any `Retry-After` seconds.
    fn get(&self, url: &str) -> Result<(u16, Vec<u8>, Option<u64>), String>;
}

impl Fetch for melo_net::Http {
    fn get(&self, url: &str) -> Result<(u16, Vec<u8>, Option<u64>), String> {
        let reply = self
            .raw("GET", url, &[("Accept", "application/json")], None)
            .map_err(|e| e.to_string())?;
        Ok((reply.status, reply.body, reply.retry_after))
    }
}

/// The tier Melo asks for, which an add-on's own quality options are matched to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Lossless,
    High,
    Low,
}

impl Tier {
    fn name(self) -> &'static str {
        match self {
            Tier::Lossless => "LOSSLESS",
            Tier::High => "HIGH",
            Tier::Low => "LOW",
        }
    }
}

/// Answers kept for a while; failures are never kept.
struct Cache<T> {
    ttl: Duration,
    entries: Mutex<HashMap<String, (Instant, T)>>,
}

impl<T: Clone> Cache<T> {
    fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: Mutex::new(HashMap::new()),
        }
    }

    fn get_or(&self, key: &str, load: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        if let Ok(mut entries) = self.entries.lock() {
            entries.retain(|_, (at, _)| at.elapsed() < self.ttl);
            if let Some((_, v)) = entries.get(key) {
                return Ok(v.clone());
            }
        }
        let value = load()?;
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(key.to_owned(), (Instant::now(), value.clone()));
        }
        Ok(value)
    }

    fn clear(&self) {
        if let Ok(mut e) = self.entries.lock() {
            e.clear();
        }
    }
}

pub struct Client<F: Fetch> {
    fetch: F,
    base: String,
    picked: Option<String>,
    manifests: Cache<Manifest>,
    searches: Cache<Vec<Track>>,
    streams: Cache<Stream>,
    /// When the add-on may be asked again after a 429, for every call queued behind it.
    quiet_until: Mutex<Option<Instant>>,
}

/// Trims the address and drops a trailing slash or a pasted `manifest.json`.
pub fn normalize_base(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    match trimmed.rsplit_once('/') {
        Some((head, last)) if trimmed.contains("://") && last.to_lowercase().ends_with(".json") => {
            head.trim_end_matches('/').to_owned()
        }
        _ => trimmed.to_owned(),
    }
}

/// Percent-encodes everything but the unreserved characters, so an id holding `/` or `?`
/// stays one path segment.
pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl<F: Fetch> Client<F> {
    pub fn new(fetch: F, base: &str, picked: Option<String>) -> Self {
        Self {
            fetch,
            base: normalize_base(base),
            picked,
            manifests: Cache::new(MANIFEST_TTL),
            searches: Cache::new(SEARCH_TTL),
            streams: Cache::new(STREAM_TTL),
            quiet_until: Mutex::new(None),
        }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn picked(&self) -> Option<&str> {
        self.picked.as_deref()
    }

    /// The add-on's manifest, or why it can't be used.
    pub fn manifest(&self) -> Result<Manifest, Error> {
        self.manifests.get_or("", || {
            let manifest: Manifest = match self.call(&format!("{}/manifest.json", self.base)) {
                Err(Error::NotFound) => return Err(Error::NoManifest),
                other => other?,
            };
            if manifest.id.trim().is_empty() {
                return Err(Error::NotAnAddon);
            }
            if !manifest.is_playable() {
                return Err(Error::NoSearch);
            }
            Ok(manifest)
        })
    }

    /// Whether `/search` answers, for an add-on that never published a manifest.
    pub fn probe_search(&self) -> Result<usize, Error> {
        let url = self.endpoint(&["search"], &[("q".into(), PROBE_QUERY.into())]);
        self.call::<SearchAnswer>(&url).map(|a| a.tracks.len())
    }

    /// Tracks the add-on holds for `query`. `title` and `artist` go along too, so the add-on
    /// can tell which words name the singer.
    pub fn search(
        &self,
        query: &str,
        tier: Tier,
        title: &str,
        artist: &str,
    ) -> Result<Vec<Track>, Error> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let mut params = self.params(tier);
        for (k, v) in [("title", title.trim()), ("artist", artist.trim())] {
            if !v.is_empty() {
                params.push((k.into(), v.into()));
            }
        }
        params.push(("q".into(), query.into()));
        let url = self.endpoint(&["search"], &params);
        self.searches.get_or(&url, || {
            let answer: SearchAnswer = self.call(&url)?;
            Ok(answer
                .tracks
                .into_iter()
                .filter(|t| !t.id.trim().is_empty() && !t.title.trim().is_empty())
                .collect())
        })
    }

    /// Where one of the add-on's tracks can be played from.
    pub fn stream(&self, track_id: &str, tier: Tier) -> Result<Stream, Error> {
        let url = self.endpoint(&["stream", track_id], &self.params(tier));
        self.streams.get_or(&url, || self.call(&url))
    }

    /// Forgets every answer, so the next call really asks.
    pub fn clear(&self) {
        self.manifests.clear();
        self.searches.clear();
        self.streams.clear();
    }

    /// The manifest's defaults, then `quality`: the listener's pick while the add-on still
    /// lists it, else the option nearest the tier. Melo's tier names go only to an add-on
    /// that lists no options.
    fn params(&self, tier: Tier) -> Vec<(String, String)> {
        let manifest = self.manifest().ok();
        let declared = manifest
            .as_ref()
            .map(|m| m.settings.as_slice())
            .unwrap_or(&[]);
        let mut params: Vec<(String, String)> = Vec::new();
        for setting in declared {
            if setting.key.trim().is_empty() {
                continue;
            }
            if let Some(v) = crate::models::scalar(setting.default.as_ref()) {
                params.retain(|(k, _)| *k != setting.key);
                params.push((setting.key.clone(), v));
            }
        }
        let options: Vec<String> = declared
            .iter()
            .find(|s| s.key == QUALITY_KEY)
            .map(|s| {
                s.options
                    .iter()
                    .filter_map(|o| crate::models::scalar(o.value.as_ref()))
                    .collect()
            })
            .unwrap_or_default();
        let chosen = match tier {
            Tier::Lossless if manifest.is_none() => self.picked.clone(),
            Tier::Lossless => self
                .picked
                .clone()
                .filter(|p| options.contains(p))
                .or_else(|| options.first().cloned()),
            other => match_tier(other, &options),
        };
        params.retain(|(k, _)| k != QUALITY_KEY);
        params.push((
            QUALITY_KEY.into(),
            chosen.unwrap_or_else(|| tier.name().into()),
        ));
        params
    }

    fn endpoint(&self, segments: &[&str], params: &[(String, String)]) -> String {
        let mut url = self.base.clone();
        for s in segments {
            url.push('/');
            url.push_str(&encode(s));
        }
        for (i, (k, v)) in params.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(&encode(k));
            url.push('=');
            url.push_str(&encode(v));
        }
        url
    }

    fn call<T: DeserializeOwned>(&self, url: &str) -> Result<T, Error> {
        let mut attempt = 0;
        loop {
            let wait = self
                .quiet_until
                .lock()
                .ok()
                .and_then(|q| *q)
                .and_then(|until| until.checked_duration_since(Instant::now()));
            if let Some(wait) = wait {
                std::thread::sleep(wait);
            }
            let (status, body, retry_after) = self.fetch.get(url).map_err(|e| {
                tracing::warn!(addon = %redact(url), error = %e, "add-on unreachable");
                Error::Unavailable(e)
            })?;
            match status {
                200..=299 => {
                    if body.iter().all(u8::is_ascii_whitespace) {
                        return Err(Error::EmptyAnswer);
                    }
                    return serde_json::from_slice(&body).map_err(|e| {
                        tracing::warn!(addon = %redact(url), error = %e, "add-on answer unreadable");
                        Error::Unreadable(e.to_string())
                    });
                }
                401 => return Err(Error::NeedsAttestation),
                404 => return Err(Error::NotFound),
                500.. => return Err(Error::Unavailable(format!("HTTP {status}"))),
                429 if attempt < MAX_RETRIES => {
                    let stated = retry_after.map(Duration::from_secs);
                    let wait = stated
                        .unwrap_or(BACKOFF_BASE * 2u32.pow(attempt))
                        .clamp(BACKOFF_BASE, BACKOFF_CAP);
                    if let Ok(mut q) = self.quiet_until.lock() {
                        *q = Some(Instant::now() + wait);
                    }
                    attempt += 1;
                }
                429 => return Err(Error::Unavailable("rate limited".into())),
                other => return Err(Error::Refused(other)),
            }
        }
    }
}

/// The option that best answers a request below the top tier.
fn match_tier(tier: Tier, options: &[String]) -> Option<String> {
    if options.is_empty() {
        return None;
    }
    if let Some(same) = options.iter().find(|o| o.eq_ignore_ascii_case(tier.name())) {
        return Some(same.clone());
    }
    let words: &[&str] = if tier == Tier::Low {
        &["low", "96", "128", "min"]
    } else {
        &["high", "320", "normal", "standard"]
    };
    options
        .iter()
        .find(|o| words.iter().any(|w| o.to_lowercase().contains(w)))
        .or(options.first())
        .cloned()
}
