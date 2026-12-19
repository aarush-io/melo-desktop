//! Spotify in the app: signing in with an emailed code, the library, playlists and search.
//! Spotify songs play through their match on YouTube Music, found just before each plays.

use std::path::Path;
use std::sync::Arc;

use melo_models::{
    SpotifySession, SpotifySignIn, SpotifySong, Track, YouTubeItem, YouTubeSearchFilter,
    YouTubeSong,
};
use melo_spotify::{Session, SignIn, StoredCredential};
use melo_youtube::YouTube;
use serde_json::json;
use tauri::{AppHandle, Manager};
use tracing::{info, warn};

use crate::secret_store::SecretStore;
use crate::state::AppState;

/// The cache kind of Spotify-to-YouTube matches, keyed by Spotify URI. Renamed when matching
/// changes, so matches made the old way are looked for again.
const MATCH_CACHE: &str = "spotify_match_2";
/// Matches are looked for again after this long, in case the video has gone.
const MATCH_MAX_AGE_SECS: i64 = 90 * 24 * 60 * 60;
/// YouTube Music songs looked at for each Spotify song.
const CANDIDATES: usize = 10;

/// Managed by Tauri.
pub struct SpotifyService {
    pub session: Arc<Session>,
}

impl SpotifyService {
    pub fn new(data_dir: &Path) -> Self {
        let session = Arc::new(Session::new(device_id(data_dir)));
        let store = store(data_dir);
        if let Some(saved) = load(&store) {
            info!("Spotify session restored");
            session.restore(saved);
        }
        session.set_credential_listener(Box::new(move |credential| match credential {
            Some(credential) => save(&store, credential),
            None => store.clear(),
        }));
        Self { session }
    }

    /// The account, with its display name, which takes a request the first time.
    pub fn state(&self) -> SpotifySession {
        let username = self.session.username();
        let signed_in = self.session.signed_in();
        SpotifySession {
            display_name: username
                .as_deref()
                .filter(|_| signed_in)
                .and_then(|u| self.session.display_name(u)),
            signed_in,
            username,
        }
    }
}

pub fn sign_in_step(step: SignIn) -> SpotifySignIn {
    match step {
        SignIn::Done { username } => SpotifySignIn::Done { username },
        SignIn::NeedsCode(code) => SpotifySignIn::NeedsCode {
            length: code.length,
        },
    }
}

/// A Spotify song as a queue entry. It has neither a file nor a YouTube match yet; both are
/// found just before it plays.
pub fn queued_track(song: &SpotifySong) -> Track {
    Track {
        id: crate::youtube::track_id(&song.uri),
        path: String::new(),
        title: song.title.clone(),
        artist: song.artist(),
        album: song.album.clone(),
        duration_ms: song.duration_ms,
        art_url: song.cover.clone(),
        spotify_uri: Some(song.uri.clone()),
        ..Default::default()
    }
}

/// The YouTube Music videos that could play `track`, a Spotify song, best first: the one in
/// the match cache, or else the matches a search finds. The caller keeps the one that plays
/// with [`remember_match`], so a video YouTube won't serve is passed over next time.
pub fn find_matches(yt: &YouTube, app: &AppHandle, track: &Track) -> Result<Vec<String>, String> {
    let uri = track.spotify_uri.as_deref().ok_or("not a Spotify song")?;
    let cached = app.try_state::<AppState>().and_then(|state| {
        let db = state.db.lock().ok()?;
        db.cached::<String>(MATCH_CACHE, uri, MATCH_MAX_AGE_SECS)
            .ok()
            .flatten()
    });
    if let Some(video_id) = cached.filter(|v| melo_youtube::is_video_id(v)) {
        return Ok(vec![video_id]);
    }
    let song = SpotifySong {
        uri: uri.to_string(),
        title: track.title.clone(),
        artists: track.artist.split(", ").map(str::to_string).collect(),
        album: track.album.clone(),
        duration_ms: track.duration_ms,
        ..SpotifySong::default()
    };
    // Each query adds its songs to the pool, until one of them is a sure match. When no song
    // matches at all, music videos are looked at too: many film songs are on YouTube Music
    // only as the label's video.
    let mut pool: Vec<(YouTubeSong, bool)> = Vec::new();
    let mut ranked = Vec::new();
    let mut failed = None;
    let searches = melo_spotify::matching::queries(&song)
        .into_iter()
        .map(|q| (q, false))
        .chain([(melo_spotify::matching::video_query(&song), true)]);
    for (query, videos) in searches {
        if videos && !ranked.is_empty() {
            break;
        }
        let found = if videos {
            yt.search_filtered(&query, Some(YouTubeSearchFilter::Videos))
                .map(|more| {
                    more.items
                        .into_iter()
                        .filter_map(|i| match i {
                            YouTubeItem::Song(s) => Some(s),
                            YouTubeItem::Card(_) => None,
                        })
                        .collect::<Vec<_>>()
                })
        } else {
            yt.search(&query)
        };
        match found {
            Ok(found) => {
                for s in found.into_iter().take(CANDIDATES) {
                    if !pool.iter().any(|(p, _)| p.video_id == s.video_id) {
                        pool.push((s, videos));
                    }
                }
            }
            Err(e) => {
                warn!(%uri, %query, error = %e, "could not search YouTube Music for a Spotify song");
                failed = Some(e);
                continue;
            }
        }
        ranked = melo_spotify::matching::ranked(&song, &candidates(&pool));
        if ranked
            .first()
            .is_some_and(|(_, score)| *score >= melo_spotify::matching::SURE)
        {
            break;
        }
    }
    if ranked.is_empty() {
        if let (Some(e), true) = (failed, pool.is_empty()) {
            return Err(format!("Couldn't search YouTube Music for this song: {e}"));
        }
        // What was offered, so a missed match can be looked into from the logs.
        let offered: Vec<String> = pool
            .iter()
            .take(12)
            .map(|(s, video)| {
                let kind = if *video { "video" } else { "song" };
                format!(
                    "{} | {} | {}s | {kind}",
                    s.title,
                    s.artist,
                    s.duration_ms / 1000
                )
            })
            .collect();
        warn!(
            %uri,
            title = %song.title,
            artists = %track.artist,
            seconds = song.duration_ms / 1000,
            ?offered,
            "no YouTube Music match for a Spotify song"
        );
        return Err("Couldn't find this song on YouTube Music".into());
    }
    let ids: Vec<String> = ranked
        .iter()
        .take(3)
        .map(|(i, _)| pool[*i].0.video_id.clone())
        .collect();
    info!(%uri, video_id = %ids[0], others = ids.len() - 1, "matched a Spotify song on YouTube Music");
    Ok(ids)
}

/// Keeps the video that played a Spotify song, so it's found at once next time.
pub fn remember_match(app: &AppHandle, uri: &str, video_id: &str) {
    if let Some(state) = app.try_state::<AppState>()
        && let Ok(db) = state.db.lock()
        && let Err(e) = db.put_cached(MATCH_CACHE, uri, &video_id)
    {
        warn!(error = %e, "could not keep a Spotify match");
    }
}

fn candidates(pool: &[(YouTubeSong, bool)]) -> Vec<melo_spotify::matching::Candidate<'_>> {
    pool.iter()
        .map(|(s, video)| melo_spotify::matching::Candidate {
            title: &s.title,
            artist: &s.artist,
            album: s.album.as_deref(),
            duration_ms: s.duration_ms,
            video: *video,
        })
        .collect()
}

/// The installation's Spotify device id, made on the first start. Not a secret.
fn device_id(data_dir: &Path) -> String {
    let file = data_dir.join("spotify-device-id");
    if let Ok(id) = std::fs::read_to_string(&file) {
        let id = id.trim();
        if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return id.to_string();
        }
    }
    let id = Session::new_device_id();
    let _ = std::fs::create_dir_all(data_dir);
    if let Err(e) = std::fs::write(&file, &id) {
        warn!(error = %e, "could not save the Spotify device id");
    }
    id
}

fn store(data_dir: &Path) -> SecretStore {
    SecretStore {
        file: data_dir.join("spotify-session.bin"),
        key_file: data_dir.join("spotify-session.key"),
        keychain_entry: "Spotify session key",
        magic: b"MELOSP1",
    }
}

fn load(store: &SecretStore) -> Option<StoredCredential> {
    let plain = store.load()?;
    let value: serde_json::Value = serde_json::from_slice(&plain).ok()?;
    Some(StoredCredential {
        username: value["username"].as_str()?.to_string(),
        data: from_hex(value["data"].as_str()?)?,
    })
}

fn save(store: &SecretStore, credential: &StoredCredential) {
    let plain = json!({
        "username": credential.username,
        "data": to_hex(&credential.data),
    })
    .to_string();
    if let Err(e) = store.save(plain.as_bytes()) {
        warn!(error = %e, "could not save the Spotify session");
    }
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_device_id_is_made_once() {
        let dir = tempfile::tempdir().unwrap();
        let first = device_id(dir.path());
        assert_eq!(first.len(), 32);
        assert_eq!(device_id(dir.path()), first);
    }

    #[test]
    fn credentials_round_trip_through_hex() {
        assert_eq!(
            from_hex(&to_hex(&[0, 1, 254, 255])),
            Some(vec![0, 1, 254, 255])
        );
        assert_eq!(from_hex("abc"), None);
    }

    #[test]
    fn a_queued_spotify_song_waits_for_its_match() {
        let track = queued_track(&SpotifySong {
            uri: "spotify:track:4uLU6hMCjMI75M1A2tKUQC".into(),
            title: "Song".into(),
            artists: vec!["A".into(), "B".into()],
            duration_ms: 1000,
            ..SpotifySong::default()
        });
        assert_eq!(track.artist, "A, B");
        assert!(track.video_id.is_none());
        assert!(track.path.is_empty());
        assert!(track.id < 0);
        assert_eq!(
            track.spotify_uri.as_deref(),
            Some("spotify:track:4uLU6hMCjMI75M1A2tKUQC")
        );
    }
}
