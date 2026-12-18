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
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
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
    /// YouTube's number for the format, when known. Copies cached by older versions of Melo
    /// don't say.
    pub itag: Option<u32>,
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
}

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
        }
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
    ///
    /// Each copy in the cache is named after its video and its format (`{video}.{itag}.m4a`),
    /// with what it was fetched for beside it. A copy fetched for a lower quality setting, or
    /// before Melo could pick a better format, is fetched again; until that works, for
    /// instance offline, the copy at hand is played.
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
        let cached = cached(&self.audio_dir, video_id);
        if let Some(copy) = &cached
            && copy.meta.enough(quality)
        {
            touch(&copy.path);
            return Ok(copy.audio());
        }
        match self.fetch_audio(video_id, quality, progress, cancel) {
            Ok(audio) => {
                if let Some(old) = cached
                    && old.path != audio.path
                {
                    // A copy that is playing right now can't be deleted on Windows; trimming
                    // gets it later.
                    remove_copy(&old.path);
                }
                self.trim_cache(&audio.path);
                Ok(audio)
            }
            Err(Error::Cancelled) => Err(Error::Cancelled),
            Err(e) => match cached {
                Some(copy) => {
                    warn!(video_id, error = %e, "no better copy of this song; playing the one in the cache");
                    touch(&copy.path);
                    Ok(copy.audio())
                }
                None => Err(e),
            },
        }
    }

    /// Asks YouTube for the song and downloads the chosen format, unless that very format is
    /// already in the cache.
    fn fetch_audio(
        &self,
        video_id: &str,
        quality: Quality,
        progress: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<Audio> {
        let visitor = self.web_config().visitor_data;
        let mut failures = Vec::new();
        for client in stream::CLIENTS {
            let attempt = stream::fetch_player(&self.http, client, video_id, visitor.as_deref())
                .and_then(|mut info| {
                    info.formats.retain(|f| f.scrambled.is_none());
                    let format = stream::choose(&info.formats, quality).ok_or_else(|| {
                        Error::NoStream(format!("{} offered no AAC audio", client.name))
                    })?;
                    let path = copy_path(&self.audio_dir, video_id, format);
                    let headers = [("User-Agent", client.user_agent)];
                    let bytes = if path.is_file() {
                        0
                    } else {
                        download::download(
                            &self.http,
                            &format.url,
                            &headers,
                            format.content_length,
                            &path,
                            progress,
                            cancel,
                        )?
                    };
                    info!(
                        video_id,
                        client = client.name,
                        itag = format.itag,
                        bytes,
                        "YouTube audio downloaded"
                    );
                    Ok(save_copy(path, format.itag, info.loudness_db, quality))
                });
            match attempt {
                Ok(audio) => return Ok(audio),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => {
                    warn!(video_id, client = client.name, error = %e, "no stream from this client");
                    failures.push((client.name, e));
                }
            }
        }
        // The TV app answers for songs the others refuse, such as age-restricted ones for a
        // signed-in account, but its addresses have to be unscrambled first.
        match self.tv_audio(video_id, quality, progress, cancel) {
            Ok(audio) => return Ok(audio),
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
        let summary = failures
            .iter()
            .map(|(client, e)| format!("{client}: {e}"))
            .collect::<Vec<_>>()
            .join("; ");
        Err(Error::NoStream(summary))
    }

    /// The song's audio through YouTube's TV app, signed in when there is a session.
    fn tv_audio(
        &self,
        video_id: &str,
        quality: Quality,
        progress: &dyn Fn(u64, Option<u64>),
        cancel: &AtomicBool,
    ) -> Result<Audio> {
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
            .ok_or_else(|| Error::NoStream("the TV app offered no AAC audio".into()))?;
        let path = copy_path(&self.audio_dir, video_id, format);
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
        let bytes = if path.is_file() {
            0
        } else {
            download::download(
                &self.http,
                &url,
                &headers,
                format.content_length,
                &path,
                progress,
                cancel,
            )?
        };
        info!(
            video_id,
            client = stream::TV.name,
            player = %player.id,
            itag = format.itag,
            bytes,
            signed_in = session.is_some(),
            "YouTube audio downloaded"
        );
        Ok(save_copy(path, format.itag, info.loudness_db, quality))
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
            .filter(|e| is_song_file(&e.path()))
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

/// A copy of a song in the cache.
#[derive(Debug)]
struct CachedCopy {
    path: PathBuf,
    itag: Option<u32>,
    meta: Meta,
}

impl CachedCopy {
    fn audio(&self) -> Audio {
        Audio {
            path: self.path.clone(),
            itag: self.itag,
            loudness_db: self.meta.loudness_db,
        }
    }
}

/// What is kept beside a cached copy, in `{video}.{itag}.json`.
#[derive(Debug, Default, PartialEq)]
struct Meta {
    loudness_db: Option<f32>,
    /// The quality setting the copy was fetched for. Unknown for copies older Melo made.
    quality: Option<Quality>,
    /// [`stream::CHOICE_VERSION`] when the copy was fetched.
    choice_version: u32,
}

impl Meta {
    fn read(path: &Path) -> Self {
        let Some(value) = fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        else {
            return Self::default();
        };
        Self {
            loudness_db: value["loudness_db"].as_f64().map(|v| v as f32),
            quality: match value["quality"].as_str() {
                Some("low") => Some(Quality::Low),
                Some("normal") => Some(Quality::Normal),
                Some("high") => Some(Quality::High),
                _ => None,
            },
            choice_version: value["choice_version"].as_u64().unwrap_or(0) as u32,
        }
    }

    fn write(&self, path: &Path) {
        let quality = self.quality.map(|q| match q {
            Quality::Low => "low",
            Quality::Normal => "normal",
            Quality::High => "high",
        });
        let value = serde_json::json!({
            "loudness_db": self.loudness_db,
            "quality": quality,
            "choice_version": self.choice_version,
        });
        let _ = fs::write(path, value.to_string());
    }

    /// Whether the copy is as good as asking YouTube again would give.
    fn enough(&self, quality: Quality) -> bool {
        self.choice_version == stream::CHOICE_VERSION && self.quality.is_some_and(|q| q >= quality)
    }
}

/// Where a song in a given format is cached.
fn copy_path(dir: &Path, video_id: &str, format: &stream::AudioFormat) -> PathBuf {
    dir.join(format!(
        "{video_id}.{}.{}",
        format.itag,
        stream::extension(format)
    ))
}

/// Notes what a fresh copy was fetched for and hands it to the player.
fn save_copy(path: PathBuf, itag: u32, loudness_db: Option<f32>, quality: Quality) -> Audio {
    Meta {
        loudness_db,
        quality: Some(quality),
        choice_version: stream::CHOICE_VERSION,
    }
    .write(&path.with_extension("json"));
    Audio {
        path,
        itag: Some(itag),
        loudness_db,
    }
}

/// Song files in the cache, as opposed to notes and unfinished downloads.
fn is_song_file(path: &Path) -> bool {
    path.extension().is_some_and(|x| x == "m4a" || x == "webm")
}

/// The best copy of `video_id` in the cache: one that is good enough for the highest
/// setting, then the newest. Older Melo named copies `{video}.m4a`; those are found too.
fn cached(dir: &Path, video_id: &str) -> Option<CachedCopy> {
    let prefix = format!("{video_id}.");
    fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|path| is_song_file(path))
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            let rest = name.strip_prefix(&prefix)?;
            let itag = match rest.split_once('.') {
                Some((itag, _)) => Some(itag.parse::<u32>().ok()?),
                None => None,
            };
            let modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            let meta = Meta::read(&path.with_extension("json"));
            Some((modified, CachedCopy { path, itag, meta }))
        })
        .max_by_key(|(modified, copy)| {
            let current = copy.meta.choice_version == stream::CHOICE_VERSION;
            (current.then_some(copy.meta.quality).flatten(), *modified)
        })
        .map(|(_, copy)| copy)
}

/// Deletes a cached copy and its notes.
fn remove_copy(path: &Path) {
    if fs::remove_file(path).is_ok() {
        let _ = fs::remove_file(path.with_extension("json"));
    }
}

/// Marks a cached song as just played, so trimming keeps it.
fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().append(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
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

    /// Puts a copy in the cache as if it had been fetched for `quality`.
    fn cache(dir: &Path, name: &str, quality: Option<Quality>, version: u32) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, b"audio").unwrap();
        Meta {
            loudness_db: Some(-2.5),
            quality,
            choice_version: version,
        }
        .write(&path.with_extension("json"));
        path
    }

    #[test]
    fn a_cached_song_is_used_without_the_network() {
        let dir = tempfile::tempdir().unwrap();
        let yt = YouTube::new(dir.path().to_path_buf(), u64::MAX);
        let path = cache(
            dir.path(),
            "dQw4w9WgXcQ.251.webm",
            Some(Quality::High),
            stream::CHOICE_VERSION,
        );
        let audio = yt
            .audio(
                "dQw4w9WgXcQ",
                Quality::Normal,
                &|_, _| {},
                &AtomicBool::new(false),
            )
            .unwrap();
        assert_eq!(audio.path, path);
        assert_eq!(audio.itag, Some(251));
        assert_eq!(audio.loudness_db, Some(-2.5));
    }

    #[test]
    fn notes_beside_a_copy_survive_a_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("dQw4w9WgXcQ.140.json");
        let meta = Meta {
            loudness_db: Some(1.5),
            quality: Some(Quality::Normal),
            choice_version: 3,
        };
        meta.write(&path);
        assert_eq!(Meta::read(&path), meta);
        // Notes from older Melo only had the loudness.
        fs::write(&path, "{\"loudness_db\":-4.0}").unwrap();
        assert_eq!(
            Meta::read(&path),
            Meta {
                loudness_db: Some(-4.0),
                ..Meta::default()
            }
        );
    }

    #[test]
    fn a_copy_is_only_enough_for_the_setting_it_was_fetched_for_or_lower() {
        let fetched = |quality, choice_version| Meta {
            loudness_db: None,
            quality: Some(quality),
            choice_version,
        };
        let now = stream::CHOICE_VERSION;
        assert!(fetched(Quality::High, now).enough(Quality::High));
        assert!(fetched(Quality::High, now).enough(Quality::Low));
        assert!(fetched(Quality::Normal, now).enough(Quality::Normal));
        assert!(!fetched(Quality::Normal, now).enough(Quality::High));
        assert!(!fetched(Quality::Low, now).enough(Quality::Normal));
        // Melo has learnt a better format since, so it is worth asking again.
        assert!(!fetched(Quality::High, now - 1).enough(Quality::High));
        // Copies from older Melo say nothing, so they get one upgrade.
        assert!(!Meta::default().enough(Quality::Low));
    }

    #[test]
    fn the_best_copy_of_a_song_is_found_by_its_video_and_format() {
        let dir = tempfile::tempdir().unwrap();
        let now = stream::CHOICE_VERSION;
        assert!(cached(dir.path(), "dQw4w9WgXcQ").is_none());

        // A copy from older Melo is found, and its format is unknown.
        let old = cache(dir.path(), "dQw4w9WgXcQ.m4a", None, 0);
        let copy = cached(dir.path(), "dQw4w9WgXcQ").unwrap();
        assert_eq!((copy.path, copy.itag), (old, None));

        let low = cache(dir.path(), "dQw4w9WgXcQ.139.m4a", Some(Quality::Low), now);
        assert_eq!(cached(dir.path(), "dQw4w9WgXcQ").unwrap().path, low);
        let high = cache(dir.path(), "dQw4w9WgXcQ.251.webm", Some(Quality::High), now);
        let copy = cached(dir.path(), "dQw4w9WgXcQ").unwrap();
        assert_eq!((copy.path, copy.itag), (high, Some(251)));

        // Other songs, unfinished downloads and stray files are not copies of this one.
        cache(dir.path(), "aaaaaaaaaaa.141.m4a", Some(Quality::High), now);
        fs::write(dir.path().join("bbbbbbbbbbb.140.part"), b"half").unwrap();
        fs::write(dir.path().join("bbbbbbbbbbb.x.m4a"), b"odd").unwrap();
        assert!(cached(dir.path(), "bbbbbbbbbbb").is_none());
    }

    #[test]
    fn a_new_copy_is_named_after_its_format() {
        let dir = Path::new("/cache");
        let format = |itag, mime: &str| stream::AudioFormat {
            itag,
            url: String::new(),
            mime_type: mime.into(),
            bitrate: 0,
            content_length: None,
            drc: false,
            default_track: true,
            scrambled: None,
        };
        assert_eq!(
            copy_path(
                dir,
                "dQw4w9WgXcQ",
                &format(140, "audio/mp4; codecs=\"mp4a.40.2\"")
            ),
            dir.join("dQw4w9WgXcQ.140.m4a")
        );
        assert_eq!(
            copy_path(
                dir,
                "dQw4w9WgXcQ",
                &format(251, "audio/webm; codecs=\"opus\"")
            ),
            dir.join("dQw4w9WgXcQ.251.webm")
        );
    }

    #[test]
    fn trimming_deletes_the_oldest_songs_first() {
        let dir = tempfile::tempdir().unwrap();
        let yt = YouTube::new(dir.path().to_path_buf(), 10);
        let now = SystemTime::now();
        // Opus copies count towards the limit as much as AAC ones.
        for (i, name) in ["old.m4a", "mid.webm", "new.m4a"].iter().enumerate() {
            let path = dir.path().join(name);
            fs::write(&path, [0u8; 6]).unwrap();
            let file = fs::File::options().append(true).open(&path).unwrap();
            file.set_modified(now - Duration::from_secs(100 - i as u64 * 10))
                .unwrap();
        }
        fs::write(dir.path().join("old.json"), "{}").unwrap();
        yt.trim_cache(&dir.path().join("new.m4a"));
        assert!(!dir.path().join("old.m4a").exists());
        assert!(!dir.path().join("old.json").exists());
        assert!(!dir.path().join("mid.webm").exists());
        assert!(dir.path().join("new.m4a").exists());
    }
}
