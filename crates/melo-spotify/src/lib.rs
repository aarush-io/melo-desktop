//! Spotify for Melo Desktop: signing in, the library, playlists and search, and matching
//! Spotify songs to YouTube Music so Melo's own player can play them.
//!
//! Spotify is spoken the way its Android app speaks it, as Melo for Android does. The
//! messages and field numbers are described in that repository's
//! [`protocol/` notes](https://github.com/aarush-io/melo/tree/main/protocol); the modules here
//! name the note they follow.

mod catalog;
mod client_token;
mod hashcash;
mod login5;
pub mod matching;
mod profile;
pub mod proto;
mod session;
mod transport;
pub mod uri;

pub use login5::{Grant, StoredCredential};
pub use session::{CodeRequest, Session, SignIn};

/// The Android app's identity, which every request carries (`protocol/01-hosts-and-headers.md`).
/// These are constants compiled into Spotify's app, not a developer registration.
pub(crate) mod android {
    pub const CLIENT_ID: &str = "9a8d2f0ce77a4e248bb71fefcb557637";
    pub const VERSION: &str = "9.2.0.26";
    pub const PLATFORM: &str = "Android";
    pub const USER_AGENT: &str = "Spotify/9.2.0.26 Android/36 (Pixel 9)";
}

/// What can go wrong talking to Spotify.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("couldn't reach Spotify: {0}")]
    Network(String),
    #[error("Spotify answered {status}")]
    Status { status: u16 },
    #[error("Spotify asked Melo to wait{}", .0.map(|s| format!(" {s} seconds")).unwrap_or_default())]
    RateLimited(Option<u64>),
    #[error("{0}")]
    Refused(String),
    #[error("sign in to Spotify again")]
    SignInRequired,
    #[error("unexpected reply from Spotify: {0}")]
    Protocol(String),
}

impl From<melo_net::Error> for Error {
    fn from(e: melo_net::Error) -> Self {
        match e {
            melo_net::Error::Status { status, .. } => Error::Status { status },
            other => Error::Network(other.to_string()),
        }
    }
}

impl From<proto::Invalid> for Error {
    fn from(_: proto::Invalid) -> Self {
        Error::Protocol("a message that isn't valid Protobuf".into())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
