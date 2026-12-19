//! The durable queue of listens waiting for their service.
//!
//! A counted listen goes here at once and is sent from here, so a listen made on a train or
//! during an outage is sent later instead of lost, and the player never waits on the network.
//!
//! Delivery is at least once. A request can be accepted while its reply is lost; Last.fm's
//! timestamp makes the resend harmless there, while ListenBrainz may rarely count it twice.
//! That is the right trade against losing listens.
//!
//! Nothing secret is stored: each listen names its account by the public username, or a short
//! fingerprint of the credential when there is no name.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Service;
use crate::lastfm::NowPlaying;

const FORMAT_VERSION: u32 = 1;
const CAPACITY: usize = 500;
const BASE_BACKOFF_MS: i64 = 30_000;
const MAX_BACKOFF_MS: i64 = 6 * 60 * 60 * 1000;
const MAX_ATTEMPTS: u32 = 8;
const MAX_JITTER_MS: i64 = 60_000;
/// How long to wait after a service says it is getting too many requests.
pub const RATE_LIMIT_WAIT_MS: i64 = 15 * 60 * 1000;

/// A listen the player counted that its service has not taken yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub service: Service,
    /// The account's outbox id, never its credential.
    pub account: String,
    pub artist: String,
    pub track: String,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_secs: u32,
    /// When the play started: Last.fm's key for the listen, and ListenBrainz's `listened_at`.
    pub timestamp_secs: i64,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub next_attempt_at_ms: i64,
    #[serde(default)]
    pub last_error: Option<String>,
}

impl Pending {
    /// What makes two records the same listen. The timestamp is in it, so a repeated callback
    /// for one play collapses while the same song an hour later does not.
    fn key(&self) -> (Service, &str, &str, &str, i64) {
        (
            self.service,
            &self.account,
            &self.artist,
            &self.track,
            self.timestamp_secs,
        )
    }

    pub fn listen(&self) -> NowPlaying {
        NowPlaying {
            artist: self.artist.clone(),
            track: self.track.clone(),
            album: self.album.clone(),
            duration_secs: self.duration_secs,
        }
    }
}

/// What a service made of one listen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// Taken. It leaves the queue.
    Sent,
    /// It may be taken later. Kept, and tried again after a wait.
    Transient {
        reason: String,
        retry_after_ms: Option<i64>,
    },
    /// It will never be taken. Dropped rather than tried forever.
    Permanent(String),
}

/// How one pass over the queue went.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Drained {
    pub sent: usize,
    pub dropped: usize,
    pub retrying: usize,
    pub remaining: usize,
}

/// The queue, kept in one JSON file.
pub struct Outbox {
    path: PathBuf,
    events: Mutex<Option<Vec<Pending>>>,
}

impl Outbox {
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            events: Mutex::new(None),
        }
    }

    /// Takes in a listen. False when the same listen is already queued.
    pub fn enqueue(&self, event: Pending) -> bool {
        self.with(|events| {
            if events.iter().any(|e| e.key() == event.key()) {
                return false;
            }
            events.push(Pending {
                attempts: 0,
                next_attempt_at_ms: 0,
                last_error: None,
                ..event
            });
            if events.len() > CAPACITY {
                // The oldest go: a service would refuse them as too old anyway.
                let extra = events.len() - CAPACITY;
                events.drain(..extra);
            }
            true
        })
    }

    pub fn len(&self) -> usize {
        self.with(|events| events.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// How many are queued for one account.
    pub fn pending_for(&self, account: &str) -> usize {
        self.with(|events| events.iter().filter(|e| e.account == account).count())
    }

    /// Forgets every listen of accounts no longer signed in, so none is ever sent under
    /// another account.
    pub fn retain_accounts(&self, accounts: &[String]) {
        self.with(|events| events.retain(|e| accounts.contains(&e.account)));
    }

    /// Sends every due listen of `accounts` through `send`, one at a time and outside the
    /// lock, and keeps or drops each by what the service said.
    pub fn drain(
        &self,
        accounts: &[String],
        now_ms: i64,
        mut send: impl FnMut(&Pending) -> Delivery,
    ) -> Drained {
        let due: Vec<Pending> = self.with(|events| {
            events
                .iter()
                .filter(|e| accounts.contains(&e.account) && e.next_attempt_at_ms <= now_ms)
                .cloned()
                .collect()
        });
        let mut result = Drained::default();
        for event in &due {
            let outcome = send(event);
            self.with(|events| {
                let Some(i) = events.iter().position(|e| e.key() == event.key()) else {
                    return;
                };
                match outcome {
                    Delivery::Sent => {
                        events.remove(i);
                        result.sent += 1;
                    }
                    Delivery::Permanent(reason) => {
                        tracing::info!(%reason, "a listen was refused for good");
                        events.remove(i);
                        result.dropped += 1;
                    }
                    Delivery::Transient {
                        reason,
                        retry_after_ms,
                    } => {
                        let attempts = events[i].attempts + 1;
                        if attempts >= MAX_ATTEMPTS {
                            events.remove(i);
                            result.dropped += 1;
                        } else {
                            let e = &mut events[i];
                            e.attempts = attempts;
                            e.next_attempt_at_ms =
                                now_ms + backoff_ms(attempts, retry_after_ms, now_ms);
                            e.last_error = Some(reason);
                            result.retrying += 1;
                        }
                    }
                }
            });
        }
        result.remaining = self.len();
        result
    }

    /// Runs `f` on the queue, reading it from disk the first time and writing it back after.
    fn with<T>(&self, f: impl FnOnce(&mut Vec<Pending>) -> T) -> T {
        let mut guard = self.events.lock().unwrap_or_else(|e| e.into_inner());
        let events = guard.get_or_insert_with(|| read(&self.path));
        let before = events.clone();
        let out = f(events);
        if *events != before {
            write(&self.path, events);
        }
        out
    }
}

/// Delay before attempt `attempt` (from 1): doubling from 30 seconds up to six hours, with a
/// little spread so a service coming back doesn't get everyone's backlog in one second. A wait
/// the service asked for wins.
fn backoff_ms(attempt: u32, retry_after_ms: Option<i64>, seed: i64) -> i64 {
    if let Some(wait) = retry_after_ms.filter(|w| *w > 0) {
        return wait.min(MAX_BACKOFF_MS);
    }
    let factor = 1_i64 << attempt.saturating_sub(1).min(20);
    let window = (BASE_BACKOFF_MS.saturating_mul(factor)).min(MAX_BACKOFF_MS);
    let spread = (window / 5).min(MAX_JITTER_MS);
    let jitter = if spread > 0 {
        (seed.unsigned_abs().wrapping_mul(0x9E37_79B9_7F4A_7C15) % spread as u64) as i64
    } else {
        0
    };
    window + jitter
}

/// Reads the queue, keeping every row that still reads: one broken row doesn't cost the rest.
fn read(path: &Path) -> Vec<Pending> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let Ok(root) = serde_json::from_slice::<Value>(&bytes) else {
        return Vec::new();
    };
    root.get("events")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|r| serde_json::from_value(r.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

fn write(path: &Path, events: &[Pending]) {
    let body = json!({ "version": FORMAT_VERSION, "events": events });
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Written beside and renamed, so a crash mid-write never leaves half a file.
    let temp = path.with_extension("tmp");
    let result =
        std::fs::write(&temp, body.to_string()).and_then(|()| std::fs::rename(&temp, path));
    if let Err(e) = result {
        tracing::warn!(error = %e, "couldn't save the scrobble queue");
    }
}

/// A short fingerprint of a credential, for naming an account that has no username.
pub fn fingerprint(secret: &str) -> String {
    if secret.is_empty() {
        return String::new();
    }
    let digest = Md5::digest(secret.as_bytes());
    crate::lastfm::hex(&digest[..8])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listen(track: &str, at: i64) -> Pending {
        Pending {
            service: Service::LastFm,
            account: "lastfm:aarush".into(),
            artist: "Arijit Singh".into(),
            track: track.into(),
            album: None,
            duration_secs: 200,
            timestamp_secs: at,
            attempts: 0,
            next_attempt_at_ms: 0,
            last_error: None,
        }
    }

    fn accounts() -> Vec<String> {
        vec!["lastfm:aarush".into()]
    }

    #[test]
    fn the_same_listen_is_queued_once_and_a_replay_is_new() {
        let dir = tempfile::tempdir().unwrap();
        let outbox = Outbox::new(&dir.path().join("q.json"));
        assert!(outbox.enqueue(listen("Kesariya", 100)));
        assert!(!outbox.enqueue(listen("Kesariya", 100)));
        assert!(outbox.enqueue(listen("Kesariya", 4000)));
        assert_eq!(outbox.len(), 2);
    }

    #[test]
    fn listens_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("q.json");
        Outbox::new(&path).enqueue(listen("Kesariya", 100));
        let again = Outbox::new(&path);
        assert_eq!(again.pending_for("lastfm:aarush"), 1);
    }

    #[test]
    fn a_failed_send_waits_longer_each_time_then_gives_up() {
        let dir = tempfile::tempdir().unwrap();
        let outbox = Outbox::new(&dir.path().join("q.json"));
        outbox.enqueue(listen("Kesariya", 100));
        let offline = |_: &Pending| Delivery::Transient {
            reason: "offline".into(),
            retry_after_ms: None,
        };
        let first = outbox.drain(&accounts(), 0, offline);
        assert_eq!(first.retrying, 1);
        // Not due yet: nothing is tried.
        let mut tried = 0;
        outbox.drain(&accounts(), 1_000, |_| {
            tried += 1;
            Delivery::Sent
        });
        assert_eq!(tried, 0);
        let mut now = 0;
        for _ in 0..MAX_ATTEMPTS {
            now += MAX_BACKOFF_MS * 2;
            outbox.drain(&accounts(), now, offline);
        }
        assert!(outbox.is_empty());
    }

    #[test]
    fn sent_and_refused_listens_leave_the_queue() {
        let dir = tempfile::tempdir().unwrap();
        let outbox = Outbox::new(&dir.path().join("q.json"));
        outbox.enqueue(listen("A", 1));
        outbox.enqueue(listen("B", 2));
        let result = outbox.drain(&accounts(), 0, |e| {
            if e.track == "A" {
                Delivery::Sent
            } else {
                Delivery::Permanent("bad".into())
            }
        });
        assert_eq!((result.sent, result.dropped, result.remaining), (1, 1, 0));
    }

    #[test]
    fn a_signed_out_accounts_listens_are_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let outbox = Outbox::new(&dir.path().join("q.json"));
        outbox.enqueue(listen("A", 1));
        outbox.retain_accounts(&[]);
        assert!(outbox.is_empty());
    }

    #[test]
    fn a_broken_row_costs_only_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("q.json");
        let good = serde_json::to_value(listen("A", 1)).unwrap();
        std::fs::write(
            &path,
            json!({ "version": 1, "events": [good, { "service": "nope" }] }).to_string(),
        )
        .unwrap();
        assert_eq!(Outbox::new(&path).len(), 1);
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Outbox::new(&path).len(), 0);
    }

    #[test]
    fn the_wait_doubles_and_is_capped() {
        assert!(backoff_ms(1, None, 7) >= 30_000);
        assert!(backoff_ms(2, None, 7) >= 60_000);
        assert!(backoff_ms(30, None, 7) <= MAX_BACKOFF_MS + MAX_JITTER_MS);
        assert_eq!(backoff_ms(1, Some(5_000), 7), 5_000);
    }
}
