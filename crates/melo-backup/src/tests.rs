use super::*;

use melo_models::UpdateChannel;

/// A trimmed backup as Melo for Android writes it.
const ANDROID: &str = r#"{
  "format": "spotifeur-backup",
  "version": 2,
  "settings": {
    "themeMode": "vibrant",
    "language": "de",
    "streamingQualityWifi": "lossless",
    "audioNormalization": false,
    "crossfadeSeconds": 6,
    "offlineMode": false,
    "discordRpcEnabled": true,
    "scrobbleNowPlaying": true,
    "scrobblePrimaryArtistOnly": true,
    "navBarStyle": "floating",
    "analyticsEnabled": true
  },
  "pins": [{"id": "ytm:track:abc", "title": "Pinned"}],
  "localPlaylists": [{"id": "p1", "name": "Road trip", "songs": []}],
  "playlistCovers": {"p1": "aGVsbG8="},
  "searchHistory": [],
  "equalizer": {
    "equalizer_enabled": {"type": "Boolean", "value": "true"},
    "equalizer_preset": {"type": "String", "value": "custom"},
    "equalizer_custom_bands": {"type": "String", "value": "[3,2,1,0,0,0,0,1,2,3]"},
    "bass_boost_strength": {"type": "Integer", "value": "300"}
  },
  "listeningHistory": [{"id": "ytm:track:abc", "playedAt": 1700000000000}],
  "addons": []
}"#;

fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[test]
fn reads_an_android_backup() {
    let r = restore(ANDROID, &Settings::default()).unwrap();
    let s = &r.settings;
    assert_eq!(s.theme, Theme::Dark);
    assert_eq!(s.language.as_deref(), Some("de"));
    assert_eq!(s.stream_quality, StreamQuality::High);
    assert!(!s.normalize_volume);
    assert_eq!(s.crossfade_secs, 6);
    assert!(s.discord_presence);
    assert!(s.scrobble_primary_artist_only);
    assert!(s.eq_enabled);
    assert_eq!(s.eq_preset, "custom");
    assert_eq!(s.eq_bands, [30, 20, 10, 0, 0, 0, 0, 10, 20, 30]);
    // Everything else is kept for the next backup.
    assert!(r.kept.contains_key("pins"));
    assert!(r.kept.contains_key("listeningHistory"));
    assert!(!r.kept.contains_key("format"));
}

#[test]
fn phone_to_computer_to_phone_loses_nothing() {
    let r = restore(ANDROID, &Settings::default()).unwrap();
    let back = parse(&export(&r.settings, Some(&r.kept)));
    let before = parse(ANDROID);
    for section in [
        "pins",
        "localPlaylists",
        "playlistCovers",
        "listeningHistory",
        "addons",
    ] {
        assert_eq!(back[section], before[section], "{section}");
    }
    // Settings mean the same here as there, so the phone's own words stay.
    assert_eq!(back["settings"], before["settings"]);
    assert_eq!(back["equalizer"], before["equalizer"]);
    assert_eq!(back["format"], FORMAT);
}

#[test]
fn changes_made_here_reach_the_phone() {
    let r = restore(ANDROID, &Settings::default()).unwrap();
    let mut s = r.settings.clone();
    s.stream_quality = StreamQuality::Low;
    s.crossfade_secs = 0;
    s.eq_preset = "rock".into();
    s.eq_bands = preset_bands("rock");
    let back = parse(&export(&s, Some(&r.kept)));
    assert_eq!(back["settings"]["streamingQualityWifi"], "low");
    assert_eq!(back["settings"]["crossfadeSeconds"], 0);
    // Untouched ones keep the phone's value.
    assert_eq!(back["settings"]["themeMode"], "vibrant");
    assert_eq!(back["settings"]["navBarStyle"], "floating");
    assert_eq!(back["equalizer"]["equalizer_preset"]["value"], "rock");
    assert_eq!(back["equalizer"]["bass_boost_strength"]["value"], "300");
}

#[test]
fn a_backup_made_here_has_what_android_needs() {
    let back = parse(&export(&Settings::default(), None));
    assert_eq!(back["format"], FORMAT);
    assert_eq!(back["version"], VERSION);
    assert!(back["settings"].is_object());
    assert!(back["pins"].as_array().unwrap().is_empty());
    assert!(back["localPlaylists"].as_array().unwrap().is_empty());
    assert_eq!(back["settings"]["themeMode"], "system");
    assert_eq!(back["settings"]["language"], "system");
    assert_eq!(back["equalizer"]["equalizer_preset"]["value"], "flat");
    assert_eq!(back["equalizer"]["equalizer_enabled"]["type"], "Boolean");
}

#[test]
fn computer_to_computer_keeps_every_setting() {
    let s = Settings {
        theme: Theme::Black,
        eq_enabled: true,
        eq_preset: "loudness".into(),
        eq_preamp: -35,
        eq_bands: [50, 35, 0, 0, -15, 0, 0, 0, 35, 45],
        together_name: "Desk".into(),
        close_to_tray: true,
        ..Settings::default()
    };
    let r = restore(&export(&s, None), &Settings::default()).unwrap();
    assert_eq!(r.settings, s);
}

#[test]
fn a_preset_with_a_preamp_goes_to_android_as_custom_bands() {
    let s = Settings {
        eq_preset: "bass".into(),
        eq_preamp: -20,
        eq_bands: preset_bands("bass"),
        ..Settings::default()
    };
    let eq = android_equalizer(&s);
    assert_eq!(typed_value(&eq, "equalizer_preset").unwrap(), "custom");
    assert_eq!(
        typed_value(&eq, "equalizer_custom_bands").unwrap(),
        "[4,3,2,-1,-2,-2,-2,-2,-2,-2]"
    );
}

#[test]
fn android_presets_become_desktop_presets() {
    let backup = ANDROID.replace(r#""value": "custom""#, r#""value": "bass_boost""#);
    let r = restore(&backup, &Settings::default()).unwrap();
    assert_eq!(r.settings.eq_preset, "bass");
    assert_eq!(r.settings.eq_bands, preset_bands("bass"));
    assert_eq!(r.settings.eq_preamp, -60);
    // And it goes back to the phone by name.
    let back = parse(&export(&r.settings, Some(&r.kept)));
    assert_eq!(back["equalizer"]["equalizer_preset"]["value"], "bass_boost");
}

#[test]
fn the_live_count_choice_stays_on_this_computer() {
    let current = Settings {
        live_count: false,
        ..Settings::default()
    };
    let made_elsewhere = export(&Settings::default(), None);
    assert!(
        !restore(&made_elsewhere, &current)
            .unwrap()
            .settings
            .live_count
    );
}

#[test]
fn the_update_channel_stays_on_this_computer() {
    let made_on_a_beta_computer = export(
        &Settings {
            update_channel: UpdateChannel::Beta,
            ..Settings::default()
        },
        None,
    );
    let r = restore(&made_on_a_beta_computer, &Settings::default()).unwrap();
    assert_eq!(r.settings.update_channel, UpdateChannel::Stable);
}

#[test]
fn refuses_files_that_are_not_backups() {
    assert_eq!(
        restore("not json", &Settings::default()),
        Err(Error::NotJson)
    );
    assert_eq!(
        restore(r#"{"format":"other","settings":{}}"#, &Settings::default()),
        Err(Error::NotMelo)
    );
    assert_eq!(
        restore(r#"{"format":"spotifeur-backup"}"#, &Settings::default()),
        Err(Error::NotMelo)
    );
}
