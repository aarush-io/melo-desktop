//! Scrobbling for Melo Desktop: telling Last.fm, Libre.fm and ListenBrainz what was played.
//!
//! Three parts, each testable alone:
//!
//! - [`tracker`] decides when a play counts as a listen, from readings of the player.
//! - [`outbox`] keeps counted listens on disk until their service takes them, so a listen made
//!   offline is sent later instead of lost.
//! - [`lastfm`] and [`listenbrainz`] speak to the services.
//!
//! The rules and formats follow Melo for Android, so an account behaves the same on both.

pub mod lastfm;
pub mod listenbrainz;
pub mod outbox;
pub mod tracker;

use serde::{Deserialize, Serialize};

/// A service Melo can report listens to. The Last.fm-protocol services share one client and
/// differ only in their address and key; ListenBrainz has its own API and uses a token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    LastFm,
    LibreFm,
    ListenBrainz,
}

impl Service {
    pub const ALL: [Service; 3] = [Service::LastFm, Service::LibreFm, Service::ListenBrainz];

    /// The name the same service has in Melo for Android's settings and backups.
    pub fn key(self) -> &'static str {
        match self {
            Service::LastFm => "lastfm",
            Service::LibreFm => "librefm",
            Service::ListenBrainz => "listenbrainz",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Service::LastFm => "Last.fm",
            Service::LibreFm => "Libre.fm",
            Service::ListenBrainz => "ListenBrainz",
        }
    }

    /// The Last.fm-protocol endpoint, or `None` for ListenBrainz.
    pub fn endpoint(self) -> Option<&'static str> {
        match self {
            Service::LastFm => Some("https://ws.audioscrobbler.com/2.0/"),
            Service::LibreFm => Some("https://libre.fm/2.0/"),
            Service::ListenBrainz => None,
        }
    }

    /// The key and secret this build carries, if any. Last.fm's are set when Melo is built
    /// (`LASTFM_API_KEY` and `LASTFM_SECRET`); Libre.fm checks only a key's shape.
    pub fn built_in_key(self) -> Option<(String, String)> {
        match self {
            Service::LastFm => {
                match (option_env!("LASTFM_API_KEY"), option_env!("LASTFM_SECRET")) {
                    (Some(k), Some(s)) if !k.trim().is_empty() && !s.trim().is_empty() => {
                        Some((k.trim().to_string(), s.trim().to_string()))
                    }
                    _ => None,
                }
            }
            Service::LibreFm => Some((LIBREFM_KEY.into(), LIBREFM_KEY.into())),
            Service::ListenBrainz => None,
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// Libre.fm checks only the key's shape: 32 characters.
const LIBREFM_KEY: &str = "melomelomelomelomelomelomelomelo";

/// One connected account. `secret` is the Last.fm-protocol session key or the ListenBrainz
/// token; a password is never kept, nor asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub service: Service,
    pub username: String,
    pub secret: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// A key the person pasted, used instead of the one this build carries.
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub api_secret: String,
}

fn yes() -> bool {
    true
}

impl Account {
    /// The id queued listens carry: never the credential itself.
    pub fn outbox_id(&self) -> String {
        let name = self.username.trim();
        if name.is_empty() {
            format!(
                "{}:{}",
                self.service.key(),
                outbox::fingerprint(&self.secret)
            )
        } else {
            format!("{}:{name}", self.service.key())
        }
    }

    /// The client for a Last.fm-protocol account, or `None` for ListenBrainz or no key.
    pub fn lastfm(&self) -> Option<lastfm::LastFm> {
        lastfm::LastFm::for_service(self.service, &self.api_key, &self.api_secret)
    }
}

/// The first credited artist, for services that don't handle joint credits well. A name with
/// no separator stays whole, so "AC/DC" is left alone.
pub fn primary_artist(artist: &str) -> String {
    let separators = [", ", ",", " & ", " ＆ ", " • ", " · ", "•", "·"];
    let cut = separators
        .iter()
        .filter_map(|s| artist.find(s))
        .min()
        .unwrap_or(artist.len());
    let first = artist[..cut].trim();
    if first.is_empty() {
        artist.trim().to_string()
    } else {
        first.to_string()
    }
}

/// What can go wrong talking to a service.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The service's own error, with its number (or the HTTP status when it sent none).
    #[error("{message}")]
    Service { code: i64, message: String },
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected reply: {0}")]
    Parse(String),
}

impl From<melo_net::Error> for Error {
    fn from(e: melo_net::Error) -> Self {
        match e {
            melo_net::Error::Status { status, message } => Error::Service {
                code: i64::from(status),
                message,
            },
            melo_net::Error::Parse(m) => Error::Parse(m),
            other => Error::Network(other.to_string()),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_artist_is_kept_when_asked() {
        assert_eq!(
            primary_artist("Arijit Singh, Shreya Ghoshal"),
            "Arijit Singh"
        );
        assert_eq!(primary_artist("Simon & Garfunkel"), "Simon");
        assert_eq!(primary_artist("AC/DC"), "AC/DC");
        assert_eq!(primary_artist("A • B"), "A");
    }

    #[test]
    fn the_outbox_never_sees_a_credential() {
        let account = Account {
            service: Service::ListenBrainz,
            username: String::new(),
            secret: "very-secret-token".into(),
            enabled: true,
            api_key: String::new(),
            api_secret: String::new(),
        };
        let id = account.outbox_id();
        assert!(id.starts_with("listenbrainz:"));
        assert!(!id.contains("very-secret-token"));
        assert_eq!(Service::from_key("librefm"), Some(Service::LibreFm));
        assert!(Service::LibreFm.built_in_key().is_some());
    }
}
