//! NetEase Cloud Music, a large streaming service whose listeners add timed lyrics, many for
//! songs other sources lack. Its web search and lyrics need no account.

use melo_models::{Lyrics, LyricsCandidate, LyricsSource};
use melo_net::Http;
use serde::Deserialize;
use tracing::{info, warn};

use crate::lrc::parse_lrc;
use crate::rank::{SAME_LENGTH_MS, length_off};

const BASE: &str = "https://music.163.com/api";
/// Lyrics are fetched for at most this many results, so a search stays quick.
const MOST_FETCHED: usize = 4;
/// The web API answers only requests that look like they come from its own site.
const REFERER: (&str, &str) = ("Referer", "https://music.163.com/");

#[derive(Debug, Deserialize)]
struct SearchReply {
    #[serde(default)]
    result: Option<SearchResult>,
}

#[derive(Debug, Deserialize)]
struct SearchResult {
    #[serde(default)]
    songs: Vec<Song>,
}

#[derive(Debug, Deserialize)]
struct Song {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    artists: Vec<Named>,
    #[serde(default)]
    album: Option<Named>,
    /// In ms.
    #[serde(default)]
    duration: u64,
}

#[derive(Debug, Deserialize)]
struct Named {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct LyricReply {
    #[serde(default)]
    lrc: Option<LyricText>,
    #[serde(default)]
    nolyric: bool,
}

#[derive(Debug, Deserialize)]
struct LyricText {
    #[serde(default)]
    lyric: String,
}

pub struct NetEase {
    http: Http,
}

impl Default for NetEase {
    fn default() -> Self {
        Self::new()
    }
}

impl NetEase {
    pub fn new() -> Self {
        Self { http: Http::new() }
    }

    /// Lyrics for songs under these names, closest in length first. Results far from the
    /// song's length are left out when its length is known.
    pub fn search(
        &self,
        title: &str,
        artist: &str,
        duration_ms: u64,
    ) -> melo_net::Result<Vec<LyricsCandidate>> {
        let words = format!("{title} {artist}");
        let url = format!(
            "{BASE}/search/get?s={}&type=1&limit=10",
            crate::lrclib::percent(words.trim())
        );
        let songs = self
            .http
            .get_json::<SearchReply>(&url, &[REFERER])?
            .and_then(|r| r.result)
            .map(|r| r.songs)
            .unwrap_or_default();
        let close_count = closest_count(&songs, duration_ms);
        info!(count = songs.len(), close = close_count, "NetEase search");
        let mut out = Vec::new();
        for song in closest(songs, duration_ms).into_iter().take(MOST_FETCHED) {
            match self.lyrics(song.id) {
                Ok(Some(lyrics)) => out.push(candidate(song, lyrics)),
                Ok(None) => {}
                Err(e) => warn!(error = %e, id = song.id, "NetEase lyrics failed"),
            }
        }
        Ok(out)
    }

    /// The best timed lyrics for the song, or `None` when none are close in length.
    pub fn find(
        &self,
        title: &str,
        artist: &str,
        duration_ms: u64,
    ) -> melo_net::Result<Option<Lyrics>> {
        let found = self.search(title, artist, duration_ms)?;
        Ok(found
            .into_iter()
            .find(|c| c.lyrics.is_synced() || c.lyrics.instrumental)
            .map(|c| c.lyrics))
    }

    fn lyrics(&self, id: u64) -> melo_net::Result<Option<Lyrics>> {
        let url = format!("{BASE}/song/lyric?id={id}&lv=1&kv=1&tv=-1");
        Ok(self
            .http
            .get_json::<LyricReply>(&url, &[REFERER])?
            .and_then(to_lyrics))
    }
}

/// Results close to the song's length, closest first; all of them when the length is
/// unknown.
fn closest(mut songs: Vec<Song>, duration_ms: u64) -> Vec<Song> {
    songs.retain(|s| duration_ms == 0 || length_off(s.duration, duration_ms) <= SAME_LENGTH_MS);
    songs.sort_by_key(|s| length_off(s.duration, duration_ms));
    songs
}

fn closest_count(songs: &[Song], duration_ms: u64) -> usize {
    songs
        .iter()
        .filter(|s| duration_ms == 0 || length_off(s.duration, duration_ms) <= SAME_LENGTH_MS)
        .count()
}

fn candidate(song: Song, lyrics: Lyrics) -> LyricsCandidate {
    LyricsCandidate {
        id: format!("netease:{}", song.id),
        title: song.name,
        artist: song
            .artists
            .into_iter()
            .map(|a| a.name)
            .filter(|n| !n.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        album: song.album.map(|a| a.name).filter(|n| !n.is_empty()),
        duration_ms: song.duration,
        lyrics,
    }
}

/// NetEase marks a song with no words with this line.
const INSTRUMENTAL: &str = "纯音乐，请欣赏";

fn to_lyrics(reply: LyricReply) -> Option<Lyrics> {
    if reply.nolyric {
        return None;
    }
    let text = reply.lrc?.lyric;
    if text.contains(INSTRUMENTAL) {
        return Some(Lyrics {
            source: LyricsSource::NetEase,
            synced: Vec::new(),
            plain: None,
            instrumental: true,
            credit: Some(CREDIT.into()),
        });
    }
    let synced: Vec<_> = parse_lrc(&text)
        .into_iter()
        .filter(|l| !is_credit(&l.text))
        .collect();
    let plain = if synced.is_empty() {
        let words: Vec<_> = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('[') && !is_credit(l))
            .collect();
        (!words.is_empty()).then(|| words.join("\n"))
    } else {
        Some(
            synced
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };
    if synced.is_empty() && plain.is_none() {
        return None;
    }
    Some(Lyrics {
        source: LyricsSource::NetEase,
        synced,
        plain,
        instrumental: false,
        credit: Some(CREDIT.into()),
    })
}

const CREDIT: &str = "Lyrics from NetEase Cloud Music";

/// Lines naming who wrote, played or produced the song, which NetEase puts before the
/// words: "作词 : Name", "Composer: Name", "Producer：Name".
fn is_credit(line: &str) -> bool {
    const ROLES: [&str; 22] = [
        "作词",
        "作曲",
        "编曲",
        "制作人",
        "制作",
        "演唱",
        "混音",
        "母带",
        "录音",
        "和声",
        "吉他",
        "贝斯",
        "鼓",
        "监制",
        "出品",
        "lyrics",
        "lyricist",
        "composer",
        "arranger",
        "producer",
        "written by",
        "mixed by",
    ];
    let Some((role, name)) = line.split_once([':', '：']) else {
        return false;
    };
    let role = role.trim().to_lowercase();
    !name.trim().is_empty() && role.chars().count() <= 16 && ROLES.iter().any(|r| role.contains(r))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: u64, duration: u64) -> Song {
        Song {
            id,
            name: "S".into(),
            artists: vec![Named { name: "A".into() }],
            album: None,
            duration,
        }
    }

    #[test]
    fn keeps_results_close_in_length_closest_first() {
        let kept = closest(
            vec![song(1, 260_000), song(2, 202_000), song(3, 200_500)],
            200_000,
        );
        let ids: Vec<_> = kept.iter().map(|s| s.id).collect();
        assert_eq!(ids, vec![3, 2]);
    }

    #[test]
    fn reads_timed_lyrics_without_the_credits() {
        let reply: LyricReply = serde_json::from_str(
            r#"{"lrc":{"version":3,"lyric":"[00:00.000] 作词 : Someone\n[00:00.500] 作曲 : Someone\n[00:12.40]First line\n[00:15.00]Second line\n"},"code":200}"#,
        )
        .unwrap();
        let lyrics = to_lyrics(reply).unwrap();
        assert_eq!(lyrics.source, LyricsSource::NetEase);
        let lines: Vec<_> = lyrics.synced.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(lines, ["First line", "Second line"]);
        assert_eq!(lyrics.synced[0].start_ms, 12_400);
    }

    #[test]
    fn knows_an_instrumental_and_a_song_without_lyrics() {
        let none: LyricReply = serde_json::from_str(r#"{"nolyric":true,"code":200}"#).unwrap();
        assert!(to_lyrics(none).is_none());
        let music: LyricReply =
            serde_json::from_str(r#"{"lrc":{"lyric":"[00:00.00] 纯音乐，请欣赏\n"},"code":200}"#)
                .unwrap();
        assert!(to_lyrics(music).unwrap().instrumental);
    }

    #[test]
    fn leaves_lines_that_only_look_like_credits() {
        assert!(is_credit("Producer：Someone"));
        assert!(!is_credit("Love me: tell me why"));
        assert!(!is_credit("作词 :"));
    }
}
