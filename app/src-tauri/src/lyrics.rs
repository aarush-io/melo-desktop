//! Finds lyrics for the song playing: an `.lrc` file or tag for a local song, then LRCLIB,
//! which has timings, then NetEase Cloud Music when the listener allows it, then YouTube
//! Music's plain text. Answers are kept in the database.

use melo_lyrics::{
    Lrclib, NetEase, Query, clean_artist, clean_title, drop_copies, parse_lrc, rank_candidates,
};
use melo_models::{Lyrics, LyricsCandidate, LyricsSource, Track};
use tauri::{AppHandle, Manager};
use tracing::{debug, warn};

use crate::state::AppState;
use crate::youtube::YouTubeService;

const CACHE_KIND: &str = "lyrics";
/// Lyrics the listener picked for a song, kept until they pick again.
const CHOICE_KIND: &str = "lyrics_choice";
/// How far the listener moved a song's lyrics, in ms, kept for good.
const OFFSET_KIND: &str = "lyrics_offset";
const FOREVER: i64 = i64::MAX;
/// Found lyrics are kept a month; "none found" is asked again after three days.
const FOUND_FOR_SECS: i64 = 30 * 24 * 3600;
const MISSING_FOR_SECS: i64 = 3 * 24 * 3600;

/// Managed by Tauri.
pub struct LyricsService {
    lrclib: Lrclib,
    netease: NetEase,
}

impl LyricsService {
    pub fn new() -> Self {
        Self {
            lrclib: Lrclib::new(),
            netease: NetEase::new(),
        }
    }
}

/// Whether the listener lets Melo ask NetEase Cloud Music.
fn netease_allowed(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .map(|s| s.settings().lyrics_netease)
        .unwrap_or(true)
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
    let state = app.state::<AppState>();
    let key = cache_key(track);
    if let Some(chosen) = state.db.lock().ok().and_then(|db| {
        db.cached::<Lyrics>(CHOICE_KIND, &key, FOREVER)
            .ok()
            .flatten()
    }) {
        return Some(chosen);
    }
    if track.video_id.is_none()
        && !track.path.is_empty()
        && let Some(text) = melo_library::tags::read_lyrics(std::path::Path::new(&track.path))
    {
        return Some(from_text(&text, LyricsSource::File, None));
    }
    if let Some(text) = crate::downloads::saved_lyrics(app, track) {
        return Some(from_text(&text, LyricsSource::Lrclib, None));
    }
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

/// Keeps `lyrics` as the song's lyrics from now on; `None` goes back to finding them.
pub fn choose(app: &AppHandle, track: &Track, lyrics: Option<&Lyrics>) {
    let state = app.state::<AppState>();
    let Ok(db) = state.db.lock() else { return };
    let key = cache_key(track);
    match lyrics {
        Some(l) => {
            let _ = db.put_cached(CHOICE_KIND, &key, l);
        }
        None => {
            let _ = db.remove_cached(CHOICE_KIND, &key);
            // Look again rather than show the answer that was wrong.
            let _ = db.remove_cached(CACHE_KIND, &key);
        }
    }
}

/// How far the listener moved this song's lyrics, in ms: positive shows them later.
pub fn offset(app: &AppHandle, track: &Track) -> i64 {
    app.state::<AppState>()
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.cached::<i64>(OFFSET_KIND, &cache_key(track), FOREVER)
                .ok()
                .flatten()
        })
        .unwrap_or(0)
}

pub fn set_offset(app: &AppHandle, track: &Track, ms: i64) {
    let state = app.state::<AppState>();
    let Ok(db) = state.db.lock() else {
        return;
    };
    let key = cache_key(track);
    let _ = if ms == 0 {
        db.remove_cached(OFFSET_KIND, &key)
    } else {
        db.put_cached(OFFSET_KIND, &key, &ms.clamp(-60_000, 60_000))
    };
}

/// Every set of lyrics that may be this song's: the file or tag of a local song, YouTube
/// Music's, and LRCLIB's under the given names (the song's own when empty).
pub fn candidates(
    app: &AppHandle,
    track: &Track,
    title: Option<&str>,
    artist: Option<&str>,
) -> Result<Vec<LyricsCandidate>, String> {
    let mut out = Vec::new();
    let own = |source: LyricsSource, id: &str, lyrics: Lyrics| LyricsCandidate {
        id: id.into(),
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone(),
        duration_ms: track.duration_ms,
        lyrics: Lyrics { source, ..lyrics },
    };
    if track.video_id.is_none()
        && !track.path.is_empty()
        && let Some(text) = melo_library::tags::read_lyrics(std::path::Path::new(&track.path))
    {
        out.push(own(
            LyricsSource::File,
            "file",
            from_text(&text, LyricsSource::File, None),
        ));
    }
    if let Some(video_id) = &track.video_id
        && let Ok(Some(yt)) = app.state::<YouTubeService>().yt.lyrics(video_id)
    {
        out.push(own(LyricsSource::YouTubeMusic, "youtube", yt));
    }
    let title = title
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| clean_title(&track.title));
    let artist = artist
        .map(str::trim)
        .map(str::to_string)
        .unwrap_or_else(|| clean_artist(&track.artist));
    let lrclib = &app.state::<LyricsService>().lrclib;
    match lrclib.search(&title, &artist, track.duration_ms) {
        Ok(found) => out.extend(found.into_iter().take(30)),
        Err(e) if out.is_empty() => return Err(e.to_string()),
        Err(e) => warn!(error = %e, "LRCLIB search failed"),
    }
    if netease_allowed(app) {
        let netease = &app.state::<LyricsService>().netease;
        match netease.search(&title, &artist, track.duration_ms) {
            Ok(found) => out.extend(found),
            Err(e) => warn!(error = %e, "NetEase search failed"),
        }
    }
    // One order across every source: timed lyrics of the right length come first.
    rank_candidates(&mut out, track.duration_ms);
    drop_copies(&mut out);
    Ok(out)
}

/// Lyrics from a file the listener picked: LRC with timings, or plain words.
pub fn from_file_text(text: &str) -> Lyrics {
    from_text(
        text,
        LyricsSource::File,
        Some("From a file you picked".into()),
    )
}

/// Asks the web sources in turn, keeping the first timed answer. Also says whether any of
/// them answered at all.
fn look_up(app: &AppHandle, track: &Track) -> (Option<Lyrics>, bool) {
    let title = clean_title(&track.title);
    let artist = clean_artist(&track.artist);
    let mut reached = false;
    let service = app.state::<LyricsService>();
    // Plain words are kept in case nothing has timings. So is "this is instrumental": people
    // mark songs so by mistake, and another source may have the words.
    let mut plain = None;
    match service.lrclib.find(&Query {
        title: &title,
        artist: &artist,
        album: track.album.as_deref(),
        duration_ms: track.duration_ms,
    }) {
        Ok(Some(lyrics)) if lyrics.is_synced() => {
            return (Some(lyrics), true);
        }
        Ok(found) => {
            reached = true;
            plain = found;
        }
        Err(e) => warn!(error = %e, "LRCLIB lookup failed"),
    }
    if netease_allowed(app) {
        match service.netease.find(&title, &artist, track.duration_ms) {
            Ok(Some(lyrics)) if lyrics.is_synced() => return (Some(lyrics), true),
            Ok(found) => {
                reached = true;
                plain = plain.or(found);
            }
            Err(e) => debug!(error = %e, "NetEase lookup failed"),
        }
    }
    if let Some(video_id) = &track.video_id {
        match app.state::<YouTubeService>().yt.lyrics(video_id) {
            Ok(Some(yt)) => return (Some(yt), true),
            Ok(None) => reached = true,
            Err(e) => warn!(error = %e, "YouTube Music lyrics failed"),
        }
    }
    (plain, reached)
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
