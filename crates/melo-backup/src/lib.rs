//! Backups in the format Melo for Android reads and writes.
//!
//! A backup is one JSON file. Melo for Android checks its `format`, then reads `settings`,
//! `pins` and `localPlaylists`, and takes the other sections when they are there. Melo
//! Desktop writes the settings both apps share in Android's names, the equalizer in
//! Android's shape, and all of its own settings under `desktop`, which Android leaves alone.
//!
//! Sections the desktop app has no use for, such as pins, playlists and listening history,
//! are kept from the last backup restored here and written back unchanged, so a backup can
//! go from a phone to this computer and back without losing anything. A setting is only
//! written over when it was changed here.

use melo_models::{Settings, StreamQuality, Theme};
use serde_json::{Map, Value, json};

/// The name Melo for Android checks before it restores a file.
pub const FORMAT: &str = "spotifeur-backup";
/// The version of the format Melo for Android writes now.
pub const VERSION: u32 = 2;

type Object = Map<String, Value>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Not JSON, or not an object.
    NotJson,
    /// JSON, but not a Melo backup.
    NotMelo,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::NotJson => "This file isn't a Melo backup: it can't be read.",
            Error::NotMelo => "This file isn't a Melo backup.",
        })
    }
}

impl std::error::Error for Error {}

/// What restoring a backup gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Restored {
    pub settings: Settings,
    /// Every section but the desktop's own, to keep and write back in the next backup.
    pub kept: Object,
}

/// Writes a backup of `settings`, with the sections `kept` from the last one restored.
pub fn export(settings: &Settings, kept: Option<&Object>) -> String {
    let mut root = kept.cloned().unwrap_or_default();
    root.insert("format".into(), FORMAT.into());
    root.insert("version".into(), VERSION.into());

    let kept_settings = object(root.get("settings"));
    root.insert(
        "settings".into(),
        Value::Object(overlay(
            &kept_settings,
            settings,
            android_settings,
            apply_android_settings,
        )),
    );
    let kept_eq = object(root.get("equalizer"));
    root.insert(
        "equalizer".into(),
        Value::Object(overlay(
            &kept_eq,
            settings,
            android_equalizer,
            apply_android_equalizer,
        )),
    );
    // Android needs these to restore, even when empty.
    for list in ["pins", "localPlaylists", "searchHistory"] {
        root.entry(list).or_insert_with(|| Value::Array(Vec::new()));
    }
    let desktop = serde_json::to_value(settings).unwrap_or(Value::Null);
    root.insert("desktop".into(), json!({ "settings": desktop }));
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default()
}

/// Reads a backup made by either app. Nothing changes until the caller uses the result.
/// This computer's choices about the live listener count and the update channel stay as
/// they are: a beta place belongs to one computer.
pub fn restore(content: &str, current: &Settings) -> Result<Restored, Error> {
    let Ok(Value::Object(mut root)) = serde_json::from_str::<Value>(content) else {
        return Err(Error::NotJson);
    };
    if root.get("format").and_then(Value::as_str) != Some(FORMAT)
        || !root.get("settings").is_some_and(Value::is_object)
    {
        return Err(Error::NotMelo);
    }
    let desktop = root.remove("desktop");
    let mut settings = desktop
        .as_ref()
        .and_then(|d| d.get("settings"))
        .and_then(|s| serde_json::from_value::<Settings>(s.clone()).ok())
        .unwrap_or_else(|| current.clone());
    apply_android_settings(&object(root.get("settings")), &mut settings);
    apply_android_equalizer(&object(root.get("equalizer")), &mut settings);
    settings.live_count = current.live_count;
    settings.update_channel = current.update_channel;
    root.remove("format");
    root.remove("version");
    Ok(Restored {
        settings,
        kept: root,
    })
}

fn object(v: Option<&Value>) -> Object {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The kept section with this computer's values written over it, but only for the keys
/// whose meaning here differs from what is kept. A phone's "lossless" stays "lossless" when
/// this computer's quality is still the one it was read as.
fn overlay(
    kept: &Object,
    settings: &Settings,
    view: fn(&Settings) -> Object,
    apply: fn(&Object, &mut Settings),
) -> Object {
    let mine = view(settings);
    let mut as_kept = settings.clone();
    apply(kept, &mut as_kept);
    let theirs = view(&as_kept);
    // A key the phone didn't write holds its default, which matches this app's.
    let defaults = view(&Settings::default());
    let mut out = kept.clone();
    for (key, value) in mine {
        let differs = if kept.contains_key(&key) {
            theirs.get(&key) != Some(&value)
        } else {
            kept.is_empty() || defaults.get(&key) != Some(&value)
        };
        if differs {
            out.insert(key, value);
        }
    }
    out
}

// Settings both apps have, in Android's names.

fn android_settings(s: &Settings) -> Object {
    let theme = match s.theme {
        Theme::System => "system",
        Theme::Light => "light",
        Theme::Dark | Theme::Black => "dark",
    };
    let quality = match s.stream_quality {
        StreamQuality::Low => "low",
        StreamQuality::Normal => "normal",
        StreamQuality::High => "high",
    };
    let mut m = Object::new();
    m.insert("themeMode".into(), theme.into());
    m.insert(
        "language".into(),
        s.language.clone().unwrap_or_else(|| "system".into()).into(),
    );
    m.insert("streamingQualityWifi".into(), quality.into());
    m.insert("audioNormalization".into(), s.normalize_volume.into());
    m.insert("crossfadeSeconds".into(), s.crossfade_secs.into());
    m.insert("offlineMode".into(), s.offline_mode.into());
    m.insert("discordRpcEnabled".into(), s.discord_presence.into());
    m.insert("scrobbleNowPlaying".into(), s.scrobble_now_playing.into());
    m.insert(
        "scrobblePrimaryArtistOnly".into(),
        s.scrobble_primary_artist_only.into(),
    );
    m.insert("directSourceStream".into(), s.direct_source_stream.into());
    m.insert(
        "addonLengthToleranceSec".into(),
        s.addon_tolerance_secs.into(),
    );
    m
}

fn apply_android_settings(a: &Object, s: &mut Settings) {
    let flag = |key: &str| a.get(key).and_then(Value::as_bool);
    if let Some(theme) = a.get("themeMode").and_then(Value::as_str) {
        s.theme = match theme {
            "system" => Theme::System,
            "light" => Theme::Light,
            // Android's "vibrant" is dark with a tint.
            "dark" | "vibrant" if s.theme != Theme::Black => Theme::Dark,
            _ => s.theme,
        };
    }
    if let Some(language) = a.get("language").and_then(Value::as_str) {
        s.language = (language != "system" && !language.is_empty()).then(|| language.to_owned());
    }
    if let Some(quality) = a.get("streamingQualityWifi").and_then(Value::as_str) {
        s.stream_quality = match quality {
            "low" => StreamQuality::Low,
            "normal" => StreamQuality::Normal,
            // Lossless isn't on YouTube; High is the best there is here.
            _ => StreamQuality::High,
        };
    }
    if let Some(on) = flag("audioNormalization") {
        s.normalize_volume = on;
    }
    if let Some(secs) = a.get("crossfadeSeconds").and_then(Value::as_u64) {
        s.crossfade_secs = secs.min(12) as u8;
    }
    if let Some(on) = flag("offlineMode") {
        s.offline_mode = on;
    }
    if let Some(on) = flag("discordRpcEnabled") {
        s.discord_presence = on;
    }
    if let Some(on) = flag("scrobbleNowPlaying") {
        s.scrobble_now_playing = on;
    }
    if let Some(on) = flag("scrobblePrimaryArtistOnly") {
        s.scrobble_primary_artist_only = on;
    }
    if let Some(on) = flag("directSourceStream") {
        s.direct_source_stream = on;
    }
    if let Some(secs) = a.get("addonLengthToleranceSec").and_then(Value::as_u64) {
        s.addon_tolerance_secs = secs.clamp(1, 15) as u8;
    }
}

// The equalizer. Android keeps ten bands from -15 to 15 dB, with no preamp, as typed
// DataStore entries; the desktop keeps tenths of a dB.

/// Desktop preset ids and Android's names for the same idea.
const PRESET_NAMES: [(&str, &str); 10] = [
    ("flat", "flat"),
    ("rock", "rock"),
    ("pop", "pop"),
    ("hip_hop", "hip_hop"),
    ("jazz", "jazz"),
    ("classical", "classical"),
    ("electronic", "electronic"),
    ("vocal", "vocal"),
    ("bass", "bass_boost"),
    ("treble", "treble_boost"),
];

fn typed(kind: &str, value: String) -> Value {
    json!({ "type": kind, "value": value })
}

fn typed_value(m: &Object, key: &str) -> Option<String> {
    m.get(key)?.get("value")?.as_str().map(str::to_owned)
}

fn android_equalizer(s: &Settings) -> Object {
    let named = PRESET_NAMES
        .iter()
        .find(|(desktop, _)| *desktop == s.eq_preset)
        .filter(|(desktop, _)| {
            s.eq_preamp == 0 || s.eq_preamp == preset_preamp(&preset_bands(desktop))
        })
        .map_or("custom", |(_, android)| android);
    let bands: Vec<String> = s
        .eq_bands
        .iter()
        .map(|b| {
            let db = (f32::from(*b + s.eq_preamp) / 10.0).round() as i32;
            db.clamp(-15, 15).to_string()
        })
        .collect();
    let mut m = Object::new();
    m.insert(
        "equalizer_enabled".into(),
        typed("Boolean", s.eq_enabled.to_string()),
    );
    m.insert("equalizer_preset".into(), typed("String", named.into()));
    m.insert(
        "equalizer_custom_bands".into(),
        typed("String", format!("[{}]", bands.join(","))),
    );
    m
}

fn apply_android_equalizer(a: &Object, s: &mut Settings) {
    if let Some(on) = typed_value(a, "equalizer_enabled") {
        s.eq_enabled = on == "true";
    }
    let Some(preset) = typed_value(a, "equalizer_preset") else {
        return;
    };
    if let Some((desktop, _)) = PRESET_NAMES.iter().find(|(_, android)| *android == preset) {
        if s.eq_preset != *desktop {
            s.eq_preset = (*desktop).into();
            s.eq_bands = preset_bands(desktop);
            s.eq_preamp = preset_preamp(&s.eq_bands);
        }
        return;
    }
    let Some(bands) = typed_value(a, "equalizer_custom_bands")
        .and_then(|b| serde_json::from_str::<Vec<i64>>(&b).ok())
    else {
        return;
    };
    let mut tenths = [0i16; 10];
    for (slot, db) in tenths.iter_mut().zip(bands) {
        *slot = (db.clamp(-15, 15) * 10) as i16;
    }
    // Only take the phone's bands when they differ from these at Android's coarser steps.
    let mine = android_equalizer(s);
    let same = typed_value(&mine, "equalizer_preset").as_deref() == Some("custom")
        && typed_value(&mine, "equalizer_custom_bands") == typed_value(a, "equalizer_custom_bands");
    if !same {
        s.eq_preset = "custom".into();
        s.eq_preamp = 0;
        s.eq_bands = tenths.map(|b| b.clamp(-120, 120));
    }
}

/// A preset's own preamp, as the Settings screen sets it: enough cut that its loudest band
/// can't clip.
fn preset_preamp(bands: &[i16; 10]) -> i16 {
    -bands.iter().copied().max().unwrap_or(0).max(0)
}

/// The bands of a desktop preset, in tenths of a dB, as the Settings screen sets them.
fn preset_bands(id: &str) -> [i16; 10] {
    match id {
        "bass" => [60, 50, 35, 15, 0, 0, 0, 0, 0, 0],
        "treble" => [0, 0, 0, 0, 0, 10, 25, 40, 50, 60],
        "vocal" => [-20, -20, -10, 10, 30, 35, 30, 15, 0, -10],
        "pop" => [-10, 0, 20, 35, 40, 25, 0, -10, -10, -10],
        "rock" => [45, 30, 15, -10, -20, -5, 15, 30, 40, 45],
        "hip_hop" => [50, 40, 15, 25, -10, -10, 10, -5, 15, 25],
        "electronic" => [40, 35, 10, 0, -20, 15, 5, 10, 35, 45],
        "jazz" => [30, 20, 10, 15, -15, -15, 0, 10, 20, 30],
        "classical" => [40, 30, 20, 15, -10, -10, 0, 15, 25, 35],
        _ => [0; 10],
    }
}

#[cfg(test)]
mod tests;
