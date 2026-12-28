//! User settings.
//!
//! Every field has a default, and unknown or missing fields fall back to it,
//! so settings written by an older or newer build still load.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The colour theme of the app.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the operating system's light or dark setting.
    #[default]
    System,
    Light,
    Dark,
    /// Pure black background, for OLED screens.
    Black,
}

/// Where lyric lines sit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsAlign {
    #[default]
    Left,
    Center,
}

/// Lyrics in Latin letters, for songs in other scripts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsLatin {
    #[default]
    Off,
    /// Under each line.
    Under,
    /// Instead of the line.
    Instead,
}

/// How lyrics look in one place: the side panel or the song view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsLook {
    /// Text size, in percent of the usual size (70 to 160).
    pub size: u8,
    pub align: LyricsAlign,
    pub latin: LyricsLatin,
}

/// The colours lyrics are drawn in, each `#rrggbb`, or empty to follow the cover and style.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsColours {
    /// The words sung in the line playing.
    pub sung: String,
    /// Words and lines still to come.
    pub upcoming: String,
    /// Lines already sung.
    pub past: String,
    /// Behind the song view.
    pub background: String,
}

impl Default for LyricsLook {
    fn default() -> Self {
        Self {
            size: 100,
            align: LyricsAlign::Left,
            latin: LyricsLatin::Off,
        }
    }
}

/// How much the interface moves.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    /// Every animation, at its full length.
    #[default]
    Full,
    /// Shorter and softer: fades and short moves, no bounces or sweeps.
    Calm,
    /// No movement. Changes still show, as cuts.
    Off,
}

/// Where the accent colour comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentSource {
    /// The style's own accent.
    Style,
    /// A colour taken from the cover playing.
    #[default]
    Cover,
    /// The accent colour Windows uses.
    System,
    /// A colour picked in Melo (`accent_custom`).
    Custom,
}

/// What sits behind the full-screen song view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    /// A soft glow of the cover.
    #[default]
    Glow,
    /// Slow-moving shapes in the cover's colours.
    Aurora,
    /// A still blend of the cover's colours.
    Mesh,
    /// The cover's colour with film grain.
    Grain,
    /// The page colour only.
    Plain,
}

/// What the full-screen song view is: the cover and lyrics, or a physical object drawn from
/// the song that is playing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scene {
    /// The cover beside the lyrics.
    #[default]
    Classic,
    /// A turntable: the cover is the record's label.
    Vinyl,
    /// A tape deck with two reels.
    Cassette,
    /// The cover drawn as a grid of dots.
    Dot,
}

/// The personality of the interface: its shapes, type, motion and surfaces. The theme says
/// how bright it is; the style says how it looks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Melo's own calm look, with plain colours.
    #[default]
    Melo,
    /// Liquid Glass: see-through bars and cards over the playing song's cover.
    LiquidGlass,
    /// Dot: monochrome and technical, dot-matrix touches and one red.
    Dot,
}

/// Preferred streaming quality.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamQuality {
    Low,
    Normal,
    #[default]
    High,
}

/// Which builds of Melo this copy updates to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    /// Released versions only.
    #[default]
    Stable,
    /// Test versions too, for people with a private beta code. Melo still moves on to a
    /// stable version once it is newer than the newest beta.
    Beta,
}

/// Keys that control Melo from any app, each an accelerator such as `CmdOrCtrl+Alt+KeyP`
/// (`CmdOrCtrl` is Cmd on macOS and Ctrl elsewhere), or empty for none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub volume_up: String,
    pub volume_down: String,
    pub mini_player: String,
    /// Locks or unlocks the desktop lyrics, or shows them when they are off.
    pub desktop_lyrics: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            play_pause: "CmdOrCtrl+Alt+KeyP".into(),
            next: "CmdOrCtrl+Alt+Period".into(),
            previous: "CmdOrCtrl+Alt+Comma".into(),
            volume_up: "CmdOrCtrl+Alt+Equal".into(),
            volume_down: "CmdOrCtrl+Alt+Minus".into(),
            mini_player: "CmdOrCtrl+Alt+KeyM".into(),
            desktop_lyrics: "CmdOrCtrl+Alt+KeyL".into(),
        }
    }
}

impl Hotkeys {
    /// Each action's name with its keys.
    pub fn actions(&self) -> [(&'static str, &str); 7] {
        [
            ("play_pause", &self.play_pause),
            ("next", &self.next),
            ("previous", &self.previous),
            ("volume_up", &self.volume_up),
            ("volume_down", &self.volume_down),
            ("mini_player", &self.mini_player),
            ("desktop_lyrics", &self.desktop_lyrics),
        ]
    }
}

/// All user settings, stored by `melo-library`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub style: Style,
    /// Liquid Glass only: thick and milky for easier reading, instead of thin and clear.
    pub glass_frosted: bool,
    /// Dot only: show album art in black and white, instead of in its own colours.
    pub dot_monochrome: bool,
    /// The id of the theme pack in use, or empty for none.
    pub pack: String,
    /// What the full-screen song view shows.
    pub scene: Scene,
    /// The size of the interface in percent, per display (keyed by its name). The empty key is
    /// the size for a display that has none of its own.
    pub ui_scales: BTreeMap<String, u16>,
    /// How much the interface moves.
    pub motion: Motion,
    /// Tint the player with a colour taken from the cover art. Kept for settings saved before
    /// `accent_source`; read only when that is missing.
    pub colour_from_cover: bool,
    /// Where the accent comes from; `None` for settings saved before it existed.
    pub accent_source: Option<AccentSource>,
    /// The picked accent, as `#rrggbb`, used when the source is `Custom`.
    pub accent_custom: String,
    /// Colours picked recently, newest first, at most eight.
    pub recent_colours: Vec<String>,
    /// The id of the app font pair, or empty for Melo's own.
    pub font: String,
    /// What sits behind the full-screen song view.
    pub backdrop: Backdrop,
    /// Lyrics in the side panel.
    pub lyrics_panel: LyricsLook,
    /// Lyrics in the song view.
    pub lyrics_stage: LyricsLook,
    pub lyrics_colours: LyricsColours,
    /// Also look for lyrics on NetEase Cloud Music, which sends it the song's name.
    pub lyrics_netease: bool,
    /// Keep loudness even between tracks.
    pub normalize_volume: bool,
    pub stream_quality: StreamQuality,
    /// Keep running in the tray when the main window is closed.
    pub close_to_tray: bool,
    /// Open with the queue from last time, paused where it was.
    pub remember_queue: bool,
    /// Play songs like the last one when the queue ends.
    pub similar_songs: bool,
    /// Show the current track in Discord.
    pub discord_presence: bool,
    /// UI language as a BCP 47 tag, or `None` to follow the system.
    pub language: Option<String>,
    /// Player volume, 0 to 100, kept between runs.
    pub volume: u8,
    pub shuffle: bool,
    pub repeat: crate::player::Repeat,
    /// Count this app in Melo's live listener count. Sends only a random install id.
    pub live_count: bool,
    /// Look for a new version of Melo at start and every few hours.
    pub check_updates: bool,
    /// Stable versions only, or betas too. Beta counts only once this copy has joined the
    /// private beta with a code.
    pub update_channel: UpdateChannel,
    /// How long one song fades into the next, in seconds; 0 for none.
    pub crossfade_secs: u8,
    pub eq_enabled: bool,
    /// The preset the bands came from, or "custom".
    pub eq_preset: String,
    /// The equalizer's preamp, in tenths of a dB.
    pub eq_preamp: i16,
    /// The equalizer's ten bands, 32 Hz to 16 kHz, in tenths of a dB.
    pub eq_bands: [i16; 10],
    /// Play each song exclusively at its own rate, untouched. Windows only for now.
    pub bit_perfect: bool,
    /// The Melo Together server new rooms go on; empty for Melo's own.
    pub together_server: String,
    /// The name others see in a Together room; empty for this computer's name.
    pub together_name: String,
    /// Tell the scrobbling services what is playing as it starts.
    pub scrobble_now_playing: bool,
    /// Send only the first credited artist, for services that split joint credits badly.
    pub scrobble_primary_artist_only: bool,
    /// Play only what is downloaded and send nothing over the network.
    pub offline_mode: bool,
    /// Play YouTube Music and Spotify songs from an add-on that holds the same recording.
    pub direct_source_stream: bool,
    /// How far an add-on copy's length may differ from the song's, in seconds (1 to 15).
    pub addon_tolerance_secs: u8,
    /// Whether the keys in `hotkeys` work while another app is in front.
    pub global_hotkeys: bool,
    pub hotkeys: Hotkeys,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            style: Style::Melo,
            glass_frosted: false,
            dot_monochrome: false,
            pack: String::new(),
            scene: Scene::Classic,
            ui_scales: BTreeMap::new(),
            motion: Motion::Full,
            colour_from_cover: true,
            accent_source: None,
            accent_custom: String::new(),
            recent_colours: Vec::new(),
            font: String::new(),
            backdrop: Backdrop::Glow,
            lyrics_panel: LyricsLook::default(),
            lyrics_stage: LyricsLook::default(),
            lyrics_colours: LyricsColours::default(),
            lyrics_netease: true,
            normalize_volume: true,
            stream_quality: StreamQuality::High,
            close_to_tray: false,
            remember_queue: true,
            similar_songs: true,
            discord_presence: false,
            language: None,
            volume: 100,
            shuffle: false,
            repeat: crate::player::Repeat::Off,
            live_count: true,
            check_updates: true,
            update_channel: UpdateChannel::Stable,
            crossfade_secs: 0,
            eq_enabled: false,
            eq_preset: "flat".into(),
            eq_preamp: 0,
            eq_bands: [0; 10],
            bit_perfect: false,
            together_server: String::new(),
            together_name: String::new(),
            scrobble_now_playing: true,
            scrobble_primary_artist_only: false,
            offline_mode: false,
            direct_source_stream: false,
            addon_tolerance_secs: 5,
            global_hotkeys: true,
            hotkeys: Hotkeys::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_json() {
        let settings = Settings {
            theme: Theme::Black,
            language: Some("de".into()),
            ..Settings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);
    }

    #[test]
    fn missing_and_unknown_fields_fall_back_to_defaults() {
        let parsed: Settings =
            serde_json::from_str(r#"{"theme":"dark","some_future_field":42}"#).unwrap();
        assert_eq!(parsed.theme, Theme::Dark);
        assert_eq!(parsed.stream_quality, StreamQuality::High);
        assert!(parsed.normalize_volume);
        assert_eq!(parsed.update_channel, UpdateChannel::Stable);
    }

    #[test]
    fn the_update_channel_is_stored_by_name() {
        let parsed: Settings = serde_json::from_str(r#"{"update_channel":"beta"}"#).unwrap();
        assert_eq!(parsed.update_channel, UpdateChannel::Beta);
        let json = serde_json::to_value(&parsed).unwrap();
        assert_eq!(json["update_channel"], "beta");
    }

    #[test]
    fn hotkeys_missing_from_older_settings_take_the_defaults() {
        let parsed: Settings = serde_json::from_str(r#"{"hotkeys":{"next":"Ctrl+KeyN"}}"#).unwrap();
        assert!(parsed.global_hotkeys);
        assert_eq!(parsed.hotkeys.next, "Ctrl+KeyN");
        assert_eq!(parsed.hotkeys.play_pause, Hotkeys::default().play_pause);
    }

    #[test]
    fn enums_use_snake_case() {
        assert_eq!(
            serde_json::to_string(&Theme::System).unwrap(),
            r#""system""#
        );
        assert_eq!(
            serde_json::to_string(&StreamQuality::Low).unwrap(),
            r#""low""#
        );
    }
}
