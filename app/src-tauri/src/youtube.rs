//! YouTube Music in the app: search and pages, and the player hook that fetches a YouTube
//! song's audio just before it plays.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use melo_models::{StreamQuality, Track, YouTubeSong};
use melo_player::{PrepareError, Prepared, Preparer};
use melo_youtube::{Audio, Quality, YouTube};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{info, warn};

use crate::state::AppState;
use crate::youtube_session::SessionStore;

/// Downloaded songs are kept up to this size, the least recently played going first.
const CACHE_LIMIT: u64 = 1024 * 1024 * 1024;
/// Download progress is sent at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// Managed by Tauri.
pub struct YouTubeService {
    pub yt: Arc<YouTube>,
    pub store: SessionStore,
    art_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
struct Progress<'a> {
    video_id: &'a str,
    received: u64,
    total: Option<u64>,
}

impl YouTubeService {
    pub fn new(cache_dir: PathBuf, art_dir: PathBuf, data_dir: &std::path::Path) -> Self {
        let yt = YouTube::new(cache_dir, CACHE_LIMIT);
        // Every song is opened the way the player will open it before it's handed over, so a
        // stream the engine can't decode is swapped for another instead of failing to play.
        yt.set_playable_check(Box::new(|path| {
            melo_engine::check_playable(path).map_err(|e| e.to_string())
        }));
        Self {
            yt: Arc::new(yt),
            store: SessionStore::new(data_dir),
            art_dir,
        }
    }

    /// Reads YouTube's current player script in the background a little after start, so a
    /// song that needs its address unscrambled doesn't wait for it.
    pub fn prepare_in_background(&self) {
        let yt = self.yt.clone();
        let spawned = std::thread::Builder::new()
            .name("youtube-player-script".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_secs(20));
                if let Err(e) = yt.prepare_unscrambling() {
                    warn!(error = %e, "could not get YouTube's player script ready");
                }
            });
        if let Err(e) = spawned {
            warn!(error = %e, "could not start reading YouTube's player script");
        }
    }

    /// The hook the player uses to fetch YouTube songs as their turn comes.
    pub fn preparer(&self, app: AppHandle) -> Arc<dyn Preparer> {
        Arc::new(Fetcher {
            yt: self.yt.clone(),
            art_dir: self.art_dir.clone(),
            app,
        })
    }
}

/// A YouTube song as a queue entry. It has no file yet; the player asks [`Fetcher`] for one
/// just before it plays.
pub fn queued_track(song: &YouTubeSong) -> Track {
    Track {
        id: track_id(&song.video_id),
        path: String::new(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        album: song.album.clone(),
        duration_ms: song.duration_ms,
        video_id: Some(song.video_id.clone()),
        art_url: song.thumbnail.clone(),
        ..Default::default()
    }
}

/// A song ready to play, or why it can't be had.
type Fetched = Result<Track, String>;

struct Fetcher {
    yt: Arc<YouTube>,
    art_dir: PathBuf,
    app: AppHandle,
}

impl Preparer for Fetcher {
    fn ready(&self, track: &Track) -> bool {
        !track.path.is_empty()
            || (track.video_id.is_none() && track.spotify_uri.is_none() && track.addon.is_none())
    }

    fn prepare(&self, track: Track, done: Box<dyn FnOnce(Prepared) + Send>) {
        let yt = self.yt.clone();
        let art_dir = self.art_dir.clone();
        let app = self.app.clone();
        let asked_from = self.app.clone();
        let done = Box::new(move |result: Fetched| {
            done(result.map_err(|message| {
                if offline_mode(&asked_from) || crate::network::reachable() {
                    PrepareError::Failed(message)
                } else {
                    PrepareError::NoNetwork
                }
            }));
        });
        let spawned = std::thread::Builder::new()
            .name("melo-youtube-fetch".into())
            .spawn(move || fetch(&yt, &art_dir, &app, track, done));
        if let Err(e) = spawned {
            warn!(error = %e, "could not start a download");
        }
    }
}

fn offline_mode(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|s| s.settings().offline_mode)
}

/// Downloads the song (or takes it from the cache) and its cover. The song is handed to the
/// player as soon as its first part has arrived and decodes, and plays while the rest
/// downloads.
fn fetch(
    yt: &YouTube,
    art_dir: &std::path::Path,
    app: &AppHandle,
    track: Track,
    done: Box<dyn FnOnce(Fetched) + Send>,
) {
    // A saved song plays from disk, with or without the network.
    if let Some(saved) = crate::downloads::saved(app, &track) {
        return done(Ok(Track {
            id: track.id,
            ..saved
        }));
    }
    if offline_mode(app) {
        return done(Err(
            "Melo is in offline mode and this song isn't downloaded.".into(),
        ));
    }
    // The player hears once: when the song can start, or else when it's whole or failed.
    let done = Mutex::new(Some(done));
    let finish = |result: Fetched| {
        if let Some(done) = done.lock().unwrap_or_else(|e| e.into_inner()).take() {
            done(result);
        }
    };
    // An add-on's song, or with Direct Source Stream, the add-on copy of this one.
    let track = if track.addon.is_some() && track.art.is_none() {
        let art = track
            .art_url
            .as_deref()
            .and_then(|url| cover(yt, art_dir, url));
        Track { art, ..track }
    } else {
        track
    };
    if crate::addons::prepare(app, &track, &finish) {
        return;
    }
    // A Spotify song plays through its match on YouTube Music. When YouTube won't serve the
    // best match, the next one plays instead.
    if track.video_id.is_none()
        && let Some(uri) = track.spotify_uri.clone()
    {
        let ids = match crate::spotify::find_matches(yt, app, &track) {
            Ok(ids) => ids,
            Err(e) => return finish(Err(e)),
        };
        let mut last = String::new();
        for video_id in ids {
            let track = Track {
                video_id: Some(video_id.clone()),
                ..track.clone()
            };
            match fetch_one(yt, art_dir, app, &track, &video_id, &finish) {
                Ok(()) => return crate::spotify::remember_match(app, &uri, &video_id),
                // Once the song has started, it's too late to swap it.
                Err(e) if done.lock().unwrap_or_else(|e| e.into_inner()).is_none() => {
                    warn!(%video_id, error = %e, "a started Spotify match failed");
                    return;
                }
                Err(e) => last = e,
            }
        }
        return finish(Err(last));
    }
    let Some(video_id) = track.video_id.clone() else {
        return finish(Ok(track));
    };
    if let Err(e) = fetch_one(yt, art_dir, app, &track, &video_id, &finish) {
        finish(Err(e));
    }
}

/// Downloads one video for `track`, handing it to `finish` as soon as it can start. An error
/// before that is returned, not handed over, so the caller can try another video.
fn fetch_one(
    yt: &YouTube,
    art_dir: &std::path::Path,
    app: &AppHandle,
    track: &Track,
    video_id: &str,
    finish: &(dyn Fn(Fetched) + Sync),
) -> Result<(), String> {
    let quality = app
        .try_state::<AppState>()
        .and_then(|s| s.db.lock().ok().and_then(|db| db.settings().ok()))
        .map_or(StreamQuality::High, |s| s.stream_quality);
    let quality = match quality {
        StreamQuality::Low => Quality::Low,
        StreamQuality::Normal => Quality::Normal,
        StreamQuality::High => Quality::High,
    };
    let emit = |received: u64, total: Option<u64>| {
        let _ = app.emit(
            "youtube://download",
            Progress {
                video_id,
                received,
                total,
            },
        );
    };
    let last = Mutex::new(Instant::now() - PROGRESS_EVERY);
    // Whether the song's row shows a download now.
    let showing = AtomicBool::new(false);
    let progress = |received: u64, total: Option<u64>| {
        let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
        // The last one always goes, so the song's row stops showing a download.
        let whole = total.is_some_and(|t| received >= t);
        if whole || last.elapsed() >= PROGRESS_EVERY {
            *last = Instant::now();
            showing.store(!whole, Ordering::Relaxed);
            emit(received, total);
        }
    };
    std::thread::scope(|scope| {
        // The cover comes alongside the song, so it doesn't hold up the start.
        let cover_job = scope.spawn(|| {
            track
                .art
                .clone()
                .or_else(|| cover(yt, art_dir, track.art_url.as_deref()?))
        });
        let cover_job = Mutex::new(Some(cover_job));
        let art = OnceLock::new();
        let playable = |audio: &Audio| {
            let art = art
                .get_or_init(|| {
                    let job = cover_job.lock().unwrap_or_else(|e| e.into_inner()).take();
                    job.and_then(|job| job.join().ok()).flatten()
                })
                .clone();
            ready_track(track, audio, art)
        };
        let ready = |audio: Audio| {
            info!(%video_id, "YouTube song can start");
            finish(Ok(playable(&audio)));
        };
        let result = yt.audio_streaming(
            video_id,
            quality,
            &progress,
            &AtomicBool::new(false),
            Some(&ready),
        );
        // A download that failed, or never knew its size, sends no last update of its own, and
        // its percentage would stay on the song for good.
        if showing.load(Ordering::Relaxed) {
            emit(1, Some(1));
        }
        match result {
            Ok(audio) => {
                info!(%video_id, "YouTube song downloaded");
                finish(Ok(playable(&audio)));
                Ok(())
            }
            Err(e) => {
                warn!(%video_id, error = %e, "YouTube song failed");
                Err(e.to_string())
            }
        }
    })
}

/// The track as the player gets it, playing from `audio`.
fn ready_track(track: &Track, audio: &Audio, art: Option<String>) -> Track {
    // The file's own length wins: songs from some lists (such as the tiles of a Home mix)
    // come without one, and a refused video may have been swapped for its song version,
    // which is often shorter than the video. A song still downloading gives its length from
    // its header, which is among the first bytes.
    let duration_ms = melo_engine::Decoder::open(&audio.path)
        .ok()
        .and_then(|d| d.duration_ms())
        .filter(|ms| *ms > 0)
        .unwrap_or(track.duration_ms);
    Track {
        path: audio.path.to_string_lossy().into_owned(),
        art,
        duration_ms,
        // Like YouTube itself, only turn loud songs down.
        gain_db: audio.loudness_db.map(|db| (-db).min(0.0)),
        ..track.clone()
    }
}

/// Saves a cover in the art cache, for the player bar and the OS media panel.
pub fn cover(yt: &YouTube, art_dir: &std::path::Path, url: &str) -> Option<String> {
    let bytes = yt
        .image(url)
        .inspect_err(|e| warn!(error = %e, "could not download a cover"))
        .ok()?;
    let ext = match bytes.get(..4)? {
        [0xFF, 0xD8, 0xFF, _] => "jpg",
        [0x89, b'P', b'N', b'G'] => "png",
        [b'G', b'I', b'F', b'8'] => "gif",
        [b'R', b'I', b'F', b'F'] => "webp",
        _ => return None,
    };
    std::fs::create_dir_all(art_dir).ok()?;
    melo_library::save_art(art_dir, &bytes, ext)
}

/// Library tracks have positive ids; YouTube songs get a negative one from their video id,
/// the same every time.
pub fn track_id(video_id: &str) -> i64 {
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

    #[test]
    fn a_queued_song_waits_to_be_fetched() {
        let song = YouTubeSong {
            video_id: "dQw4w9WgXcQ".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            thumbnail: Some("https://lh3.googleusercontent.com/x".into()),
            ..Default::default()
        };
        let track = queued_track(&song);
        assert!(track.path.is_empty());
        assert_eq!(track.video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(track.art_url, song.thumbnail);
    }
}
