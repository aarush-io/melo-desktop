//! Saved songs: a queue worked through one song at a time, each saved with its cover, its
//! tags and its lyrics, and played from disk from then on, with or without the network.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender, unbounded};
use melo_library::tags::NewTags;
use melo_models::{Download, SpotifySong, Track, YouTubeSong};
use melo_youtube::Quality;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{info, warn};

use crate::state::AppState;
use crate::youtube::YouTubeService;

/// The prefix of a YouTube Music song's Melo id.
const YTM: &str = "ytm:track:";

/// Managed by Tauri.
pub struct DownloadService {
    tx: Sender<()>,
}

#[derive(Debug, Clone, Serialize)]
struct Progress<'a> {
    id: &'a str,
    received: u64,
    total: Option<u64>,
}

impl DownloadService {
    pub fn start(app: AppHandle, dir: PathBuf) -> Self {
        let (tx, rx) = unbounded();
        let worker_dir = dir.clone();
        let spawned = std::thread::Builder::new()
            .name("melo-downloads".into())
            .spawn(move || run(&app, &rx, &worker_dir));
        if let Err(e) = spawned {
            warn!(error = %e, "downloads can't run");
        }
        // Whatever was waiting when Melo closed carries on.
        let _ = tx.send(());
        Self { tx }
    }

    /// Adds songs to the queue and wakes the worker.
    pub fn queue(&self, app: &AppHandle, songs: Vec<Download>) -> usize {
        let state = app.state::<AppState>();
        let Ok(db) = state.db.lock() else {
            return 0;
        };
        let added = db.queue_downloads(&songs).unwrap_or(0);
        drop(db);
        let _ = self.tx.send(());
        let _ = app.emit("downloads://changed", ());
        added
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// A YouTube Music song as a download to make.
pub fn from_youtube(song: &YouTubeSong) -> Download {
    Download {
        id: format!("{YTM}{}", song.video_id),
        video_id: Some(song.video_id.clone()),
        title: song.title.clone(),
        artist: song.artist.clone(),
        album: song.album.clone(),
        duration_ms: song.duration_ms,
        art_url: song.thumbnail.clone(),
        added_at: now_secs(),
        ..Default::default()
    }
}

/// A Spotify song as a download to make; its YouTube match is found when its turn comes.
pub fn from_spotify(song: &SpotifySong) -> Download {
    Download {
        id: song.uri.clone(),
        spotify_uri: Some(song.uri.clone()),
        title: song.title.clone(),
        artist: song.artist(),
        album: song.album.clone(),
        duration_ms: song.duration_ms,
        art_url: song.cover.clone(),
        added_at: now_secs(),
        ..Default::default()
    }
}

/// The track the player plays from a finished download.
pub fn track_of(d: &Download) -> Option<Track> {
    let path = d.path.clone().filter(|p| Path::new(p).exists())?;
    let key = d.video_id.as_deref().or(d.spotify_uri.as_deref())?;
    Some(Track {
        id: crate::youtube::track_id(if d.spotify_uri.is_some() { &d.id } else { key }),
        path,
        title: d.title.clone(),
        artist: d.artist.clone(),
        album: d.album.clone(),
        duration_ms: d.duration_ms,
        art: d.art.clone(),
        art_url: d.art_url.clone(),
        gain_db: d.gain_db,
        video_id: d.video_id.clone(),
        spotify_uri: d.spotify_uri.clone(),
        ..Default::default()
    })
}

/// The saved copy of `track`, if it has one on disk.
pub fn saved(app: &AppHandle, track: &Track) -> Option<Track> {
    let state = app.try_state::<AppState>()?;
    let db = state.db.lock().ok()?;
    let found = match (&track.spotify_uri, &track.video_id) {
        (Some(uri), _) => db.download(uri).ok().flatten(),
        (None, Some(v)) => db
            .download(&format!("{YTM}{v}"))
            .ok()
            .flatten()
            .or_else(|| db.download_of_video(v).ok().flatten()),
        _ => None,
    }?;
    (found.state == melo_models::DownloadState::Done)
        .then(|| track_of(&found))
        .flatten()
}

/// The saved lyrics of `track`, for offline lyrics.
pub fn saved_lyrics(app: &AppHandle, track: &Track) -> Option<String> {
    let state = app.try_state::<AppState>()?;
    let db = state.db.lock().ok()?;
    let id = match (&track.spotify_uri, &track.video_id) {
        (Some(uri), _) => uri.clone(),
        (None, Some(v)) => format!("{YTM}{v}"),
        _ => return None,
    };
    db.download(&id).ok().flatten()?.lyrics
}

/// Deletes a download's files and forgets it.
pub fn remove(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    let gone = state
        .db
        .lock()
        .ok()
        .and_then(|db| db.remove_download(id).ok().flatten());
    if let Some(path) = gone.and_then(|d| d.path) {
        let path = PathBuf::from(path);
        let _ = std::fs::remove_file(path.with_extension("lrc"));
        if let Err(e) = std::fs::remove_file(&path) {
            warn!(error = %e, "couldn't delete a downloaded song");
        }
    }
    let _ = app.emit("downloads://changed", ());
}

fn run(app: &AppHandle, rx: &Receiver<()>, dir: &Path) {
    loop {
        // Woken by a new song, and every minute in case the network came back.
        let _ = rx.recv_timeout(Duration::from_secs(60));
        while rx.try_recv().is_ok() {}
        while let Some(job) = next_job(app) {
            let state = app.state::<AppState>();
            match save(app, &job, dir) {
                Ok(done) => {
                    info!(id = %done.id, "song downloaded");
                    if let Ok(db) = state.db.lock() {
                        let _ = db.finish_download(&done);
                    }
                }
                Err(e) => {
                    warn!(id = %job.id, error = %e, "download failed");
                    if let Ok(db) = state.db.lock() {
                        let _ = db.fail_download(&job.id, &e);
                    }
                }
            }
            let _ = app.emit("downloads://changed", ());
        }
    }
}

/// The oldest song waiting, unless Melo is offline.
fn next_job(app: &AppHandle) -> Option<Download> {
    let state = app.try_state::<AppState>()?;
    if state.settings().offline_mode {
        return None;
    }
    state.db.lock().ok()?.next_download().ok().flatten()
}

/// Saves one song: its audio, cover, lyrics and tags.
fn save(app: &AppHandle, job: &Download, dir: &Path) -> Result<Download, String> {
    let youtube = app.state::<YouTubeService>();
    let yt = &youtube.yt;
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make the downloads folder: {e}"))?;
    let as_track = Track {
        title: job.title.clone(),
        artist: job.artist.clone(),
        album: job.album.clone(),
        duration_ms: job.duration_ms,
        video_id: job.video_id.clone(),
        spotify_uri: job.spotify_uri.clone(),
        art_url: job.art_url.clone(),
        ..Default::default()
    };
    let candidates = match &job.video_id {
        Some(v) => vec![v.clone()],
        None => crate::spotify::find_matches(yt, app, &as_track)?,
    };
    let progress = |received: u64, total: Option<u64>| {
        let _ = app.emit(
            "downloads://progress",
            Progress {
                id: &job.id,
                received,
                total,
            },
        );
    };
    let mut last = String::from("no YouTube Music match");
    let mut got = None;
    for video_id in candidates {
        match yt.audio_streaming(
            &video_id,
            Quality::High,
            &progress,
            &AtomicBool::new(false),
            None,
        ) {
            Ok(audio) => {
                got = Some((video_id, audio));
                break;
            }
            Err(e) => last = e.to_string(),
        }
    }
    let (video_id, audio) = got.ok_or(last)?;
    if let Some(uri) = &job.spotify_uri {
        crate::spotify::remember_match(app, uri, &video_id);
    }
    let dest = save_audio(&audio.path, &dir.join(file_stem(&job.id)))?;
    let size_bytes = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);

    let art_dir = app.state::<AppState>().paths.art_dir();
    let art = job
        .art
        .clone()
        .or_else(|| crate::youtube::cover(yt, &art_dir, job.art_url.as_deref()?));
    let cover_bytes = art
        .as_ref()
        .and_then(|a| std::fs::read(art_dir.join(a)).ok());

    let lyrics = crate::lyrics::find(
        app,
        &Track {
            video_id: Some(video_id.clone()),
            ..as_track.clone()
        },
    )
    .and_then(|l| melo_lyrics::to_lrc(&l));
    if let Some(text) = &lyrics {
        let _ = std::fs::write(dest.with_extension("lrc"), text);
    }
    if let Err(e) = melo_library::tags::write(
        &dest,
        &NewTags {
            title: &job.title,
            artist: &job.artist,
            album: job.album.as_deref(),
            cover: cover_bytes.as_deref(),
            lyrics: lyrics.as_deref(),
        },
    ) {
        info!(error = %e, "song saved without tags in the file");
    }
    let duration_ms = melo_engine::Decoder::open(&dest)
        .ok()
        .and_then(|d| d.duration_ms())
        .filter(|ms| *ms > 0)
        .unwrap_or(job.duration_ms);
    Ok(Download {
        video_id: Some(video_id),
        art,
        path: Some(dest.to_string_lossy().into_owned()),
        size_bytes,
        lyrics,
        duration_ms,
        gain_db: audio.loudness_db.map(|db| (-db).min(0.0)),
        ..job.clone()
    })
}

/// Saves the cached song at `stem` plus its extension, and returns where. Opus comes out of
/// WebM into Ogg, which can hold tags; anything else is copied as it is. Copied, not moved:
/// the cache keeps its own copy until it trims it.
fn save_audio(cached: &Path, stem: &Path) -> Result<PathBuf, String> {
    let ext = cached
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("m4a")
        .to_ascii_lowercase();
    if ext == "webm" {
        let dest = stem.with_extension("opus");
        match melo_engine::webm_opus_to_ogg(cached, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) => {
                let _ = std::fs::remove_file(&dest);
                info!(error = %e, "couldn't move the song into Ogg; saving the WebM as it is");
            }
        }
    }
    let dest = stem.with_extension(&ext);
    std::fs::copy(cached, &dest).map_err(|e| format!("couldn't save the song: {e}"))?;
    Ok(dest)
}

/// A file name for a song id: letters, digits, dashes and underscores only.
fn file_stem(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_become_downloads_and_file_names() {
        let yt = YouTubeSong {
            video_id: "abc_-1".into(),
            title: "Kesariya".into(),
            artist: "Arijit Singh".into(),
            ..Default::default()
        };
        let d = from_youtube(&yt);
        assert_eq!(d.id, "ytm:track:abc_-1");
        assert_eq!(file_stem(&d.id), "ytm_track_abc_-1");
        assert_eq!(file_stem("spotify:track:1x/../"), "spotify_track_1x____");
        // Nothing on disk yet: nothing to play.
        assert!(track_of(&d).is_none());
    }

    #[test]
    fn opus_downloads_are_saved_as_ogg_with_tags() {
        let webm = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/melo-engine/fixtures/tone-440hz.webm");
        let dir = tempfile::tempdir().unwrap();
        let saved = save_audio(&webm, &dir.path().join("ytm_track_x")).unwrap();
        assert_eq!(saved.extension().unwrap(), "opus");
        melo_library::tags::write(
            &saved,
            &NewTags {
                title: "Tone",
                artist: "Melo",
                album: Some("Tests"),
                cover: None,
                lyrics: Some("[00:00.00]la"),
            },
        )
        .unwrap();
        let tags = melo_library::tags::read(&saved).unwrap();
        assert_eq!(tags.title, "Tone");
        assert_eq!(tags.album.as_deref(), Some("Tests"));
        // Still plays after the tags went in.
        let mut decoder = melo_engine::Decoder::open(&saved).unwrap();
        assert!(decoder.next_block().unwrap().is_some());
    }
}
