//! YouTube Music's web API: the requests behind search, pages, radio and the library.

use std::time::{SystemTime, UNIX_EPOCH};

use melo_models::YouTubeSearchFilter;
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use crate::http::Http;
use crate::{Error, Result};

pub(crate) const WEB_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";
pub(crate) const ORIGIN: &str = "https://music.youtube.com";
/// The web client's number for the `X-YouTube-Client-Name` header.
const WEB_CLIENT_ID: &str = "67";
/// Used when the home page can't be read for the current version.
const FALLBACK_VERSION: &str = "1.20261209.01.00";
/// Accepts the cookie notice, without which visitors in some countries get a consent page.
pub(crate) const CONSENT_COOKIE: &str = "SOCS=CAI";

/// The search filters, as the web app sends them.
pub(crate) fn filter_params(filter: YouTubeSearchFilter) -> &'static [&'static str] {
    match filter {
        YouTubeSearchFilter::Songs => &["EgWKAQIIAWoKEAkQBRAKEAMQBA=="],
        YouTubeSearchFilter::Videos => &["EgWKAQIQAWoMEA4QChADEAQQCRAF"],
        YouTubeSearchFilter::Albums => &["EgWKAQIYAWoMEA4QChADEAQQCRAF"],
        YouTubeSearchFilter::Artists => &["EgWKAQIgAWoMEA4QChADEAQQCRAF"],
        // Playlists made by YouTube Music first, then those made by listeners.
        YouTubeSearchFilter::Playlists => &[
            "EgeKAQQoADgBagwQDhAKEAMQBBAJEAU=",
            "EgeKAQQoAEABagwQDhAKEAMQBBAJEAU=",
        ],
    }
}

/// What the web app's page says about the session: its client version and visitor id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WebConfig {
    pub version: String,
    pub visitor_data: Option<String>,
    /// The id of YouTube's current player script, for unscrambling stream addresses.
    pub player_id: Option<String>,
}

impl WebConfig {
    pub fn fallback() -> Self {
        Self {
            version: FALLBACK_VERSION.into(),
            visitor_data: None,
            player_id: None,
        }
    }

    pub fn fetch(http: &Http) -> Result<Self> {
        let page = http.get_text(
            &format!("{}/", base()),
            &[
                ("Cookie", CONSENT_COOKIE),
                ("Accept-Language", "en-US,en;q=0.9"),
            ],
        )?;
        Ok(Self::from_page(&page))
    }

    pub fn from_page(page: &str) -> Self {
        Self {
            version: config_value(page, "INNERTUBE_CLIENT_VERSION")
                .unwrap_or_else(|| FALLBACK_VERSION.into()),
            visitor_data: config_value(page, "VISITOR_DATA"),
            player_id: config_value(page, "PLAYER_JS_URL")
                .and_then(|url| crate::cipher::player_id_in(&url.replace("\\/", "/"))),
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

/// A signed-in session: the cookies YouTube Music set in the sign-in window, and which
/// account to use.
#[derive(Clone, PartialEq, Eq)]
pub struct Auth {
    /// Every cookie for music.youtube.com, as a `Cookie` header.
    pub cookies: String,
    /// The `SAPISID` cookie, which signs each request.
    pub sapisid: String,
    /// Which of the Google accounts signed in to the window, counting from 0.
    pub auth_user: u32,
    /// A brand account's page id, when one is chosen rather than the main account.
    pub page_id: Option<String>,
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print the cookies, which would sign anyone in.
        f.debug_struct("Auth")
            .field("auth_user", &self.auth_user)
            .field("page_id", &self.page_id)
            .finish_non_exhaustive()
    }
}

/// Whether a browser would send a cookie of this domain to music.youtube.com. The web view's
/// cookies are picked with this: asked for one address, macOS gives only those whose domain is
/// exactly it, which leaves out the sign-in cookies kept for all of youtube.com.
pub fn is_music_cookie(domain: &str) -> bool {
    matches!(
        domain.trim_start_matches('.'),
        "youtube.com" | "music.youtube.com"
    )
}

impl Auth {
    /// Builds a session from the sign-in window's cookies, if they hold a signed-in one.
    pub fn from_cookies(cookies: &[(String, String)]) -> Option<Self> {
        let find = |name: &str| {
            cookies
                .iter()
                .find(|(n, v)| n == name && !v.is_empty())
                .map(|(_, v)| v.clone())
        };
        let sapisid = find("SAPISID").or_else(|| find("__Secure-3PAPISID"))?;
        let mut header: Vec<String> = cookies
            .iter()
            .filter(|(n, v)| is_cookie_token(n) && !v.contains(';'))
            .map(|(n, v)| format!("{n}={v}"))
            .collect();
        if !cookies.iter().any(|(n, _)| n == "SOCS") {
            header.push(CONSENT_COOKIE.into());
        }
        Some(Self {
            cookies: header.join("; "),
            sapisid,
            auth_user: 0,
            page_id: None,
        })
    }

    /// A made-up session for the stand-in server, when a debug build is pointed at one.
    pub fn for_test_server() -> Option<Self> {
        test_server().map(|_| Self {
            cookies: "SAPISID=test".into(),
            sapisid: "test".into(),
            auth_user: 0,
            page_id: None,
        })
    }

    /// Whether `other` is the same account, even if its cookies were refreshed since.
    pub fn same_account(&self, other: &Self) -> bool {
        self.sapisid == other.sapisid
            && self.auth_user == other.auth_user
            && self.page_id == other.page_id
    }

    /// The `Authorization` header YouTube Music's web app sends: a hash of the time, the
    /// SAPISID cookie and the origin.
    pub fn authorization(&self, now_secs: u64) -> String {
        self.authorization_for(ORIGIN, now_secs)
    }

    /// The same header for requests from another of YouTube's sites, such as www.
    pub fn authorization_for(&self, origin: &str, now_secs: u64) -> String {
        let hex = sha1_hex(&format!("{now_secs} {} {origin}", self.sapisid));
        format!("SAPISIDHASH {now_secs}_{hex}")
    }
}

fn sha1_hex(text: &str) -> String {
    Sha1::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn is_cookie_token(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b';' | b'=' | b','))
}

/// Requests to YouTube Music, signed in or not.
pub(crate) struct Client<'a> {
    pub http: &'a Http,
    pub config: &'a WebConfig,
    pub auth: Option<&'a Auth>,
}

impl Client<'_> {
    /// Calls an endpoint such as `browse` with `body`, adding the client context.
    pub fn call(&self, endpoint: &str, query: &str, mut body: Value) -> Result<Value> {
        let mut client = json!({
            "clientName": "WEB_REMIX",
            "clientVersion": self.config.version,
            "hl": "en",
            "gl": "US",
        });
        if let Some(v) = &self.config.visitor_data {
            client["visitorData"] = json!(v);
        }
        let mut context = json!({ "client": client });
        if let Some(page_id) = self.auth.and_then(|a| a.page_id.as_ref()) {
            context["user"] = json!({ "onBehalfOfUser": page_id });
        }
        body["context"] = context;

        let signed = self.auth.map(|a| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            (a.authorization(now), a.auth_user.to_string())
        });
        let cookie = self.auth.map_or(CONSENT_COOKIE, |a| a.cookies.as_str());
        let mut headers = vec![
            ("Origin", ORIGIN),
            ("X-Origin", ORIGIN),
            ("Referer", "https://music.youtube.com/"),
            ("X-YouTube-Client-Name", WEB_CLIENT_ID),
            ("X-YouTube-Client-Version", self.config.version.as_str()),
            ("Cookie", cookie),
        ];
        if let Some(v) = &self.config.visitor_data {
            headers.push(("X-Goog-Visitor-Id", v.as_str()));
        }
        if let Some((authorization, user)) = &signed {
            headers.push(("Authorization", authorization.as_str()));
            headers.push(("X-Goog-AuthUser", user.as_str()));
        }
        let url = format!("{}/youtubei/v1/{endpoint}?prettyPrint=false{query}", base());
        let root = self.http.post_json(&url, &headers, &body)?;
        if root.get("error").is_some() && root.get("contents").is_none() {
            let message = root["error"]["message"].as_str().unwrap_or("unknown error");
            return Err(Error::Parse(message.to_string()));
        }
        Ok(root)
    }

    pub fn search(&self, query: &str, params: &str) -> Result<Value> {
        self.call("search", "", json!({ "query": query, "params": params }))
    }

    pub fn browse(&self, browse_id: &str, params: Option<&str>) -> Result<Value> {
        let mut body = json!({ "browseId": browse_id });
        if let Some(p) = params {
            body["params"] = json!(p);
        }
        self.call("browse", "", body)
    }

    /// The next part of a long list. YouTube Music's older lists take the token in the
    /// address and newer ones in the body; sending both works for either.
    pub fn more(&self, endpoint: &str, token: &str) -> Result<Value> {
        let encoded = encode(token);
        let query = format!("&ctoken={encoded}&continuation={encoded}&type=next");
        self.call(endpoint, &query, json!({ "continuation": token }))
    }

    /// The queue YouTube Music would play: a radio from a song, or a whole playlist.
    pub fn next(&self, video_id: Option<&str>, playlist_id: Option<&str>) -> Result<Value> {
        self.next_part(video_id, playlist_id, None)
    }

    /// The next part of a queue. The queue keeps its first request's song and playlist, with
    /// the token in the address.
    pub fn next_part(
        &self,
        video_id: Option<&str>,
        playlist_id: Option<&str>,
        token: Option<&str>,
    ) -> Result<Value> {
        let mut body = json!({
            "enablePersistentPlaylistPanel": true,
            "isAudioOnly": true,
            "tunerSettingValue": "AUTOMIX_SETTING_NORMAL",
        });
        if let Some(v) = video_id {
            body["videoId"] = json!(v);
        }
        if let Some(p) = playlist_id {
            body["playlistId"] = json!(p);
        }
        let query = token.map_or_else(String::new, |t| {
            let encoded = encode(t);
            format!("&ctoken={encoded}&continuation={encoded}&type=next")
        });
        self.call("next", &query, body)
    }

    /// What YouTube Music would open for a watch address: for some videos, another video.
    pub fn resolve_url(&self, video_id: &str) -> Result<Value> {
        self.call(
            "navigation/resolve_url",
            "",
            json!({ "url": format!("{ORIGIN}/watch?v={video_id}") }),
        )
    }

    pub fn suggestions(&self, input: &str) -> Result<Value> {
        self.call(
            "music/get_search_suggestions",
            "",
            json!({ "input": input }),
        )
    }

    /// Adds a song to the account's liked songs, or takes it out. Safe to repeat.
    pub fn set_liked(&self, video_id: &str, liked: bool) -> Result<Value> {
        let endpoint = if liked {
            "like/like"
        } else {
            "like/removelike"
        };
        self.call(endpoint, "", json!({ "target": { "videoId": video_id } }))
    }

    pub fn accounts(&self) -> Result<Value> {
        self.call("account/accounts_list", "", json!({}))
    }
}

/// Where requests go. Debug builds can be pointed at a stand-in for YouTube Music on this
/// computer with `MELO_TEST_MUSIC=http://127.0.0.1:PORT`, so changes to an account can be
/// tried without one. Release builds always use the real one.
fn base() -> &'static str {
    test_server().unwrap_or(ORIGIN)
}

#[cfg(debug_assertions)]
fn test_server() -> Option<&'static str> {
    static SERVER: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    SERVER
        .get_or_init(|| {
            std::env::var("MELO_TEST_MUSIC").ok().filter(|s| {
                s.strip_prefix("http://127.0.0.1:")
                    .is_some_and(|port| port.parse::<u16>().is_ok())
            })
        })
        .as_deref()
}

#[cfg(not(debug_assertions))]
fn test_server() -> Option<&'static str> {
    None
}

/// Percent-encodes a token for the address.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_config_from_the_page() {
        let page = r#"<script>ytcfg.set({"INNERTUBE_CLIENT_VERSION":"1.20261201.03.00","VISITOR_DATA":"Cgt4eXo%3D","PLAYER_JS_URL":"\/s\/player\/6742b2b9\/player_ias.vflset\/en_US\/base.js","X":""});</script>"#;
        let config = WebConfig::from_page(page);
        assert_eq!(config.version, "1.20261201.03.00");
        assert_eq!(config.visitor_data.as_deref(), Some("Cgt4eXo%3D"));
        assert_eq!(config.player_id.as_deref(), Some("6742b2b9"));
        assert_eq!(
            WebConfig::from_page("consent page").version,
            FALLBACK_VERSION
        );
    }

    #[test]
    fn signs_requests_the_way_the_web_app_does() {
        let auth = Auth {
            cookies: String::new(),
            sapisid: "abc/DEF123".into(),
            auth_user: 0,
            page_id: None,
        };
        // Worked out separately: printf '1700000000 abc/DEF123 https://music.youtube.com' | sha1sum
        assert_eq!(
            auth.authorization(1_700_000_000),
            "SAPISIDHASH 1700000000_2bb813013bbb5ee768dd05c1e3dd320d7347cce4"
        );
    }

    #[test]
    fn cookies_kept_for_all_of_youtube_count_for_music() {
        for domain in [".youtube.com", "youtube.com", "music.youtube.com"] {
            assert!(is_music_cookie(domain), "{domain}");
        }
        for domain in [".google.com", "www.youtube.com", "notyoutube.com", ""] {
            assert!(!is_music_cookie(domain), "{domain}");
        }
    }

    #[test]
    fn a_session_needs_the_sapisid_cookie() {
        let signed_out = vec![("YSC".to_string(), "x".to_string())];
        assert!(Auth::from_cookies(&signed_out).is_none());
        let signed_in = vec![
            ("SAPISID".to_string(), "s1".to_string()),
            ("SID".to_string(), "s2".to_string()),
            ("bad name".to_string(), "x".to_string()),
        ];
        let auth = Auth::from_cookies(&signed_in).unwrap();
        assert_eq!(auth.sapisid, "s1");
        assert_eq!(auth.cookies, "SAPISID=s1; SID=s2; SOCS=CAI");
        assert!(
            !format!("{auth:?}").contains("s1"),
            "cookies stay out of logs"
        );
    }

    #[test]
    fn tokens_are_encoded_for_the_address() {
        assert_eq!(encode("4qmF+sg/a=="), "4qmF%2Bsg%2Fa%3D%3D");
    }

    #[test]
    fn every_filter_has_params() {
        for f in [
            YouTubeSearchFilter::Songs,
            YouTubeSearchFilter::Videos,
            YouTubeSearchFilter::Albums,
            YouTubeSearchFilter::Artists,
            YouTubeSearchFilter::Playlists,
        ] {
            assert!(!filter_params(f).is_empty());
        }
    }
}
