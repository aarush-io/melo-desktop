//! YouTube Music types.

use serde::{Deserialize, Serialize};

/// A song found on YouTube Music.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YouTubeSong {
    pub video_id: String,
    pub title: String,
    /// Every credited artist, joined the way YouTube Music shows them.
    pub artist: String,
    pub album: Option<String>,
    /// 0 when YouTube Music doesn't say.
    pub duration_ms: u64,
    /// The largest cover YouTube Music offers in search results.
    pub thumbnail: Option<String>,
    pub explicit: bool,
}
