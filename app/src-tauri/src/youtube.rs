//! YouTube Music in the app: search, and turning a search result into a track the player
//! can play.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use melo_models::{StreamQuality, Track, YouTubeSong};
use melo_youtube::{Quality, YouTube};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tracing::warn;

/// Downloaded songs are kept up to this size, the least recently played going first.
const CACHE_LIMIT: u64 = 1024 * 1024 * 1024;
/// Download progress is sent at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// Managed by Tauri.
pub struct YouTubeService {
    yt: Arc<YouTube>,
    art_dir: PathBuf,
    /// Bumped by every play, so a slow download doesn't start after a newer pick.
    plays: AtomicU64,
}

#[derive(Debug, Clone, Serialize)]
struct Progress<'a> {
    video_id: &'a str,
    received: u64,
    total: Option<u64>,
}

impl YouTubeService {
    pub fn new(cache_dir: PathBuf, art_dir: PathBuf) -> Self {
        Self {
            yt: Arc::new(YouTube::new(cache_dir, CACHE_LIMIT)),
            art_dir,
            plays: AtomicU64::new(0),
        }
    }

    pub fn search(&self, query: String) -> melo_youtube::Result<Vec<YouTubeSong>> {
        self.yt.search(&query)
    }

    /// Marks the start of a play and returns its number.
    pub fn begin_play(&self) -> u64 {
        self.plays.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Whether `play` is still the newest.
    pub fn is_latest(&self, play: u64) -> bool {
        self.plays.load(Ordering::Acquire) == play
    }

    /// Downloads the song (or takes it from the cache) and returns it as a track.
    pub fn track(
        &self,
        app: &AppHandle,
        song: &YouTubeSong,
        quality: StreamQuality,
    ) -> melo_youtube::Result<Track> {
        let quality = match quality {
            StreamQuality::Low => Quality::Low,
            StreamQuality::Normal => Quality::Normal,
            StreamQuality::High => Quality::High,
        };
        let last = std::sync::Mutex::new(Instant::now() - PROGRESS_EVERY);
        let progress = |received: u64, total: Option<u64>| {
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if last.elapsed() >= PROGRESS_EVERY {
                *last = Instant::now();
                let _ = app.emit(
                    "youtube://download",
                    Progress {
                        video_id: &song.video_id,
                        received,
                        total,
                    },
                );
            }
        };
        let audio = self
            .yt
            .audio(&song.video_id, quality, &progress, &AtomicBool::new(false))?;
        Ok(Track {
            id: track_id(&song.video_id),
            path: audio.path.to_string_lossy().into_owned(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: song.album.clone(),
            album_id: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            year: None,
            duration_ms: song.duration_ms,
            art: self.cover(song),
            // Like YouTube itself, only turn loud songs down.
            gain_db: audio.loudness_db.map(|db| (-db).min(0.0)),
        })
    }

    /// Saves the song's cover in the art cache, for the player bar and the OS media panel.
    fn cover(&self, song: &YouTubeSong) -> Option<String> {
        let url = song.thumbnail.as_deref()?;
        let bytes = self
            .yt
            .image(url)
            .inspect_err(|e| warn!(error = %e, "could not download a cover"))
            .ok()?;
        let ext = match bytes.get(..4)? {
            [0xFF, 0xD8, 0xFF, _] => "jpg",
            [0x89, b'P', b'N', b'G'] => "png",
            [b'G', b'I', b'F', b'8'] => "gif",
            _ => return None,
        };
        std::fs::create_dir_all(&self.art_dir).ok()?;
        melo_library::save_art(&self.art_dir, &bytes, ext)
    }
}

/// Library tracks have positive ids; YouTube songs get a negative one from their video id,
/// the same every time.
fn track_id(video_id: &str) -> i64 {
    // FNV-1a, which is stable across runs and builds, unlike the standard hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in video_id.bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    -((hash >> 1) as i64) - 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_ids_are_negative_and_stable() {
        let a = track_id("dQw4w9WgXcQ");
        assert!(a < 0);
        assert_eq!(a, track_id("dQw4w9WgXcQ"));
        assert_ne!(a, track_id("dQw4w9WgXcR"));
    }
}
