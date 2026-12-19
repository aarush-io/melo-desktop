//! The add-on protocol's JSON, read leniently: unknown fields are ignored and switches may
//! be written as `1`, `true` or `"on"`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A manifest switch however it was written; `None` when absent or unreadable.
pub fn flag(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_f64().map(|n| n != 0.0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            other => other.parse::<f64>().ok().map(|n| n != 0.0),
        },
        _ => None,
    }
}

/// A JSON scalar as a query value: `320` stays `320`; null and lists are dropped.
pub fn scalar(v: Option<&Value>) -> Option<String> {
    let text = match v? {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return None,
    };
    (!text.trim().is_empty()).then_some(text)
}

/// What an add-on says it is and can do.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub resources: Vec<String>,
    pub settings: Vec<Setting>,
    #[serde(rename = "allowDownloads")]
    pub allow_downloads: Option<Value>,
    #[serde(rename = "checkValidLossless")]
    pub check_valid_lossless: Option<Value>,
    #[serde(rename = "bitchordAuth")]
    pub app_attestation: Option<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Setting {
    pub key: String,
    pub default: Option<Value>,
    pub options: Vec<SettingOption>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SettingOption {
    pub value: Option<Value>,
    pub label: Option<Value>,
}

/// One entry of an add-on's quality picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityOption {
    pub value: String,
    pub label: String,
}

pub const QUALITY_KEY: &str = "quality";

impl Manifest {
    pub fn downloads_allowed(&self) -> bool {
        flag(self.allow_downloads.as_ref()).unwrap_or(true)
    }

    pub fn needs_lossless_output(&self) -> bool {
        flag(self.check_valid_lossless.as_ref()).unwrap_or(false)
    }

    pub fn needs_attestation(&self) -> bool {
        flag(self.app_attestation.as_ref()).unwrap_or(false)
    }

    /// Everything starts with a search, so that is the one resource required. Declaring
    /// nothing is silence rather than a claim.
    pub fn is_playable(&self) -> bool {
        self.resources.is_empty()
            || self
                .resources
                .iter()
                .any(|r| r.eq_ignore_ascii_case("search"))
    }

    pub fn display_name(&self) -> &str {
        if self.name.trim().is_empty() {
            &self.id
        } else {
            &self.name
        }
    }

    /// The renditions a `quality` setting offers; empty when there is no real choice.
    pub fn quality_options(&self) -> Vec<QualityOption> {
        let mut out: Vec<QualityOption> = Vec::new();
        let Some(setting) = self.settings.iter().find(|s| s.key == QUALITY_KEY) else {
            return out;
        };
        for option in &setting.options {
            let Some(value) = scalar(option.value.as_ref()) else {
                continue;
            };
            if out.iter().any(|o| o.value == value) {
                continue;
            }
            let label = scalar(option.label.as_ref()).unwrap_or_else(|| value.clone());
            out.push(QualityOption { value, label });
        }
        if out.len() > 1 { out } else { Vec::new() }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SearchAnswer {
    pub tracks: Vec<Track>,
}

/// One row of an add-on's search.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds.
    pub duration: Option<f64>,
    #[serde(rename = "artworkURL")]
    pub artwork_url: Option<String>,
    #[serde(rename = "albumArtworkURL")]
    pub album_artwork_url: Option<String>,
    pub format: String,
    #[serde(rename = "audioQuality")]
    pub audio_quality: String,
    #[serde(rename = "audioMode")]
    pub audio_mode: Option<String>,
    #[serde(rename = "audioModes")]
    pub audio_modes: Vec<String>,
    pub atmos: Option<bool>,
    #[serde(rename = "streamURL")]
    pub stream_url: Option<String>,
}

fn has_any(text: &str, words: &[&str]) -> bool {
    let lower = text.to_lowercase();
    words.iter().any(|w| lower.contains(w))
}

const HI_RES: &[&str] = &[
    "hi-res", "hi_res", "hi res", "hires", "24-bit", "24 bit", "24bit",
];
const LOSSLESS: &[&str] = &[
    "lossless", "flac", "alac", "wav", "aiff", "16-bit", "16 bit", "16bit",
];
const ATMOS: &[&str] = &["atmos", "dolby", "eac3_joc", "eac3-joc", "ec-3", "ec3"];

impl Track {
    pub fn duration_secs(&self) -> Option<u32> {
        self.duration.filter(|d| *d > 0.0).map(|d| d as u32)
    }

    pub fn artwork(&self) -> Option<&str> {
        [&self.artwork_url, &self.album_artwork_url]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .find(|u| !u.trim().is_empty())
    }

    /// A catalogue may publish the immersive mix as a track of its own.
    pub fn is_atmos(&self) -> bool {
        self.atmos == Some(true)
            || has_any(
                &format!(
                    "{} {} {} {}",
                    self.audio_quality,
                    self.audio_mode.as_deref().unwrap_or(""),
                    self.audio_modes.join(" "),
                    self.format
                ),
                ATMOS,
            )
    }

    pub fn is_hi_res(&self) -> bool {
        has_any(&format!("{} {}", self.audio_quality, self.format), HI_RES)
    }

    pub fn is_lossless(&self) -> bool {
        self.is_hi_res() || has_any(&format!("{} {}", self.audio_quality, self.format), LOSSLESS)
    }
}

/// What `/stream/{id}` answers.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Stream {
    pub url: String,
    pub format: String,
    pub quality: String,
    #[serde(rename = "streamQuality")]
    pub stream_quality: String,
    #[serde(rename = "audioQuality")]
    pub audio_quality: String,
    pub codec: Option<String>,
    #[serde(rename = "fileCodec")]
    pub file_codec: Option<String>,
    pub container: Option<String>,
    #[serde(rename = "containerFormat")]
    pub container_format: Option<String>,
    pub manifest: Option<String>,
    #[serde(rename = "mediaType")]
    pub media_type: Option<String>,
    #[serde(rename = "mimeType")]
    pub mime_type: Option<String>,
    pub encrypted: Option<Value>,
    #[serde(rename = "sampleRate")]
    pub sample_rate: Option<f64>,
    #[serde(rename = "bitDepth")]
    pub bit_depth: Option<f64>,
    pub bitrate: Option<f64>,
    pub error: Option<String>,
}

/// What a stream's address points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    File,
    Hls,
    Dash,
}

/// What an answer is, as far as the add-on said.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Format {
    pub lossless: Option<bool>,
    pub bit_depth: Option<u32>,
    pub sample_rate: Option<u32>,
    pub kbps: Option<u32>,
}

impl Format {
    /// Lossless first, then bit depth and sample rate, then bitrate.
    pub fn beats(&self, other: &Format) -> bool {
        if self.lossless != other.lossless {
            return self.lossless == Some(true);
        }
        if self.lossless == Some(true) {
            let depth = self
                .bit_depth
                .unwrap_or(0)
                .cmp(&other.bit_depth.unwrap_or(0));
            if depth.is_ne() {
                return depth.is_gt();
            }
            let rate = self
                .sample_rate
                .unwrap_or(0)
                .cmp(&other.sample_rate.unwrap_or(0));
            if rate.is_ne() {
                return rate.is_gt();
            }
        }
        self.kbps.unwrap_or(0) > other.kbps.unwrap_or(0)
    }

    /// "FLAC 24-bit 96 kHz", for the player.
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        match self.lossless {
            Some(true) => parts.push("Lossless".to_owned()),
            Some(false) => parts.push("Lossy".to_owned()),
            None => {}
        }
        if let Some(b) = self.bit_depth {
            parts.push(format!("{b}-bit"));
        }
        if let Some(r) = self.sample_rate {
            parts.push(format!("{:.1} kHz", f64::from(r) / 1000.0));
        }
        if let Some(k) = self.kbps {
            parts.push(format!("{k} kbps"));
        }
        parts.join(" ")
    }
}

/// The number written before `unit` in `text`, as in "96 kHz" or "24-bit".
fn number_before(text: &str, unit: &str) -> Option<f64> {
    let lower = text.to_lowercase();
    let at = lower.find(unit)?;
    let head = lower[..at].trim_end().trim_end_matches('-').trim_end();
    let start = head
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map_or(0, |i| i + 1);
    head[start..].parse().ok()
}

const LOSSLESS_CODECS: &[&str] = &["flac", "alac", "wav", "pcm", "aiff", "wavpack", "ape"];
const LOSSY_CODECS: &[&str] = &[
    "aac", "mp3", "mp4a", "opus", "vorbis", "ogg", "ac3", "eac3", "ec-3", "heaac", "he-aac",
];

impl Stream {
    pub fn codec(&self) -> Option<String> {
        [&self.codec, &self.file_codec]
            .into_iter()
            .flatten()
            .find(|c| !c.trim().is_empty())
            .map(|c| c.to_lowercase())
    }

    fn quality_text(&self) -> String {
        format!(
            "{} {} {} {}",
            self.quality, self.stream_quality, self.audio_quality, self.format
        )
    }

    /// Melo never plays protected audio.
    pub fn is_encrypted(&self) -> bool {
        match &self.encrypted {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(Value::Number(n)) => n.as_f64() != Some(0.0),
            Some(Value::String(s)) => {
                let s = s.trim();
                !(s.is_empty()
                    || s.eq_ignore_ascii_case("false")
                    || s.eq_ignore_ascii_case("none")
                    || s == "0")
            }
            Some(_) => true,
        }
    }

    pub fn transport(&self) -> Transport {
        let stated = [&self.manifest, &self.media_type]
            .into_iter()
            .flatten()
            .find(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| self.format.clone())
            .to_lowercase();
        match stated.as_str() {
            "hls" | "m3u8" | "application/x-mpegurl" | "application/vnd.apple.mpegurl" => {
                Transport::Hls
            }
            "dash" | "mpd" | "application/dash+xml" => Transport::Dash,
            _ => {
                let path = self.url.split('?').next().unwrap_or("").to_lowercase();
                if path.ends_with(".mpd") {
                    Transport::Dash
                } else if path.ends_with(".m3u8") {
                    Transport::Hls
                } else {
                    Transport::File
                }
            }
        }
    }

    pub fn format_info(&self) -> Format {
        let text = self.quality_text();
        let lower = text.to_lowercase();
        let lossless = match self.codec() {
            Some(c) if LOSSLESS_CODECS.iter().any(|l| c.starts_with(l)) => Some(true),
            Some(c) if LOSSY_CODECS.iter().any(|l| c.starts_with(l)) => Some(false),
            _ if has_any(
                &lower,
                &["lossless", "hi-res", "hires", "hi res", "flac", "alac"],
            ) || number_before(&lower, "bit").is_some() =>
            {
                Some(true)
            }
            _ if has_any(&lower, &["aac", "mp3", "opus", "vorbis", "kbps"]) => Some(false),
            _ => None,
        };
        let sample_rate = self
            .sample_rate
            .filter(|r| *r > 0.0)
            .map(|r| if r < 1000.0 { r * 1000.0 } else { r } as u32)
            .or_else(|| number_before(&lower, "khz").map(|k| (k * 1000.0) as u32));
        let bit_depth = self
            .bit_depth
            .filter(|b| *b > 0.0)
            .map(|b| b as u32)
            .or_else(|| {
                number_before(&lower, "bit")
                    .map(|b| b as u32)
                    .filter(|b| (8..=32).contains(b))
            });
        let kbps = self
            .bitrate
            .filter(|b| *b > 0.0)
            .map(|b| if b > 3000.0 { b / 1000.0 } else { b } as u32)
            .or_else(|| number_before(&lower, "kbps").map(|k| k as u32));
        Format {
            lossless,
            bit_depth,
            sample_rate,
            kbps,
        }
    }

    /// A file extension for the audio, as a hint for the decoder.
    pub fn extension(&self) -> &'static str {
        let codec = self.codec().unwrap_or_default();
        let container = [&self.container, &self.container_format, &self.mime_type]
            .into_iter()
            .flatten()
            .map(|c| c.to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        let path = self.url.split('?').next().unwrap_or("").to_lowercase();
        let hint = format!("{codec} {container} {path} {}", self.format.to_lowercase());
        for (word, ext) in [
            ("flac", "flac"),
            ("alac", "m4a"),
            ("mp4", "m4a"),
            ("m4a", "m4a"),
            ("aac", "m4a"),
            ("wav", "wav"),
            ("aiff", "aiff"),
            ("opus", "opus"),
            ("ogg", "ogg"),
            ("vorbis", "ogg"),
            ("mp3", "mp3"),
            ("mpeg", "mp3"),
        ] {
            if hint.contains(word) {
                return ext;
            }
        }
        "audio"
    }
}
