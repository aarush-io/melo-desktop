//! LRCLIB (lrclib.net), a free, open lyrics database with synced lyrics.

use melo_models::{Lyrics, LyricsCandidate, LyricsSource};
use melo_net::Http;
use serde::Deserialize;
use tracing::debug;

use crate::lrc::parse_lrc;

const BASE: &str = "https://lrclib.net/api";
/// A search result counts as the same recording when its length is this close.
const DURATION_SLACK_S: f64 = 3.0;

/// What to look up.
#[derive(Debug, Clone, Default)]
pub struct Query<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: Option<&'a str>,
    /// 0 when unknown.
    pub duration_ms: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Record {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    album_name: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

pub struct Lrclib {
    http: Http,
}

impl Default for Lrclib {
    fn default() -> Self {
        Self::new()
    }
}

impl Lrclib {
    pub fn new() -> Self {
        Self { http: Http::new() }
    }

    /// Lyrics for the song, or `None` when LRCLIB doesn't know it.
    pub fn find(&self, q: &Query<'_>) -> melo_net::Result<Option<Lyrics>> {
        let seconds = (q.duration_ms as f64 / 1000.0).round();
        if q.duration_ms > 0 {
            let mut params = vec![
                ("track_name", q.title.to_string()),
                ("artist_name", q.artist.to_string()),
                ("duration", format!("{seconds}")),
            ];
            if let Some(album) = q.album.filter(|a| !a.is_empty()) {
                params.push(("album_name", album.to_string()));
            }
            let url = format!("{BASE}/get?{}", encode(&params));
            if let Some(record) = self.http.get_json::<Record>(&url, &[])?
                && let Some(lyrics) = to_lyrics(record)
            {
                return Ok(Some(lyrics));
            }
        }
        let url = format!(
            "{BASE}/search?{}",
            encode(&[
                ("track_name", q.title.to_string()),
                ("artist_name", q.artist.to_string()),
            ])
        );
        let results = self
            .http
            .get_json::<Vec<Record>>(&url, &[])?
            .unwrap_or_default();
        debug!(count = results.len(), "LRCLIB search");
        Ok(pick(results, q.duration_ms).and_then(to_lyrics))
    }
}

impl Lrclib {
    /// Every set of lyrics LRCLIB has under these names, the ones closest to the song's
    /// length first, timed before plain. For picking by hand when the automatic choice is
    /// wrong.
    pub fn search(
        &self,
        title: &str,
        artist: &str,
        duration_ms: u64,
    ) -> melo_net::Result<Vec<LyricsCandidate>> {
        let mut params = vec![("track_name", title.to_string())];
        if !artist.trim().is_empty() {
            params.push(("artist_name", artist.to_string()));
        }
        let url = format!("{BASE}/search?{}", encode(&params));
        let results = self
            .http
            .get_json::<Vec<Record>>(&url, &[])?
            .unwrap_or_default();
        Ok(rank(results, duration_ms)
            .into_iter()
            .filter_map(candidate)
            .collect())
    }
}

/// Results in the order a person would want them: close in length, then timed, then plain.
fn rank(mut results: Vec<Record>, duration_ms: u64) -> Vec<Record> {
    let target = duration_ms as f64 / 1000.0;
    results.sort_by_key(|r| {
        let off = match (duration_ms, r.duration) {
            (0, _) | (_, None) => 0,
            (_, Some(d)) => ((d - target).abs()).round() as u64,
        };
        (
            off > DURATION_SLACK_S as u64,
            r.synced_lyrics.as_deref().is_none_or(str::is_empty),
            off,
        )
    });
    results
}

fn candidate(r: Record) -> Option<LyricsCandidate> {
    let id = r.id.map(|id| format!("lrclib:{id}")).unwrap_or_default();
    let title = r.track_name.clone().unwrap_or_default();
    let artist = r.artist_name.clone().unwrap_or_default();
    let album = r.album_name.clone().filter(|a| !a.is_empty());
    let duration_ms = r.duration.map(|d| (d * 1000.0).round() as u64).unwrap_or(0);
    let lyrics = to_lyrics(r)?;
    Some(LyricsCandidate {
        id,
        title,
        artist,
        album,
        duration_ms,
        lyrics,
    })
}

/// The best search result: synced and close in length first, then anything close in length.
fn pick(results: Vec<Record>, duration_ms: u64) -> Option<Record> {
    let target = duration_ms as f64 / 1000.0;
    let close = |r: &Record| {
        duration_ms == 0
            || r.duration
                .is_some_and(|d| (d - target).abs() <= DURATION_SLACK_S)
    };
    let mut candidates: Vec<Record> = results.into_iter().filter(close).collect();
    candidates.sort_by_key(|r| {
        (
            r.synced_lyrics.as_deref().is_none_or(str::is_empty),
            r.plain_lyrics.as_deref().is_none_or(str::is_empty) && !r.instrumental,
        )
    });
    candidates.into_iter().next()
}

fn to_lyrics(r: Record) -> Option<Lyrics> {
    let synced = r
        .synced_lyrics
        .as_deref()
        .map(parse_lrc)
        .unwrap_or_default();
    let plain = r.plain_lyrics.filter(|p| !p.trim().is_empty());
    if synced.is_empty() && plain.is_none() && !r.instrumental {
        return None;
    }
    Some(Lyrics {
        source: LyricsSource::Lrclib,
        synced,
        plain,
        instrumental: r.instrumental,
        credit: Some("Lyrics from LRCLIB".into()),
    })
}

/// Encodes query parameters.
fn encode(params: &[(&str, String)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{k}={}", percent(v)))
        .collect::<Vec<_>>()
        .join("&")
}

pub(crate) fn percent(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(duration: f64, synced: bool) -> Record {
        Record {
            id: None,
            track_name: None,
            artist_name: None,
            album_name: None,
            duration: Some(duration),
            instrumental: false,
            plain_lyrics: Some("words".into()),
            synced_lyrics: synced.then(|| "[00:01.00]words".into()),
        }
    }

    #[test]
    fn picks_a_synced_result_of_the_right_length() {
        let chosen = pick(
            vec![
                record(200.0, false),
                record(300.0, true),
                record(201.0, true),
            ],
            200_000,
        )
        .unwrap();
        assert_eq!(chosen.duration, Some(201.0));
    }

    #[test]
    fn refuses_results_of_another_length() {
        assert!(pick(vec![record(260.0, true)], 200_000).is_none());
    }

    #[test]
    fn reads_an_lrclib_reply() {
        let r: Record = serde_json::from_str(
            r#"{"id":1,"trackName":"S","artistName":"A","albumName":"B","duration":200,
            "instrumental":false,"plainLyrics":"Hello\nWorld",
            "syncedLyrics":"[00:01.00] Hello\n[00:02.50] World"}"#,
        )
        .unwrap();
        let lyrics = to_lyrics(r).unwrap();
        assert_eq!(lyrics.synced.len(), 2);
        assert_eq!(lyrics.synced[1].start_ms, 2_500);
        assert_eq!(lyrics.plain.as_deref(), Some("Hello\nWorld"));
    }

    #[test]
    fn ranks_close_lengths_first_then_timed() {
        let ranked = rank(
            vec![
                record(300.0, true),
                record(200.0, false),
                record(202.0, true),
            ],
            200_000,
        );
        let order: Vec<_> = ranked.iter().map(|r| r.duration.unwrap()).collect();
        assert_eq!(order, vec![202.0, 200.0, 300.0]);
    }

    #[test]
    fn encodes_names() {
        assert_eq!(percent("AC/DC & Co"), "AC%2FDC%20%26%20Co");
    }
}
