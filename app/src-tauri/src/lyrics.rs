//! Finds lyrics for the song playing: an `.lrc` file or tag for a local song, then LRCLIB,
//! which has timings, then YouTube Music's plain text. Answers are kept in the database.

use melo_lyrics::{Lrclib, Query, clean_artist, clean_title, parse_lrc};
use melo_models::{Lyrics, LyricsSource, Track};
use tauri::{AppHandle, Manager};
use tracing::{debug, warn};

use crate::state::AppState;
use crate::youtube::YouTubeService;

const CACHE_KIND: &str = "lyrics";
/// Found lyrics are kept a month; "none found" is asked again after three days.
const FOUND_FOR_SECS: i64 = 30 * 24 * 3600;
const MISSING_FOR_SECS: i64 = 3 * 24 * 3600;

/// Managed by Tauri.
pub struct LyricsService {
    lrclib: Lrclib,
}

impl LyricsService {
    pub fn new() -> Self {
        Self {
            lrclib: Lrclib::new(),
        }
    }
}

fn cache_key(track: &Track) -> String {
    match &track.video_id {
        Some(id) => format!("yt:{id}"),
        None => format!(
            "{}|{}|{}",
            track.title.to_lowercase(),
            track.artist.to_lowercase(),
            track.duration_ms / 1000
        ),
    }
}

/// Lyrics for `track`, or `None` when no source has them. Blocks; call off the UI thread.
pub fn find(app: &AppHandle, track: &Track) -> Option<Lyrics> {
    if track.video_id.is_none()
        && !track.path.is_empty()
        && let Some(text) = melo_library::tags::read_lyrics(std::path::Path::new(&track.path))
    {
        return Some(from_text(&text, LyricsSource::File, None));
    }
    if let Some(text) = crate::downloads::saved_lyrics(app, track) {
        return Some(from_text(&text, LyricsSource::Lrclib, None));
    }
    let state = app.state::<AppState>();
    let key = cache_key(track);
    if let Some(cached) = state.db.lock().ok().and_then(|db| {
        db.cached::<Option<Lyrics>>(CACHE_KIND, &key, FOUND_FOR_SECS)
            .ok()
            .flatten()
    }) {
        match cached {
            Some(lyrics) => return Some(lyrics),
            None => {
                let recent = state.db.lock().ok().and_then(|db| {
                    db.cached::<Option<Lyrics>>(CACHE_KIND, &key, MISSING_FOR_SECS)
                        .ok()
                        .flatten()
                });
                if recent.is_some() {
                    return None;
                }
            }
        }
    }

    let (found, reached) = look_up(app, track);
    // A network failure says nothing about whether lyrics exist; ask again next time.
    if reached && let Ok(db) = state.db.lock() {
        let _ = db.put_cached(CACHE_KIND, &key, &found);
    }
    found
}

/// Asks the web sources in turn. Also says whether any of them answered at all.
fn look_up(app: &AppHandle, track: &Track) -> (Option<Lyrics>, bool) {
    let title = clean_title(&track.title);
    let artist = clean_artist(&track.artist);
    let mut reached = false;
    let lrclib = &app.state::<LyricsService>().lrclib;
    match lrclib.find(&Query {
        title: &title,
        artist: &artist,
        album: track.album.as_deref(),
        duration_ms: track.duration_ms,
    }) {
        Ok(Some(lyrics)) if lyrics.is_synced() || track.video_id.is_none() => {
            return (Some(lyrics), true);
        }
        Ok(found) => {
            reached = true;
            // Plain LRCLIB text is kept in case YouTube Music has nothing either.
            if let Some(video_id) = &track.video_id {
                match app.state::<YouTubeService>().yt.lyrics(video_id) {
                    Ok(Some(yt)) => return (Some(yt), true),
                    Ok(None) => {}
                    Err(e) => debug!(error = %e, "YouTube Music lyrics failed"),
                }
            }
            return (found, reached);
        }
        Err(e) => warn!(error = %e, "LRCLIB lookup failed"),
    }
    if let Some(video_id) = &track.video_id {
        match app.state::<YouTubeService>().yt.lyrics(video_id) {
            Ok(found) => return (found, true),
            Err(e) => warn!(error = %e, "YouTube Music lyrics failed"),
        }
    }
    (None, reached)
}

/// Lyrics from text that may be LRC with timings or plain words.
fn from_text(text: &str, source: LyricsSource, credit: Option<String>) -> Lyrics {
    let synced = parse_lrc(text);
    let plain = if synced.is_empty() {
        Some(text.trim().to_string())
    } else {
        Some(
            synced
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    Lyrics {
        source,
        synced,
        plain,
        instrumental: false,
        credit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_youtube_songs_by_video_and_files_by_name() {
        let song = Track {
            video_id: Some("abc".into()),
            ..Default::default()
        };
        assert_eq!(cache_key(&song), "yt:abc");
        let file = Track {
            title: "Song".into(),
            artist: "Artist".into(),
            duration_ms: 200_400,
            ..Default::default()
        };
        assert_eq!(cache_key(&file), "song|artist|200");
    }

    #[test]
    fn file_lyrics_may_be_plain_or_timed() {
        let timed = from_text("[00:01.00]a\n[00:02.00]b", LyricsSource::File, None);
        assert_eq!(timed.synced.len(), 2);
        assert_eq!(timed.plain.as_deref(), Some("a\nb"));
        let plain = from_text("just words\n", LyricsSource::File, None);
        assert!(plain.synced.is_empty());
        assert_eq!(plain.plain.as_deref(), Some("just words"));
    }
}
