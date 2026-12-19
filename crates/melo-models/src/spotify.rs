//! Spotify types. Spotify songs play through their match on YouTube Music.

use serde::{Deserialize, Serialize};

/// A song from Spotify.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifySong {
    /// `spotify:track:…`
    pub uri: String,
    pub title: String,
    /// The credited artists, in order.
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub album_uri: Option<String>,
    /// 0 when Spotify doesn't say.
    pub duration_ms: u64,
    /// The largest cover.
    pub cover: Option<String>,
    pub explicit: bool,
    /// The recording's international code, when Spotify gives it.
    pub isrc: Option<String>,
}

impl SpotifySong {
    /// The artists joined as a credit line.
    pub fn artist(&self) -> String {
        self.artists.join(", ")
    }
}

/// A playlist in the Spotify library, or found by search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyPlaylist {
    /// `spotify:playlist:…`
    pub uri: String,
    pub name: String,
    pub description: Option<String>,
    pub cover: Option<String>,
    pub owner: Option<String>,
    /// How many songs it holds, when known.
    pub length: u32,
}

/// The Spotify account Melo is signed in to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifySession {
    pub signed_in: bool,
    /// The account's id, such as "ymmhpenra3yhxgsa2p11icaqy".
    pub username: Option<String>,
    /// The name Spotify shows for the account, when known.
    #[serde(default)]
    pub display_name: Option<String>,
}

/// Where signing in to Spotify stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum SpotifySignIn {
    /// Signed in.
    Done { username: String },
    /// Spotify emailed a code of this many characters.
    NeedsCode { length: usize },
}

/// Spotify search results.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifySearch {
    pub songs: Vec<SpotifySong>,
    pub playlists: Vec<SpotifyPlaylist>,
}
