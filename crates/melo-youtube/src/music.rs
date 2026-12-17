//! YouTube Music's web API: search.

use std::collections::HashSet;

use melo_models::YouTubeSong;
use serde_json::{Value, json};

use crate::http::Http;
use crate::{Error, Result};

pub(crate) const WEB_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";
const ORIGIN: &str = "https://music.youtube.com";
const SEARCH_URL: &str = "https://music.youtube.com/youtubei/v1/search?prettyPrint=false";
/// The web client's number for the `X-YouTube-Client-Name` header.
const WEB_CLIENT_ID: &str = "67";
/// Used when the home page can't be read for the current version.
const FALLBACK_VERSION: &str = "1.20261209.01.00";
/// Accepts the cookie notice, without which visitors in some countries get a consent page.
const CONSENT_COOKIE: &str = "SOCS=CAI";
/// The search filter for songs, as the web app sends it.
const SONGS_FILTER: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";

/// What the web app's page says about the session: its client version and visitor id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WebConfig {
    pub version: String,
    pub visitor_data: Option<String>,
}

impl WebConfig {
    pub fn fallback() -> Self {
        Self {
            version: FALLBACK_VERSION.into(),
            visitor_data: None,
        }
    }

    pub fn fetch(http: &Http) -> Result<Self> {
        let page = http.get_text(
            &format!("{ORIGIN}/"),
            &[
                ("Cookie", CONSENT_COOKIE),
                ("Accept-Language", "en-US,en;q=0.9"),
            ],
        )?;
        Ok(Self::from_page(&page))
    }

    fn from_page(page: &str) -> Self {
        Self {
            version: config_value(page, "INNERTUBE_CLIENT_VERSION")
                .unwrap_or_else(|| FALLBACK_VERSION.into()),
            visitor_data: config_value(page, "VISITOR_DATA"),
        }
    }
}

/// Finds `"key":"value"` in the page's inline config.
fn config_value(page: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":\"");
    let start = page.find(&needle)? + needle.len();
    let len = page[start..].find('"')?;
    let value = &page[start..start + len];
    (!value.is_empty()).then(|| value.to_string())
}

pub(crate) fn search(http: &Http, config: &WebConfig, query: &str) -> Result<Vec<YouTubeSong>> {
    let mut client = json!({
        "clientName": "WEB_REMIX",
        "clientVersion": config.version,
        "hl": "en",
        "gl": "US",
    });
    if let Some(v) = &config.visitor_data {
        client["visitorData"] = json!(v);
    }
    let body = json!({
        "context": { "client": client },
        "query": query,
        "params": SONGS_FILTER,
    });
    let mut headers = vec![
        ("Origin", ORIGIN),
        ("Referer", "https://music.youtube.com/"),
        ("X-YouTube-Client-Name", WEB_CLIENT_ID),
        ("X-YouTube-Client-Version", config.version.as_str()),
        ("Cookie", CONSENT_COOKIE),
    ];
    if let Some(v) = &config.visitor_data {
        headers.push(("X-Goog-Visitor-Id", v.as_str()));
    }
    let root = http.post_json(SEARCH_URL, &headers, &body)?;
    if root.get("contents").is_none() && root.get("error").is_some() {
        let message = root["error"]["message"].as_str().unwrap_or("unknown error");
        return Err(Error::Parse(message.to_string()));
    }
    Ok(parse_search(&root))
}

/// Every song in a search response, in the order YouTube Music shows them.
pub fn parse_search(root: &Value) -> Vec<YouTubeSong> {
    let mut items = Vec::new();
    collect(root, "musicResponsiveListItemRenderer", &mut items);
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter_map(parse_item)
        .filter(|s| seen.insert(s.video_id.clone()))
        .collect()
}

/// Gathers every object under `key`, wherever it sits, so a change in how YouTube nests
/// shelves doesn't lose the results.
fn collect<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            for (k, child) in map {
                if k == key {
                    out.push(child);
                } else {
                    collect(child, key, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|i| collect(i, key, out)),
        _ => {}
    }
}

fn parse_item(item: &Value) -> Option<YouTubeSong> {
    let columns = item["flexColumns"].as_array()?;
    let column_runs = |i: usize| {
        columns
            .get(i)
            .and_then(|c| c["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].as_array())
    };
    let title_runs = column_runs(0)?;
    let video_id = item["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| title_runs[0]["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        .or_else(|| {
            item["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]
                ["musicPlayButtonRenderer"]["playNavigationEndpoint"]["watchEndpoint"]
                ["videoId"]
                .as_str()
        })?;
    let title = join_text(title_runs.iter());

    let mut artist = String::new();
    let mut album = None;
    let mut duration_ms = 0;
    // The second column reads like "Artist & Artist • Album • 3:45", split into runs.
    let details = column_runs(1).map(Vec::as_slice).unwrap_or_default();
    for part in details.split(|r| r["text"].as_str() == Some(" • ")) {
        let text = join_text(part.iter());
        if part
            .iter()
            .any(|r| page_type(r) == Some("MUSIC_PAGE_TYPE_ALBUM"))
        {
            album = Some(text);
        } else if let Some(ms) = parse_duration(&text) {
            duration_ms = ms;
        } else if artist.is_empty() && !matches!(text.as_str(), "Song" | "Video" | "") {
            artist = text;
        }
    }
    if duration_ms == 0 {
        duration_ms = item["fixedColumns"][0]["musicResponsiveListItemFixedColumnRenderer"]["text"]
            ["runs"][0]["text"]
            .as_str()
            .and_then(parse_duration)
            .unwrap_or(0);
    }
    let thumbnail = item["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
        .as_array()
        .and_then(|t| t.iter().max_by_key(|t| t["width"].as_u64().unwrap_or(0)))
        .and_then(|t| t["url"].as_str())
        .map(larger_thumbnail);
    let explicit = item["badges"].as_array().is_some_and(|badges| {
        badges.iter().any(|b| {
            b["musicInlineBadgeRenderer"]["icon"]["iconType"].as_str()
                == Some("MUSIC_EXPLICIT_BADGE")
        })
    });
    Some(YouTubeSong {
        video_id: video_id.to_string(),
        title,
        artist,
        album,
        duration_ms,
        thumbnail,
        explicit,
    })
}

fn join_text<'a>(runs: impl Iterator<Item = &'a Value>) -> String {
    runs.filter_map(|r| r["text"].as_str()).collect()
}

fn page_type(run: &Value) -> Option<&str> {
    run["navigationEndpoint"]["browseEndpoint"]["browseEndpointContextSupportedConfigs"]
        ["browseEndpointContextMusicConfig"]["pageType"]
        .as_str()
}

/// "3:45" or "1:02:03" in milliseconds.
fn parse_duration(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut total = 0u64;
    for p in parts {
        if p.is_empty() || p.len() > 2 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        total = total * 60 + p.parse::<u64>().ok()?;
    }
    Some(total * 1000)
}

/// Google's image server takes the size in the address; ask for one fit for a player.
fn larger_thumbnail(url: &str) -> String {
    let host_ok = url.starts_with("https://lh3.googleusercontent.com/")
        || url.starts_with("https://yt3.googleusercontent.com/");
    match url.rfind("=w") {
        Some(i) if host_ok => format!("{}=w544-h544-l90-rj", &url[..i]),
        _ => url.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Value {
        json!({ "text": text })
    }

    fn link(text: &str, page: &str) -> Value {
        json!({
            "text": text,
            "navigationEndpoint": { "browseEndpoint": {
                "browseId": "x",
                "browseEndpointContextSupportedConfigs": {
                    "browseEndpointContextMusicConfig": { "pageType": page }
                }
            }}
        })
    }

    fn item(video_id: &str, title: &str, details: Vec<Value>) -> Value {
        json!({ "musicResponsiveListItemRenderer": {
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://lh3.googleusercontent.com/abc=w60-h60-l90-rj", "width": 60 },
                { "url": "https://lh3.googleusercontent.com/abc=w120-h120-l90-rj", "width": 120 }
            ]}}},
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": title, "navigationEndpoint": { "watchEndpoint": { "videoId": video_id } } }
                ]}}},
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": details }}}
            ],
            "badges": [{ "musicInlineBadgeRenderer": { "icon": { "iconType": "MUSIC_EXPLICIT_BADGE" } } }],
            "playlistItemData": { "videoId": video_id }
        }})
    }

    fn response(items: Vec<Value>) -> Value {
        json!({ "contents": { "tabbedSearchResultsRenderer": { "tabs": [{ "tabRenderer": {
            "content": { "sectionListRenderer": { "contents": [
                { "musicShelfRenderer": { "contents": items } }
            ]}}
        }}]}}})
    }

    #[test]
    fn reads_songs_with_artists_album_and_length() {
        let root = response(vec![
            item(
                "abc123",
                "101",
                vec![
                    link("Seedhe Maut", "MUSIC_PAGE_TYPE_ARTIST"),
                    run(" & "),
                    link("Sez on the Beat", "MUSIC_PAGE_TYPE_ARTIST"),
                    run(" • "),
                    link("Nayaab", "MUSIC_PAGE_TYPE_ALBUM"),
                    run(" • "),
                    run("3:41"),
                ],
            ),
            item("abc123", "101", vec![]),
            item(
                "def456",
                "Long Mix",
                vec![
                    run("Song"),
                    run(" • "),
                    run("Unlinked Artist"),
                    run(" • "),
                    run("1:02:03"),
                ],
            ),
        ]);
        let songs = parse_search(&root);
        assert_eq!(songs.len(), 2, "duplicates are dropped");
        let first = &songs[0];
        assert_eq!(first.video_id, "abc123");
        assert_eq!(first.title, "101");
        assert_eq!(first.artist, "Seedhe Maut & Sez on the Beat");
        assert_eq!(first.album.as_deref(), Some("Nayaab"));
        assert_eq!(first.duration_ms, 221_000);
        assert!(first.explicit);
        assert_eq!(
            first.thumbnail.as_deref(),
            Some("https://lh3.googleusercontent.com/abc=w544-h544-l90-rj")
        );
        assert_eq!(songs[1].artist, "Unlinked Artist");
        assert_eq!(songs[1].album, None);
        assert_eq!(songs[1].duration_ms, 3_723_000);
    }

    #[test]
    fn an_empty_response_has_no_songs() {
        assert!(parse_search(&json!({})).is_empty());
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("0:59"), Some(59_000));
        assert_eq!(parse_duration("12:00"), Some(720_000));
        assert_eq!(parse_duration("1.2M plays"), None);
        assert_eq!(parse_duration("2025"), None);
        assert_eq!(parse_duration("a:bc"), None);
    }

    #[test]
    fn reads_the_config_from_the_page() {
        let page = r#"<script>ytcfg.set({"INNERTUBE_CLIENT_VERSION":"1.20261201.03.00","VISITOR_DATA":"Cgt4eXo%3D","X":""});</script>"#;
        let config = WebConfig::from_page(page);
        assert_eq!(config.version, "1.20261201.03.00");
        assert_eq!(config.visitor_data.as_deref(), Some("Cgt4eXo%3D"));
        assert_eq!(
            WebConfig::from_page("consent page").version,
            FALLBACK_VERSION
        );
    }

    #[test]
    fn thumbnails_are_only_resized_on_googles_image_server() {
        assert_eq!(
            larger_thumbnail("https://i.ytimg.com/vi/x/hqdefault.jpg?w=1"),
            "https://i.ytimg.com/vi/x/hqdefault.jpg?w=1"
        );
    }
}
