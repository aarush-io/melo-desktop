//! YouTube Music for Melo.
//!
//! Search uses YouTube Music's own web API. To play a song, Melo finds its audio stream
//! ([`stream`], the one module that needs fixing when YouTube changes), downloads the audio
//! to a cache folder and plays the file in its own engine. YouTube's player never plays
//! anything, so there are no ads; at most two small functions from its script are run to
//! unscramble an address (see `cipher.rs`).
//!
//! Every call blocks; run them off the UI thread.

mod cipher;
mod download;
mod error;
mod http;
mod music;
mod parse;
pub mod stream;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use melo_models::{
    YouTubeAccount, YouTubeBrowse, YouTubeItem, YouTubeMore, YouTubePage, YouTubeSearchFilter,
    YouTubeSong,
};
use tracing::{debug, info, warn};

pub use error::{Error, Result};
pub use music::Auth;
pub use stream::Quality;

use http::Http;
use music::{Client, WebConfig};

/// The library pages of a signed-in account.
pub mod library {
    pub const PLAYLISTS: &str = "FEmusic_liked_playlists";
    pub const LIKED_SONGS: &str = "VLLM";
    pub const SONGS: &str = "FEmusic_liked_videos";
    pub const ALBUMS: &str = "FEmusic_liked_albums";
    pub const ARTISTS: &str = "FEmusic_library_corpus_track_artists";
    pub const HISTORY: &str = "FEmusic_history";
}

pub const HOME: &str = "FEmusic_home";
pub const MOODS: &str = "FEmusic_moods_and_genres";

/// Which endpoint a continuation token came from, since the next part is asked for there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoreFrom {
    Search,
    Browse,
}

/// Covers larger than this are not downloaded.
const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;

/// A song's audio, saved where the engine can open it.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub path: PathBuf,
    /// How much louder than YouTube's reference level the song is, in dB.
    pub loudness_db: Option<f32>,
}

/// What a check of the stream-address solver found: see [`YouTube::check_unscrambling`].
#[derive(Debug, Clone, PartialEq)]
pub struct SolverCheck {
    pub player_id: String,
    pub sts: u32,
    pub n: Option<String>,
    pub sig: Option<String>,
    /// How long reading the player script and solving took.
    pub seconds: f32,
}

pub struct YouTube {
    http: Http,
    cipher: cipher::Cipher,
    web: Mutex<Option<WebConfig>>,
    auth: Mutex<Option<Auth>>,
    audio_dir: PathBuf,
    /// The cache is trimmed back to this after each download.
    cache_limit: u64,
    /// Says whether a downloaded file actually plays: see [`YouTube::set_playable_check`].
    playable: OnceLock<PlayableCheck>,
}

/// What a saved song can be called: AAC in MP4, or Opus in WebM.
const AUDIO_EXTENSIONS: [&str; 2] = ["m4a", "webm"];

/// Opens a downloaded file the way the player will, and says why it can't play it.
pub type PlayableCheck = Box<dyn Fn(&Path) -> std::result::Result<(), String> + Send + Sync>;

impl YouTube {
    /// `audio_dir` is where downloaded songs are kept, up to `cache_limit` bytes.
    pub fn new(audio_dir: PathBuf, cache_limit: u64) -> Self {
        Self {
            http: Http::new(),
            cipher: cipher::Cipher::new(audio_dir.join("player")),
            web: Mutex::new(None),
            auth: Mutex::new(None),
            audio_dir,
            cache_limit,
            playable: OnceLock::new(),
        }
    }

    /// Sets the check run on every song before it's handed over. A stream YouTube labels as
    /// plain AAC can still turn out to be one the engine can't decode; with this, such a file
    /// is deleted and the next client, or another version of the song, is tried instead of
    /// the song failing (and failing again from the cache every time after).
    pub fn set_playable_check(&self, check: PlayableCheck) {
        let _ = self.playable.set(check);
    }

    /// Runs the playable check on a file just saved or found in the cache. A file that fails
    /// it is deleted.
    fn verify(&self, path: &Path) -> Result<()> {
        let Some(check) = self.playable.get() else {
            return Ok(());
        };
        check(path).map_err(|reason| {
            let _ = fs::remove_file(path);
            let _ = fs::remove_file(path.with_extension("json"));
            Error::NoStream(format!("the stream it gave won't decode: {reason}"))
        })
    }

    /// Signs in, or out with `None`. Every request after this uses the session.
    pub fn set_auth(&self, auth: Option<Auth>) {
        *self.auth.lock().unwrap_or_else(|e| e.into_inner()) = auth;
    }

    pub fn auth(&self) -> Option<Auth> {
        self.auth.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn signed_in(&self) -> bool {
        self.auth().is_some()
    }

    /// Runs `f` with a client for the current session.
    fn with_client<T>(&self, f: impl FnOnce(&Client<'_>) -> Result<T>) -> Result<T> {
        let config = self.web_config();
        let auth = self.auth();
        f(&Client {
            http: &self.http,
            config: &config,
            auth: auth.as_ref(),
        })
    }

    /// Songs on YouTube Music matching `query`, best match first.
    pub fn search(&self, query: &str) -> Result<Vec<YouTubeSong>> {
        let found = self.search_filtered(query, Some(YouTubeSearchFilter::Songs))?;
        Ok(found
            .items
            .into_iter()
            .filter_map(|i| match i {
                YouTubeItem::Song(s) => Some(s),
                YouTubeItem::Card(_) => None,
            })
            .collect())
    }

    /// Songs, videos, albums, artists or playlists matching `query`. `continuation` fetches
    /// more of the same.
    /// Searches for one kind of result, or with no filter, for the top result and a shelf
    /// of each kind.
    pub fn search_filtered(
        &self,
        query: &str,
        filter: Option<YouTubeSearchFilter>,
    ) -> Result<YouTubeMore> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(YouTubeMore::default());
        }
        let Some(filter) = filter else {
            return self.with_client(|client| {
                let root = client.search(query, "")?;
                Ok(YouTubeMore {
                    shelves: parse::search_shelves(&root),
                    ..Default::default()
                })
            });
        };
        self.with_client(|client| {
            let mut out = YouTubeMore::default();
            let mut seen = std::collections::HashSet::new();
            for params in music::filter_params(filter) {
                let root = client.search(query, params)?;
                for item in parse::search_results(&root) {
                    if seen.insert(item_key(&item)) {
                        out.items.push(item);
                    }
                }
                if out.continuation.is_none() {
                    out.continuation = search_continuation(&root);
                }
            }
            debug!(
                query,
                ?filter,
                results = out.items.len(),
                "YouTube Music search"
            );
            Ok(out)
        })
    }

    /// What YouTube Music suggests while `input` is being typed.
    pub fn suggestions(&self, input: &str) -> Result<Vec<String>> {
        let input = input.trim();
        if input.is_empty() {
            return Ok(Vec::new());
        }
        self.with_client(|c| Ok(parse::suggestions(&c.suggestions(input)?)))
    }

    /// YouTube Music's lyrics for a song, as plain text. `None` when it has none.
    pub fn lyrics(&self, video_id: &str) -> Result<Option<melo_models::Lyrics>> {
        if !is_video_id(video_id) {
            return Ok(None);
        }
        self.with_client(|c| {
            let Some(id) = parse::lyrics_browse_id(&c.next(Some(video_id), None)?) else {
                return Ok(None);
            };
            Ok(parse::lyrics(&c.browse(&id, None)?))
        })
    }

    /// A page: home, a mood, an album, artist or playlist, or part of the library.
    pub fn browse(&self, page: &YouTubeBrowse) -> Result<YouTubePage> {
        if !is_browse_id(&page.browse_id) {
            return Err(Error::Parse(format!(
                "{:?} is not a YouTube Music page",
                page.browse_id
            )));
        }
        self.with_client(|c| {
            let root = c.browse(&page.browse_id, page.params.as_deref())?;
            let parsed = parse::page(&root, &page.browse_id);
            debug!(
                browse_id = %page.browse_id,
                shelves = parsed.shelves.len(),
                "YouTube Music page"
            );
            Ok(parsed)
        })
    }

    /// The rest of a long list, from the token a page, shelf or search gave.
    pub fn more(&self, from: MoreFrom, token: &str) -> Result<YouTubeMore> {
        let endpoint = match from {
            MoreFrom::Search => "search",
            MoreFrom::Browse => "browse",
        };
        self.with_client(|c| Ok(parse::more(&c.more(endpoint, token)?)))
    }

    /// The songs YouTube Music would play: a radio from `video_id`, or the playlist
    /// `playlist_id` (an album's play button gives one).
    pub fn queue(
        &self,
        video_id: Option<&str>,
        playlist_id: Option<&str>,
    ) -> Result<(Vec<YouTubeSong>, Option<String>)> {
        self.with_client(|c| Ok(parse::watch_queue(&c.next(video_id, playlist_id)?)))
    }

    /// Every song in a playlist or album, following its pages to the end, up to `limit`.
    pub fn playlist_songs(&self, playlist_id: &str, limit: usize) -> Result<Vec<YouTubeSong>> {
        let (mut songs, mut token) = self.queue(None, Some(playlist_id))?;
        let mut seen: std::collections::HashSet<String> =
            songs.iter().map(|s| s.video_id.clone()).collect();
        while let Some(t) = token.take() {
            if songs.len() >= limit {
                break;
            }
            let root = self.with_client(|c| c.next_part(None, Some(playlist_id), Some(&t)))?;
            let (more, next) = parse::watch_queue(&root);
            let before = songs.len();
            songs.extend(more.into_iter().filter(|s| seen.insert(s.video_id.clone())));
            if songs.len() == before {
                break;
            }
            token = next;
        }
        songs.truncate(limit);
        Ok(songs)
    }

    /// The accounts this session can switch between.
    pub fn accounts(&self) -> Result<Vec<YouTubeAccount>> {
        let Some(auth) = self.auth() else {
            return Ok(Vec::new());
        };
        self.with_client(|c| Ok(parse::accounts(&c.accounts()?, auth.auth_user)))
    }

    /// The song's audio, downloaded now or taken from the cache.
    pub fn audio(
        &self,
        video_id: &str,
        quality: Quality,
        progress: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<Audio> {
        if !is_video_id(video_id) {
            return Err(Error::Parse(format!(
                "{video_id:?} is not a YouTube video id"
            )));
        }
        fs::create_dir_all(&self.audio_dir)?;
        // Saved as `<id>.m4a` (AAC) or `<id>.webm` (Opus), whichever stream was picked.
        let base = self.audio_dir.join(video_id);
        let meta_path = base.with_extension("json");
        for ext in AUDIO_EXTENSIONS {
            let path = base.with_extension(ext);
            if !path.is_file() {
                continue;
            }
            match self.verify(&path) {
                Ok(()) => {
                    touch(&path);
                    return Ok(Audio {
                        loudness_db: read_loudness(&meta_path),
                        path,
                    });
                }
                // A file an earlier version saved that won't play: fetch it again.
                Err(e) => warn!(video_id, error = %e, "dropped a cached song that won't play"),
            }
        }

        let (loudness_db, path) = match self
            .download_any(video_id, quality, &base, progress, cancel)
        {
            Ok(found) => found,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => self.download_alternative(video_id, quality, &base, progress, cancel, e)?,
        };
        if let Some(db) = loudness_db {
            let _ = fs::write(&meta_path, format!("{{\"loudness_db\":{db}}}"));
        }
        self.trim_cache(&path);
        Ok(Audio { path, loudness_db })
    }

    /// When YouTube refuses a song, such as an age-restricted music video, tries the same
    /// song under another video: YouTube Music's song version of a music video (the "Song"
    /// side of its Song/Video switch), or the video YouTube Music itself would play for that
    /// address. Saved under the asked-for video id, so the cache finds it next time.
    fn download_alternative(
        &self,
        video_id: &str,
        quality: Quality,
        base: &Path,
        progress: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
        refused: Error,
    ) -> Result<(Option<f32>, PathBuf)> {
        let mut tried = vec![video_id.to_string()];
        // Asked one at a time, so the second is only asked when the first doesn't help.
        let song_version = || {
            self.with_client(|c| Ok(parse::counterpart(&c.next(Some(video_id), None)?, video_id)))
        };
        let resolved =
            || self.with_client(|c| Ok(parse::resolved_video(&c.resolve_url(video_id)?)));
        let lookups: [&dyn Fn() -> Result<Option<String>>; 2] = [&song_version, &resolved];
        for lookup in lookups {
            let alternative = match lookup() {
                Ok(Some(id)) if is_video_id(&id) && !tried.contains(&id) => id,
                Ok(_) => continue,
                Err(e) => {
                    warn!(video_id, error = %e, "could not look for another version of the song");
                    continue;
                }
            };
            info!(video_id, %alternative, "trying another version of the song");
            match self.download_any(&alternative, quality, base, progress, cancel) {
                Ok(found) => return Ok(found),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => warn!(video_id, %alternative, error = %e, "the other version failed too"),
            }
            tried.push(alternative);
        }
        Err(refused)
    }

    /// Downloads the song next to `base` (with the extension its stream needs) through the
    /// first client that gives a stream Melo can play. Returns its loudness and where it is.
    fn download_any(
        &self,
        video_id: &str,
        quality: Quality,
        base: &Path,
        progress: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<(Option<f32>, PathBuf)> {
        let visitor = self.web_config().visitor_data;
        let mut failures = Vec::new();
        for client in stream::CLIENTS {
            let attempt = stream::fetch_player(&self.http, client, video_id, visitor.as_deref())
                .and_then(|mut info| {
                    info.formats.retain(|f| f.scrambled.is_none());
                    let format = stream::choose(&info.formats, quality)
                        .ok_or_else(|| info.no_stream(client.name))?;
                    let headers = [("User-Agent", client.user_agent)];
                    let path = base.with_extension(format.extension());
                    let bytes = download::download(
                        &self.http,
                        &format.url,
                        &headers,
                        format.content_length,
                        &path,
                        progress,
                        cancel,
                    )?;
                    info!(
                        video_id,
                        client = client.name,
                        itag = format.itag,
                        bytes,
                        "YouTube audio downloaded"
                    );
                    self.verify(&path)?;
                    Ok((info.loudness_db, path))
                });
            match attempt {
                Ok(found) => return Ok(found),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => {
                    warn!(video_id, client = client.name, error = %e, "no stream from this client");
                    failures.push((client.name, e));
                }
            }
        }
        // The TV app answers for songs the others refuse, such as age-restricted ones for a
        // signed-in account, but its addresses have to be unscrambled first.
        match self
            .tv_audio(video_id, quality, base, progress, cancel)
            .and_then(|(loudness_db, path)| self.verify(&path).map(|()| (loudness_db, path)))
        {
            Ok(found) => return Ok(found),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => {
                warn!(video_id, client = stream::TV.name, error = %e, "no stream from the TV app");
                // A refusal that only the signed-in TV app gives, such as "sign in to confirm
                // your age", is the most useful answer when the others only refused too.
                failures.push((stream::TV.name, e));
            }
        }
        // Age-restricted songs only play for a signed-in account that YouTube knows is old
        // enough, so say how to get there.
        let age_check = failures.iter().any(|(_, e)| {
            matches!(e, Error::Unplayable(reason) if reason.to_lowercase().contains("confirm your age"))
        });
        if age_check && !self.signed_in() {
            return Err(Error::Unplayable(
                "YouTube only plays this song to signed-in adults. Sign in to YouTube Music in Settings to play it".into(),
            ));
        }
        let summary = failures
            .iter()
            .map(|(client, e)| format!("{client}: {e}"))
            .collect::<Vec<_>>()
            .join("; ");
        // The full story goes to the log; the person gets one sentence.
        warn!(video_id, %summary, "no client gave a playable stream");
        if age_check {
            return Err(Error::Unplayable(
                "YouTube won't let Melo play this age-restricted song yet".into(),
            ));
        }
        // When every client gives the same refusal from YouTube, that refusal is the answer.
        let same_refusal = failures.first().is_some_and(|(_, first)| {
            matches!(first, Error::Unplayable(_) | Error::BotCheck)
                && failures
                    .iter()
                    .all(|(_, e)| e.to_string() == first.to_string())
        });
        if same_refusal {
            return Err(failures.swap_remove(0).1);
        }
        Err(Error::NoStream("the details are in the log".into()))
    }

    /// The song's audio through YouTube's TV app, signed in when there is a session.
    fn tv_audio(
        &self,
        video_id: &str,
        quality: Quality,
        base: &Path,
        progress: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<(Option<f32>, PathBuf)> {
        let config = self.web_config();
        let player_id = match config.player_id {
            Some(id) => id,
            None => self.player_id_from_embed()?,
        };
        let player = self.cipher.player(&self.http, &player_id)?;
        let auth = self.auth();
        let session = auth.as_ref().map(|auth| stream::Session {
            auth,
            now_secs: SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
        });
        let info = stream::fetch_player_as(
            &self.http,
            &stream::TV,
            video_id,
            config.visitor_data.as_deref(),
            Some(player.sts),
            session.as_ref(),
        )?;
        let format = stream::choose(&info.formats, quality)
            .ok_or_else(|| info.no_stream(stream::TV.name))?;
        let (n, sig) = stream::challenges(format);
        let n_list: Vec<&str> = n.as_deref().into_iter().collect();
        let sig_list: Vec<&str> = sig.as_deref().into_iter().collect();
        let solved = player.solve(&n_list, &sig_list)?;
        let solved_n = match &n {
            Some(n) => Some(solved.n(n).ok_or_else(|| {
                Error::Parse("the solver gave no answer for the n number".into())
            })?),
            None => None,
        };
        let solved_sig = sig.as_deref().and_then(|s| solved.sig(s));
        let url = stream::unscrambled_url(format, solved_n, solved_sig)?;
        let headers = [
            ("User-Agent", stream::TV.user_agent),
            ("Origin", "https://www.youtube.com"),
            ("Referer", "https://www.youtube.com/"),
        ];
        let path = base.with_extension(format.extension());
        let bytes = download::download(
            &self.http,
            &url,
            &headers,
            format.content_length,
            &path,
            progress,
            cancel,
        )?;
        info!(
            video_id,
            client = stream::TV.name,
            player = %player.id,
            itag = format.itag,
            bytes,
            signed_in = session.is_some(),
            "YouTube audio downloaded"
        );
        Ok((info.loudness_db, path))
    }

    /// Gets YouTube's current player script ready for unscrambling, so the first song that
    /// needs it doesn't wait for it. Quick unless YouTube shipped a new player since the last
    /// time, when reading it takes several seconds.
    pub fn prepare_unscrambling(&self) -> Result<()> {
        let id = match self.web_config().player_id {
            Some(id) => id,
            None => self.player_id_from_embed()?,
        };
        self.cipher.player(&self.http, &id).map(|_| ())
    }

    /// Reads a player script (YouTube's current one when `player_id` is `None`) and solves
    /// an `n` number and a signature with it. For the live check.
    pub fn check_unscrambling(
        &self,
        player_id: Option<&str>,
        n: &str,
        sig: &str,
    ) -> Result<SolverCheck> {
        let started = std::time::Instant::now();
        let id = match player_id {
            Some(id) => id.to_string(),
            None => match self.web_config().player_id {
                Some(id) => id,
                None => self.player_id_from_embed()?,
            },
        };
        let player = self.cipher.player(&self.http, &id)?;
        let solved = player.solve(&[n], &[sig])?;
        Ok(SolverCheck {
            player_id: player.id.clone(),
            sts: player.sts,
            n: solved.n(n).map(str::to_string),
            sig: solved.sig(sig).map(str::to_string),
            seconds: started.elapsed().as_secs_f32(),
        })
    }

    /// Downloads the song through the TV app alone, into a file of its own, and returns its
    /// path. For the live check, so the unscrambled path is tried even when the plain one
    /// works.
    pub fn check_tv_audio(&self, video_id: &str) -> Result<PathBuf> {
        if !is_video_id(video_id) {
            return Err(Error::Parse(format!(
                "{video_id:?} is not a YouTube video id"
            )));
        }
        fs::create_dir_all(&self.audio_dir)?;
        let path = self.audio_dir.join(format!("{video_id}.tv.mp4"));
        self.tv_audio(
            video_id,
            Quality::Normal,
            &path,
            &|_, _| {},
            &AtomicBool::new(false),
        )?;
        Ok(path)
    }

    /// The current player script's id from YouTube's embed loader, for when the YouTube Music
    /// page couldn't be read.
    fn player_id_from_embed(&self) -> Result<String> {
        let text = self
            .http
            .get_text("https://www.youtube.com/iframe_api", &[])?;
        cipher::player_id_in(&text.replace("\\/", "/"))
            .ok_or_else(|| Error::Parse("could not find YouTube's player script".into()))
    }

    /// Downloads a cover image.
    pub fn image(&self, url: &str) -> Result<Vec<u8>> {
        if !url.starts_with("https://") {
            return Err(Error::Parse("covers are only fetched over https".into()));
        }
        let (len, body) = self.http.get_reader(url, &[])?;
        if len.is_some_and(|l| l > MAX_IMAGE_BYTES) {
            return Err(Error::Parse("the cover is too large".into()));
        }
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(
            &mut std::io::Read::take(body, MAX_IMAGE_BYTES + 1),
            &mut bytes,
        )
        .map_err(|e| Error::Network(e.to_string()))?;
        if bytes.len() as u64 > MAX_IMAGE_BYTES {
            return Err(Error::Parse("the cover is too large".into()));
        }
        Ok(bytes)
    }

    /// The web app's config, read once per run. If the page can't be read, searches go out
    /// with a built-in client version and the page is tried again next time.
    fn web_config(&self) -> WebConfig {
        let mut cached = self.web.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(config) = cached.as_ref() {
            return config.clone();
        }
        match WebConfig::fetch(&self.http) {
            Ok(config) => {
                debug!(version = %config.version, "YouTube Music web config read");
                *cached = Some(config.clone());
                config
            }
            Err(e) => {
                warn!(error = %e, "could not read YouTube Music's page; using built-in values");
                WebConfig::fallback()
            }
        }
    }

    /// Deletes the least recently played songs until the cache fits its limit. `keep` is
    /// never deleted.
    fn trim_cache(&self, keep: &Path) {
        let Ok(dir) = fs::read_dir(&self.audio_dir) else {
            return;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = dir
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| AUDIO_EXTENSIONS.iter().any(|a| x == *a))
            })
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((meta.modified().ok()?, meta.len(), e.path()))
            })
            .collect();
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort_by_key(|f| f.0);
        for (_, len, path) in files {
            if total <= self.cache_limit {
                break;
            }
            if path == keep {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                let _ = fs::remove_file(path.with_extension("json"));
                total = total.saturating_sub(len);
            }
        }
    }
}

fn item_key(item: &YouTubeItem) -> String {
    match item {
        YouTubeItem::Song(s) => s.video_id.clone(),
        YouTubeItem::Card(c) => c.browse.browse_id.clone(),
    }
}

/// The token for more results of a filtered search.
fn search_continuation(root: &serde_json::Value) -> Option<String> {
    let mut shelves = Vec::new();
    parse::collect(root, "musicShelfRenderer", &mut shelves);
    shelves.iter().find_map(|s| {
        s["continuations"][0]
            .as_object()
            .and_then(|c| c.values().find_map(|d| d["continuation"].as_str()))
            .map(str::to_string)
    })
}

/// Page ids are letters, digits, `-` and `_`, as YouTube makes them.
pub fn is_browse_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// YouTube's ids are 11 characters of letters, digits, `-` and `_`.
pub fn is_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Marks a cached song as just played, so trimming keeps it.
fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().append(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn read_loudness(meta: &Path) -> Option<f32> {
    let text = fs::read_to_string(meta).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    value["loudness_db"].as_f64().map(|v| v as f32)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn video_ids() {
        assert!(is_video_id("dQw4w9WgXcQ"));
        assert!(is_video_id("a-b_c1234XY"));
        assert!(!is_video_id("../../etc/p"));
        assert!(!is_video_id("short"));
    }

    #[test]
    fn a_cached_song_is_used_without_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let yt = YouTube::new(dir.path().to_path_buf(), u64::MAX);
        fs::write(dir.path().join("dQw4w9WgXcQ.m4a"), b"audio").unwrap();
        fs::write(
            dir.path().join("dQw4w9WgXcQ.json"),
            "{\"loudness_db\":-2.5}",
        )
        .unwrap();
        let audio = yt
            .audio(
                "dQw4w9WgXcQ",
                Quality::High,
                &|_, _| {},
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(audio.path, dir.path().join("dQw4w9WgXcQ.m4a"));
        assert_eq!(audio.loudness_db, Some(-2.5));
    }

    #[test]
    fn trimming_deletes_the_oldest_songs_first() {
        let dir = tempfile::tempdir().unwrap();
        let yt = YouTube::new(dir.path().to_path_buf(), 10);
        let now = SystemTime::now();
        for (i, name) in ["old", "mid", "new"].iter().enumerate() {
            let path = dir.path().join(format!("{name}.m4a"));
            fs::write(&path, [0u8; 6]).unwrap();
            let file = fs::File::options().append(true).open(&path).unwrap();
            file.set_modified(now - Duration::from_secs(100 - i as u64 * 10))
                .unwrap();
        }
        fs::write(dir.path().join("old.json"), "{}").unwrap();
        yt.trim_cache(&dir.path().join("new.m4a"));
        assert!(!dir.path().join("old.m4a").exists());
        assert!(!dir.path().join("old.json").exists());
        assert!(!dir.path().join("mid.m4a").exists());
        assert!(dir.path().join("new.m4a").exists());
    }
}
