//! Finding a song's audio stream.
//!
//! This is the part of Melo that breaks when YouTube changes something, so all of it lives
//! here. Melo asks YouTube's player API for the song the way YouTube's own apps for some
//! devices do. Those apps get plain stream addresses, with no scrambled signature to undo
//! and no web player to run, and Melo downloads the audio and plays it in its own engine.
//! Nothing of YouTube's player runs, so there are no ads.
//!
//! When playback stops working, the usual fixes are, in order:
//! 1. a client's `version` (and the matching `user_agent`) went too old: copy the current
//!    one from the app's store page or from another open-source client;
//! 2. a client stopped returning plain stream addresses: move it down [`CLIENTS`] or
//!    drop it, and add one that still does;
//! 3. the response changed shape: [`parse_player`] is the only place that reads it.

use serde_json::{Value, json};

use crate::http::Http;
use crate::{Error, Result};

const PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player?prettyPrint=false";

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
}

impl AudioFormat {
    /// AAC in MP4, which Melo's engine decodes. YouTube's Opus streams need an Opus decoder
    /// the engine doesn't have yet.
    pub fn is_playable(&self) -> bool {
        self.mime_type.starts_with("audio/mp4") && self.mime_type.contains("mp4a")
    }
}

/// What the player API said about a song.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerInfo {
    pub formats: Vec<AudioFormat>,
    /// How much louder than YouTube's reference level the song is, in dB.
    pub loudness_db: Option<f32>,
    pub duration_ms: Option<u64>,
}

/// How good a stream to pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// About 48 kbps.
    Low,
    /// About 128 kbps.
    Normal,
    /// The best YouTube offers this account; 128 kbps without Premium.
    High,
}

/// Asks the player API about `video_id` as `client`.
pub(crate) fn fetch_player(
    http: &Http,
    client: &Client,
    video_id: &str,
    visitor_data: Option<&str>,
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
    let body = json!({
        "context": { "client": c },
        "videoId": video_id,
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    let mut headers = vec![
        ("User-Agent", client.user_agent),
        ("X-YouTube-Client-Name", client.id),
        ("X-YouTube-Client-Version", client.version),
        ("Origin", "https://www.youtube.com"),
    ];
    if let Some(v) = visitor_data {
        headers.push(("X-Goog-Visitor-Id", v));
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
    Ok(PlayerInfo {
        formats,
        loudness_db,
        duration_ms,
    })
}

fn parse_format(f: &Value) -> Option<AudioFormat> {
    let mime_type = f["mimeType"].as_str()?;
    if !mime_type.starts_with("audio/") {
        return None;
    }
    // A `signatureCipher` instead of a `url` means a scrambled address that only YouTube's
    // web player can undo; Melo leaves those alone.
    let url = f["url"].as_str()?;
    Some(AudioFormat {
        itag: f["itag"].as_u64()? as u32,
        url: url.to_string(),
        mime_type: mime_type.to_string(),
        bitrate: f["bitrate"].as_u64().unwrap_or(0),
        content_length: number(&f["contentLength"]),
        drc: f["isDrc"].as_bool().unwrap_or(false),
        default_track: f["audioTrack"]["audioIsDefault"].as_bool().unwrap_or(true),
    })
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
    fn reads_audio_formats_and_skips_video_and_scrambled_ones() {
        let mut ciphered = format(251, "audio/webm; codecs=\"opus\"", 140_000);
        ciphered.as_object_mut().unwrap().remove("url");
        ciphered["signatureCipher"] = json!("s=abc&url=x");
        let info = parse_player(&response(vec![
            format(137, "video/mp4; codecs=\"avc1.640028\"", 4_000_000),
            format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000),
            ciphered,
        ]))
        .unwrap();
        assert_eq!(info.formats.len(), 1);
        assert_eq!(info.formats[0].itag, 140);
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
    fn quality_picks_from_the_aac_streams_only() {
        let info = parse_player(&response(vec![
            format(139, "audio/mp4; codecs=\"mp4a.40.5\"", 49_000),
            format(140, "audio/mp4; codecs=\"mp4a.40.2\"", 130_000),
            format(141, "audio/mp4; codecs=\"mp4a.40.2\"", 260_000),
            format(251, "audio/webm; codecs=\"opus\"", 300_000),
        ]))
        .unwrap();
        let pick = |q| choose(&info.formats, q).map(|f| f.itag);
        assert_eq!(pick(Quality::High), Some(141));
        assert_eq!(pick(Quality::Normal), Some(140));
        assert_eq!(pick(Quality::Low), Some(139));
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
    fn nothing_playable_means_no_choice() {
        let info = parse_player(&response(vec![format(
            251,
            "audio/webm; codecs=\"opus\"",
            140_000,
        )]))
        .unwrap();
        assert_eq!(choose(&info.formats, Quality::High), None);
    }
}
