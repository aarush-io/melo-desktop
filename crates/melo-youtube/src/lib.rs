//! YouTube Music for Melo.
//!
//! Search uses YouTube Music's own web API. To play a song, Melo finds its audio stream
//! ([`stream`], the one module that needs fixing when YouTube changes), downloads the audio
//! to a cache folder and plays the file in its own engine. YouTube's player never runs, so
//! there are no ads.
//!
//! Every call blocks; run them off the UI thread.

mod download;
mod error;
mod http;
mod music;
pub mod stream;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::SystemTime;

use melo_models::YouTubeSong;
use tracing::{debug, info, warn};

pub use error::{Error, Result};
pub use music::parse_search;
pub use stream::Quality;

use http::Http;
use music::WebConfig;

/// Covers larger than this are not downloaded.
const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;

/// A song's audio, saved where the engine can open it.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub path: PathBuf,
    /// How much louder than YouTube's reference level the song is, in dB.
    pub loudness_db: Option<f32>,
}

pub struct YouTube {
    http: Http,
    web: Mutex<Option<WebConfig>>,
    audio_dir: PathBuf,
    /// The cache is trimmed back to this after each download.
    cache_limit: u64,
}

impl YouTube {
    /// `audio_dir` is where downloaded songs are kept, up to `cache_limit` bytes.
    pub fn new(audio_dir: PathBuf, cache_limit: u64) -> Self {
        Self {
            http: Http::new(),
            web: Mutex::new(None),
            audio_dir,
            cache_limit,
        }
    }

    /// Songs on YouTube Music matching `query`, best match first.
    pub fn search(&self, query: &str) -> Result<Vec<YouTubeSong>> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let config = self.web_config();
        let songs = music::search(&self.http, &config, query)?;
        debug!(query, results = songs.len(), "YouTube Music search");
        Ok(songs)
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
        let path = self.audio_dir.join(format!("{video_id}.m4a"));
        let meta_path = path.with_extension("json");
        if path.is_file() {
            touch(&path);
            return Ok(Audio {
                loudness_db: read_loudness(&meta_path),
                path,
            });
        }

        let visitor = self.web_config().visitor_data;
        let mut failures = Vec::new();
        for client in stream::CLIENTS {
            let attempt = stream::fetch_player(&self.http, client, video_id, visitor.as_deref())
                .and_then(|info| {
                    let format = stream::choose(&info.formats, quality).ok_or_else(|| {
                        Error::NoStream(format!("{} offered no AAC audio", client.name))
                    })?;
                    let headers = [("User-Agent", client.user_agent)];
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
                    Ok(info.loudness_db)
                });
            match attempt {
                Ok(loudness_db) => {
                    if let Some(db) = loudness_db {
                        let _ = fs::write(&meta_path, format!("{{\"loudness_db\":{db}}}"));
                    }
                    self.trim_cache(&path);
                    return Ok(Audio { path, loudness_db });
                }
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => {
                    warn!(video_id, client = client.name, error = %e, "no stream from this client");
                    failures.push((client.name, e));
                }
            }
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
            .filter(|e| e.path().extension().is_some_and(|x| x == "m4a"))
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
