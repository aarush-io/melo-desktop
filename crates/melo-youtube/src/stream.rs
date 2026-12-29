//! Finding a song's audio stream.
//!
//! This is the part of Melo that breaks when YouTube changes something, so all of it lives
//! here. Melo asks YouTube's player API for the song the way YouTube's own apps for some
//! devices do. Those apps get plain stream addresses, with no scrambled signature to undo
//! and no web player to run, and Melo downloads the audio and plays it in its own engine.
//! YouTube's player never plays anything, so there are no ads.
//!
//! When playback stops working, the usual fixes are, in order:
//! 1. a client's `version` (and the matching `user_agent`) went too old: copy the current
//!    one from the app's store page or from another open-source client;
//! 2. a client stopped returning plain stream addresses: move it down [`CLIENTS`] or
//!    drop it, and add one that still does;
//! 3. the response changed shape: [`parse_player`] is the only place that reads it.
//!
//! Songs those clients refuse, such as age-restricted ones for a signed-in account, are
//! asked for again as YouTube's TV app, [`TV`], whose stream addresses are scrambled and are
//! undone with YouTube's own player script (see `cipher.rs`). When that breaks, the usual
//! fixes are another TV `version` (yt-dlp's client list tracks which ones work; newer isn't
//! always better, see [`TV`]) or a newer solver in `js/`.

use serde_json::{Value, json};

use crate::http::Http;
use crate::{Error, Result};

const PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";
const WWW: &str = "https://www.youtube.com";

/// A signed-in session, for clients that take one.
pub(crate) struct Session<'a> {
    pub auth: &'a crate::Auth,
    pub now_secs: u64,
}

impl Session<'_> {
    fn headers(&self) -> Vec<(&'static str, String)> {
        let mut headers = vec![
            ("Cookie", self.auth.cookies.clone()),
            (
                "Authorization",
                self.auth.authorization_for(WWW, self.now_secs),
            ),
            ("X-Goog-AuthUser", self.auth.auth_user.to_string()),
        ];
        if let Some(page_id) = &self.auth.page_id {
            headers.push(("X-Goog-PageId", page_id.clone()));
        }
        headers
    }
}

/// One of YouTube's own apps, as Melo presents itself when asking for a stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Client {
    pub name: &'static str,
    /// The number YouTube uses for `name` in the `X-YouTube-Client-Name` header.
    pub id: &'static str,
    pub version: &'static str,
    pub user_agent: &'static str,
    pub os_name: Option<&'static str>,
    pub os_version: Option<&'static str>,
    pub device_make: Option<&'static str>,
    pub device_model: Option<&'static str>,
    pub android_sdk: Option<u32>,
}

/// Tried in order until one gives a stream that downloads.
pub const CLIENTS: &[Client] = &[
    Client {
        name: "VISIONOS",
        id: "101",
        version: "0.1",
        user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        os_name: Some("visionOS"),
        os_version: Some("1.3.21O771"),
        device_make: Some("Apple"),
        device_model: Some("RealityDevice14,1"),
        android_sdk: None,
    },
    Client {
        name: "ANDROID_VR",
        id: "28",
        version: "1.65.10",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        os_name: Some("Android"),
        os_version: Some("12L"),
        device_make: Some("Oculus"),
        device_model: Some("Quest 3"),
        android_sdk: Some(32),
    },
    Client {
        name: "IOS",
        id: "5",
        version: "21.26.4",
        user_agent: "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        os_name: Some("iPhone"),
        os_version: Some("18.3.2.22D82"),
        device_make: Some("Apple"),
        device_model: Some("iPhone16,2"),
        android_sdk: None,
    },
];

/// YouTube's app for TVs. It answers for songs the other clients refuse (made-for-kids songs
/// for everyone, age-restricted ones for a signed-in adult), and takes a signed-in session,
/// but its addresses have to be unscrambled with the player script.
///
/// This is an old version of the app on purpose. In December 2026 YouTube began answering
/// version 7 with YouTube's own streaming protocol (SABR) only: it lists the audio streams
/// but gives no address for any of them. Version 5 can't speak that protocol, so it still
/// gets an address for each.
pub const TV: Client = Client {
    name: "TVHTML5",
    id: "7",
    version: "5.20260707",
    user_agent: "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
    os_name: None,
    os_version: None,
    device_make: None,
    device_model: None,
    android_sdk: None,
};

/// A scrambled signature that has to be undone before the address works.
#[derive(Debug, Clone, PartialEq)]
pub struct Scrambled {
    /// The scrambled signature.
    pub s: String,
    /// The name of the query parameter the undone signature goes in.
    pub sp: String,
}

/// An audio-only stream YouTube offered.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioFormat {
    pub itag: u32,
    pub url: String,
    pub mime_type: String,
    pub bitrate: u64,
    pub content_length: Option<u64>,
    /// A version with its dynamic range squashed, which nobody wants for music.
    pub drc: bool,
    /// False for a dubbed or described extra language track.
    pub default_track: bool,
    /// Set when `url` only works once a scrambled signature is undone and added to it.
    pub scrambled: Option<Scrambled>,
}

impl AudioFormat {
    /// Opus in WebM (YouTube's best streams, from about 50 to 256 kbps) or plain (LC) AAC in
    /// MP4, both of which Melo's engine decodes. HE-AAC (`mp4a.40.5`, as in the 48 kbps AAC
    /// stream) needs a decoder the engine doesn't have.
    pub fn is_playable(&self) -> bool {
        self.is_opus()
            || (self.mime_type.starts_with("audio/mp4") && self.mime_type.contains("mp4a.40.2"))
    }

    pub fn is_opus(&self) -> bool {
        self.mime_type.starts_with("audio/webm") && self.mime_type.contains("opus")
    }

    /// The file extension the stream is saved with.
    pub fn extension(&self) -> &'static str {
        if self.mime_type.starts_with("audio/webm") {
            "webm"
        } else {
            "m4a"
        }
    }
}

/// What the player API said about a song.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerInfo {
    pub formats: Vec<AudioFormat>,
    /// How much louder than YouTube's reference level the song is, in dB.
    pub loudness_db: Option<f32>,
    pub duration_ms: Option<u64>,
    /// Every audio stream the reply listed, usable or not, such as "251 audio/webm (no
    /// address)", for the log when none can be played.
    pub offered: Vec<String>,
    /// The reply only offers YouTube's own streaming protocol (SABR) for some streams.
    pub sabr: bool,
    /// YouTube wants an ad shown before the song, and keeps the stream addresses shut for the
    /// first few seconds: see `download::wait_until_open`.
    pub opens_late: bool,
}

impl PlayerInfo {
    /// The error for a reply with no stream Melo can play, saying why in the log's terms.
    pub fn no_stream(&self, client: &str) -> Error {
        if self.offered.is_empty() {
            if self.sabr {
                return Error::NoStream(format!(
                    "{client} only offered YouTube's own streaming protocol, which Melo can't read yet"
                ));
            }
            return Error::NoStream(format!("{client} offered no audio at all"));
        }
        Error::NoStream(format!(
            "{client} offered no audio Melo can play (it offered {})",
            self.offered.join(", ")
        ))
    }
}

/// How good a stream to pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// Data saver: the smallest stream, usually Opus at about 50 kbps (itag 249).
    Low,
    /// About 128 kbps: AAC (itag 140), or the closest stream to it.
    Normal,
    /// The best YouTube offers this account: Opus at about 160 kbps (itag 251), or 256 kbps
    /// Opus or AAC with Premium (itags 774 and 141).
    High,
}

/// Asks the player API about `video_id` as `client`.
pub(crate) fn fetch_player(
    http: &Http,
    client: &Client,
    video_id: &str,
    visitor_data: Option<&str>,
) -> Result<PlayerInfo> {
    fetch_player_as(http, client, video_id, visitor_data, None, None)
}

/// Asks the player API about `video_id` as `client`, naming the player script's signature
/// timestamp `sts` and signing in with `session` when given.
pub(crate) fn fetch_player_as(
    http: &Http,
    client: &Client,
    video_id: &str,
    visitor_data: Option<&str>,
    sts: Option<u32>,
    session: Option<&Session<'_>>,
) -> Result<PlayerInfo> {
    let mut c = json!({
        "clientName": client.name,
        "clientVersion": client.version,
        "hl": "en",
        "gl": "US",
        "timeZone": "UTC",
        "utcOffsetMinutes": 0,
    });
    let fields = [
        ("osName", client.os_name),
        ("osVersion", client.os_version),
        ("deviceMake", client.device_make),
        ("deviceModel", client.device_model),
        ("visitorData", visitor_data),
    ];
    for (key, value) in fields {
        if let Some(v) = value {
            c[key] = json!(v);
        }
    }
    if let Some(sdk) = client.android_sdk {
        c["androidSdkVersion"] = json!(sdk);
    }
    let mut body = json!({
        "context": { "client": c },
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    if let Some(sts) = sts {
        body["playbackContext"] = json!({
            "contentPlaybackContext": {
                "html5Preference": "HTML5_PREF_WANTS",
                "signatureTimestamp": sts,
            }
        });
    }
    let mut headers = vec![
        ("User-Agent", client.user_agent),
        ("X-YouTube-Client-Name", client.id),
        ("X-YouTube-Client-Version", client.version),
        ("Origin", WWW),
        ("X-Origin", WWW),
    ];
    if let Some(v) = visitor_data {
        headers.push(("X-Goog-Visitor-Id", v));
    }
    let signed;
    match session {
        Some(session) => {
            signed = session.headers();
            for (k, v) in &signed {
                headers.push((k, v.as_str()));
            }
        }
        None => headers.push(("Cookie", crate::music::CONSENT_COOKIE)),
    }
    let root = http.post_json(PLAYER_URL, &headers, &body)?;
    parse_player(&root)
}

/// Reads a player API response.
pub fn parse_player(root: &Value) -> Result<PlayerInfo> {
    let status = &root["playabilityStatus"];
    let state = status["status"].as_str().unwrap_or("MISSING");
    if state != "OK" {
        let reason = status["reason"]
            .as_str()
            .or_else(|| status["messages"][0].as_str())
            .unwrap_or(state);
        if reason.contains("not a bot") {
            return Err(Error::BotCheck);
        }
        return Err(Error::Unplayable(reason.to_string()));
    }
    let streaming = &root["streamingData"];
    let formats = streaming["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_format)
        .collect();
    let loudness_db = root["playerConfig"]["audioConfig"]["loudnessDb"]
        .as_f64()
        .map(|v| v as f32);
    let duration_ms = root["videoDetails"]["lengthSeconds"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .map(|s| s * 1000);
    let offered = streaming["adaptiveFormats"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(streaming["formats"].as_array().into_iter().flatten())
        .filter_map(describe_format)
        .collect();
    Ok(PlayerInfo {
        formats,
        loudness_db,
        duration_ms,
        offered,
        sabr: streaming["serverAbrStreamingUrl"].is_string(),
        opens_late: ad_first(root),
    })
}

/// Whether the reply puts an ad before the song.
fn ad_first(root: &Value) -> bool {
    root["adPlacements"].as_array().is_some_and(|ads| {
        ads.iter().any(|ad| {
            ad["adPlacementRenderer"]["config"]["adPlacementConfig"]["kind"]
                == "AD_PLACEMENT_KIND_START"
        })
    })
}

/// One audio stream of a reply in a few words, for the log.
fn describe_format(f: &Value) -> Option<String> {
    let mime_type = f["mimeType"].as_str()?;
    if !mime_type.starts_with("audio/") && !mime_type.contains("mp4a") {
        return None;
    }
    let mime = mime_type.split(';').next().unwrap_or(mime_type);
    let address = if f["url"].is_string() {
        ""
    } else if f["signatureCipher"].is_string() || f["cipher"].is_string() {
        " (scrambled)"
    } else {
        " (no address)"
    };
    let itag = f["itag"].as_u64().unwrap_or(0);
    Some(format!("{itag} {mime}{address}"))
}

fn parse_format(f: &Value) -> Option<AudioFormat> {
    let mime_type = f["mimeType"].as_str()?;
    if !mime_type.starts_with("audio/") {
        return None;
    }
    read_format(f, mime_type)
}

fn read_format(f: &Value, mime_type: &str) -> Option<AudioFormat> {
    // A `signatureCipher` instead of a `url` means a scrambled address, which only works
    // once the signature in it is undone with the player script.
    let (url, scrambled) = match f["url"].as_str() {
        Some(url) => (url.to_string(), None),
        None => {
            let cipher = f["signatureCipher"]
                .as_str()
                .or_else(|| f["cipher"].as_str())?;
            let field = |name: &str| {
                cipher
                    .split('&')
                    .filter_map(|pair| pair.split_once('='))
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| decode(v))
            };
            let scrambled = Scrambled {
                s: field("s")?,
                sp: field("sp").unwrap_or_else(|| "signature".into()),
            };
            (field("url")?, Some(scrambled))
        }
    };
    Some(AudioFormat {
        itag: f["itag"].as_u64()? as u32,
        url,
        mime_type: mime_type.to_string(),
        bitrate: f["bitrate"].as_u64().unwrap_or(0),
        content_length: number(&f["contentLength"]),
        drc: f["isDrc"].as_bool().unwrap_or(false),
        default_track: f["audioTrack"]["audioIsDefault"].as_bool().unwrap_or(true),
        scrambled,
    })
}

/// What a stream address needs solved before it works: its `n` number, and the signature
/// when it is scrambled.
pub(crate) fn challenges(format: &AudioFormat) -> (Option<String>, Option<String>) {
    (
        query_value(&format.url, "n"),
        format.scrambled.as_ref().map(|s| s.s.clone()),
    )
}

/// The address with the solved `n` in place and the undone signature added.
pub(crate) fn unscrambled_url(
    format: &AudioFormat,
    n: Option<&str>,
    sig: Option<&str>,
) -> Result<String> {
    let mut url = format.url.clone();
    if let Some(n) = n {
        url = with_query_value(&url, "n", n);
    }
    if let Some(scrambled) = &format.scrambled {
        let sig = sig.ok_or_else(|| Error::Parse("the signature was not undone".into()))?;
        url = with_query_value(&url, &scrambled.sp, sig);
    }
    Ok(url)
}

/// The decoded value of `key` in `url`'s query.
fn query_value(url: &str, key: &str) -> Option<String> {
    let (_, query) = url.split_once('?')?;
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| decode(v))
}

/// `url` with `key` set to `value`, replacing it if it is already there.
fn with_query_value(url: &str, key: &str, value: &str) -> String {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let mut pairs: Vec<String> = query
        .split('&')
        .filter(|pair| !pair.is_empty() && pair.split('=').next() != Some(key))
        .map(str::to_string)
        .collect();
    pairs.push(format!("{key}={}", encode(value)));
    format!("{base}?{}", pairs.join("&"))
}

/// Undoes form encoding: `%XX` and `+` for a space.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 3;
                        continue;
                    }
                    None => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// YouTube sends large numbers as strings.
fn number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_str()?.parse().ok())
}

/// Picks the stream to play from what YouTube offered.
pub fn choose(formats: &[AudioFormat], quality: Quality) -> Option<&AudioFormat> {
    let mut usable: Vec<&AudioFormat> = formats
        .iter()
        .filter(|f| f.is_playable() && !f.drc)
        .collect();
    if usable.iter().any(|f| f.default_track) {
        usable.retain(|f| f.default_track);
    }
    match quality {
        Quality::High => usable.into_iter().max_by_key(|f| f.bitrate),
        Quality::Low => usable.into_iter().min_by_key(|f| f.bitrate),
        Quality::Normal => usable.iter().find(|f| f.itag == 140).copied().or_else(|| {
            usable
                .into_iter()
                .min_by_key(|f| f.bitrate.abs_diff(128_000))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(itag: u32, mime: &str, bitrate: u64) -> Value {
        json!({
            "itag": itag,
            "url": format!("https://example.invalid/videoplayback?itag={itag}"),
            "mimeType": mime,
            "bitrate": bitrate,
            "contentLength": "4000000",
        })
    }

    fn response(formats: Vec<Value>) -> Value {
        json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "adaptiveFormats": formats },
            "playerConfig": { "audioConfig": { "loudnessDb": 3.5 } },
            "videoDetails": { "lengthSeconds": "221" },
        })
    }

    #[test]
    fn reads_audio_formats_and_skips_video() {
        let mut ciphered = format(251, "audio/webm; codecs=\"opus\"", 140_000);
        ciphered.as_object_mut().unwrap().remove("url");
        ciphered["signatureCipher"] = json!("s=abc&url=x");
        let info = parse_player(&response(vec![
            format(137, "video/mp4; codecs=\"avc1.640028\"", 4_000_000),
            format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000),
            ciphered,
        ]))
        .unwrap();
        assert_eq!(info.formats.len(), 2);
        assert_eq!(info.formats[0].itag, 140);
        assert_eq!(info.formats[0].scrambled, None);
        let scrambled = info.formats[1].scrambled.as_ref().unwrap();
        assert_eq!(scrambled.s, "abc");
        assert_eq!(scrambled.sp, "signature");
        assert_eq!(info.formats[1].url, "x");
        assert_eq!(info.formats[0].content_length, Some(4_000_000));
        assert_eq!(info.loudness_db, Some(3.5));
        assert_eq!(info.duration_ms, Some(221_000));
    }

    #[test]
    fn refusals_carry_youtubes_reason() {
        let root = json!({
            "playabilityStatus": {
                "status": "LOGIN_REQUIRED",
                "reason": "Sign in to confirm you're not a bot",
            }
        });
        assert!(matches!(parse_player(&root), Err(Error::BotCheck)));
        let root = json!({
            "playabilityStatus": { "status": "ERROR", "reason": "This video is unavailable" }
        });
        match parse_player(&root) {
            Err(Error::Unplayable(reason)) => assert_eq!(reason, "This video is unavailable"),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn quality_skips_he_aac_and_takes_the_best_stream() {
        let info = parse_player(&response(vec![
            format(139, "audio/mp4; codecs=\"mp4a.40.5\"", 49_000),
            format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000),
            format(141, "audio/mp4; codecs=\"mp4a.40.2\"", 260_000),
            format(251, "audio/webm; codecs=\"opus\"", 150_000),
        ]))
        .unwrap();
        let pick = |q| choose(&info.formats, q).map(|f| f.itag);
        assert_eq!(pick(Quality::High), Some(141));
        assert_eq!(pick(Quality::Normal), Some(140));
        // 139 is HE-AAC, which the engine can't decode, so Low takes the smallest plain AAC.
        assert_eq!(pick(Quality::Low), Some(140));
    }

    #[test]
    fn opus_streams_are_used_for_the_best_and_the_smallest() {
        let info = parse_player(&response(vec![
            format(139, "audio/mp4; codecs=\"mp4a.40.5\"", 49_000),
            format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000),
            format(249, "audio/webm; codecs=\"opus\"", 55_000),
            format(250, "audio/webm; codecs=\"opus\"", 72_000),
            format(251, "audio/webm; codecs=\"opus\"", 141_000),
        ]))
        .unwrap();
        let pick = |q| choose(&info.formats, q).map(|f| (f.itag, f.extension()));
        assert_eq!(pick(Quality::High), Some((251, "webm")));
        assert_eq!(pick(Quality::Normal), Some((140, "m4a")));
        assert_eq!(pick(Quality::Low), Some((249, "webm")));
    }

    #[test]
    fn dynamic_range_compressed_and_dubbed_tracks_lose() {
        let mut drc = format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 200_000);
        drc["isDrc"] = json!(true);
        let mut dub = format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 190_000);
        dub["audioTrack"] = json!({ "audioIsDefault": false });
        let mut original = format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000);
        original["audioTrack"] = json!({ "audioIsDefault": true });
        let info = parse_player(&response(vec![drc, dub, original])).unwrap();
        let chosen = choose(&info.formats, Quality::High).unwrap();
        assert_eq!(chosen.bitrate, 130_000);
    }

    #[test]
    fn scrambled_addresses_are_put_back_together() {
        let mut f = format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000);
        f.as_object_mut().unwrap().remove("url");
        f["signatureCipher"] = json!(
            "s=AB%3DCD%2B&sp=sig&url=https%3A%2F%2Fr1.googlevideo.com%2Fvideoplayback%3Fitag%3D140%26n%3DnN_1%26lsig%3Dx"
        );
        let info = parse_player(&response(vec![f])).unwrap();
        let format = &info.formats[0];
        assert_eq!(
            challenges(format),
            (Some("nN_1".into()), Some("AB=CD+".into()))
        );
        let url = unscrambled_url(format, Some("solved-n"), Some("s/ig=")).unwrap();
        assert_eq!(
            url,
            "https://r1.googlevideo.com/videoplayback?itag=140&lsig=x&n=solved-n&sig=s%2Fig%3D"
        );
        assert!(unscrambled_url(format, Some("n"), None).is_err());
    }

    /// The two shapes the TV app's reply came in for the same song on 29 December 2026.
    #[test]
    fn the_tv_app_needs_addresses_not_just_a_list_of_streams() {
        let listed = |address: bool| {
            let mut formats = vec![
                format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000),
                format(251, "audio/webm; codecs=\"opus\"", 141_000),
            ];
            for f in &mut formats {
                f.as_object_mut().unwrap().remove("url");
                if address {
                    f["signatureCipher"] = json!(
                        "s=abc&sp=sig&url=https%3A%2F%2Fr1.googlevideo.com%2Fvideoplayback%3Fn%3Dx"
                    );
                }
            }
            response(formats)
        };

        // Version 5: every stream has a scrambled address.
        let info = parse_player(&listed(true)).unwrap();
        let chosen = choose(&info.formats, Quality::High).unwrap();
        assert_eq!(chosen.itag, 251);
        assert_eq!(challenges(chosen), (Some("x".into()), Some("abc".into())));

        // Version 7: the same streams with no address, and only SABR to fetch them with.
        let mut root = listed(false);
        root["streamingData"]["serverAbrStreamingUrl"] = json!("https://example.invalid/sabr");
        let info = parse_player(&root).unwrap();
        assert!(info.sabr);
        assert!(choose(&info.formats, Quality::High).is_none());

        // So a routine version bump doesn't bring the second shape back.
        assert!(
            TV.version.starts_with("5."),
            "check that TV version {} still gets stream addresses",
            TV.version
        );
    }

    #[test]
    fn an_ad_before_the_song_means_its_address_opens_late() {
        let with_ad = |kind: &str| {
            let mut root = response(vec![]);
            root["adPlacements"] = json!([{
                "adPlacementRenderer": {
                    "config": { "adPlacementConfig": { "kind": kind } },
                    "renderer": { "instreamVideoAdRenderer": { "skipOffsetMilliseconds": 5000 } },
                }
            }]);
            parse_player(&root).unwrap().opens_late
        };
        assert!(with_ad("AD_PLACEMENT_KIND_START"));
        assert!(!with_ad("AD_PLACEMENT_KIND_END"));
        assert!(!parse_player(&response(vec![])).unwrap().opens_late);
    }

    #[test]
    fn decoding_leaves_broken_escapes_alone() {
        assert_eq!(decode("a%2"), "a%2");
        assert_eq!(decode("a%zz+b"), "a%zz b");
        assert_eq!(decode("%E2%9C%93"), "\u{2713}");
    }

    #[test]
    fn nothing_playable_means_no_choice() {
        let info = parse_player(&response(vec![
            format(139, "audio/mp4; codecs=\"mp4a.40.5\"", 49_000),
            format(171, "audio/webm; codecs=\"vorbis\"", 128_000),
        ]))
        .unwrap();
        assert_eq!(choose(&info.formats, Quality::High), None);
    }

    #[test]
    fn a_reply_without_aac_says_what_it_offered() {
        let mut bare = format(251, "audio/webm; codecs=\"opus\"", 140_000);
        bare.as_object_mut().unwrap().remove("url");
        let mut root = response(vec![bare]);
        root["streamingData"]["serverAbrStreamingUrl"] = json!("https://example.invalid/sabr");
        let info = parse_player(&root).unwrap();
        assert!(info.sabr);
        assert!(choose(&info.formats, Quality::High).is_none());
        assert_eq!(
            info.no_stream("TVHTML5").to_string(),
            "YouTube didn't offer a stream Melo can play (TVHTML5 offered no audio Melo can \
             play (it offered 251 audio/webm (no address)))"
        );

        let empty = parse_player(&json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "serverAbrStreamingUrl": "https://example.invalid/sabr" },
        }))
        .unwrap();
        assert!(
            empty
                .no_stream("TVHTML5")
                .to_string()
                .contains("own streaming protocol")
        );
    }
}
