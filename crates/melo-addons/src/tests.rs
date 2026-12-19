use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::client::encode;
use crate::matcher::{parse_title, score, shares_artist};

type Answers = HashMap<String, Vec<(u16, String)>>;

/// A fake add-on: answers by path prefix, and remembers every address asked.
#[derive(Clone, Default)]
struct Fake {
    answers: Arc<Mutex<Answers>>,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn answer(&self, path: &str, status: u16, body: &str) -> &Self {
        self.answers
            .lock()
            .unwrap()
            .entry(path.into())
            .or_default()
            .push((status, body.into()));
        self
    }

    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

impl Fetch for Fake {
    fn get(&self, url: &str) -> Result<(u16, Vec<u8>, Option<u64>), String> {
        self.asked.lock().unwrap().push(url.into());
        let path = url
            .strip_prefix("https://addon.example/u/tok")
            .unwrap_or(url)
            .split('?')
            .next()
            .unwrap_or("")
            .to_owned();
        let mut answers = self.answers.lock().unwrap();
        let Some(list) = answers.get_mut(&path) else {
            return Ok((404, Vec::new(), None));
        };
        let (status, body) = if list.len() > 1 {
            list.remove(0)
        } else {
            list[0].clone()
        };
        Ok((status, body.into_bytes(), Some(0)))
    }
}

const BASE: &str = "https://addon.example/u/tok";

const MANIFEST: &str = r#"{
  "id": "com.example.music", "name": "Example Music", "version": "1.0.0",
  "resources": ["search", "stream"],
  "settings": [
    {"key": "quality", "default": "lossless",
     "options": [{"value": "hires", "label": "Hi-Res"}, {"value": "lossless", "label": "CD quality"}, {"value": "high", "label": "320 kbps"}]},
    {"key": "region", "default": "US"}
  ],
  "allowDownloads": "0", "someFutureField": true
}"#;

fn song(id: &str, title: &str, artist: &str, secs: f64, quality: &str) -> String {
    format!(
        r#"{{"id":"{id}","title":"{title}","artist":"{artist}","album":"Album","duration":{secs},"audioQuality":"{quality}"}}"#
    )
}

fn source(fake: &Fake) -> Source<Fake> {
    let client = Arc::new(Client::new(
        fake.clone(),
        &format!("{BASE}/manifest.json"),
        None,
    ));
    Source {
        addon: Addon {
            id: "a1".into(),
            url: BASE.into(),
            name: "Example Music".into(),
            version: String::new(),
            enabled: true,
            picked_quality: None,
            quality_options: Vec::new(),
            allow_downloads: true,
            needs_lossless_output: false,
        },
        client,
    }
}

fn target() -> Target {
    Target {
        title: "Blinding Lights".into(),
        artist: "The Weeknd".into(),
        duration_secs: Some(200),
        album: Some("After Hours".into()),
    }
}

fn whole_files(_: &str) -> Option<u64> {
    Some(40_000_000)
}

#[test]
fn reads_a_manifest_leniently() {
    let m: Manifest = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(m.display_name(), "Example Music");
    assert!(!m.downloads_allowed());
    assert!(!m.needs_lossless_output());
    assert!(m.is_playable());
    let options = m.quality_options();
    assert_eq!(options.len(), 3);
    assert_eq!(options[0].label, "Hi-Res");
    let silent: Manifest = serde_json::from_str(r#"{"id":"x"}"#).unwrap();
    assert!(silent.downloads_allowed() && silent.is_playable());
    assert!(silent.quality_options().is_empty());
}

#[test]
fn switches_read_however_they_are_written() {
    use serde_json::json;
    for (v, want) in [
        (json!(1), Some(true)),
        (json!("on"), Some(true)),
        (json!(false), Some(false)),
        (json!("0"), Some(false)),
        (json!("maybe"), None),
    ] {
        assert_eq!(models::flag(Some(&v)), want, "{v}");
    }
}

#[test]
fn addresses_are_cleaned_and_kept_private() {
    assert_eq!(
        normalize_base("https://a.example/u/tok/manifest.json"),
        "https://a.example/u/tok"
    );
    assert_eq!(normalize_base(" https://a.example/ "), "https://a.example");
    assert_eq!(
        redact("https://user@a.example/u/secret?x=1"),
        "https://a.example/***"
    );
    assert_eq!(https_host("http://a.example"), None);
    assert_eq!(encode("a/b?c d"), "a%2Fb%3Fc%20d");
}

#[test]
fn every_request_carries_the_settings_and_the_quality() {
    let fake = Fake::default();
    fake.answer("/manifest.json", 200, MANIFEST)
        .answer("/search", 200, r#"{"tracks":[]}"#);
    let client = Client::new(fake.clone(), BASE, Some("hires".into()));
    client
        .search(
            "blinding lights",
            Tier::Lossless,
            "Blinding Lights",
            "The Weeknd",
        )
        .unwrap();
    let url = fake
        .asked()
        .into_iter()
        .find(|u| u.contains("/search"))
        .unwrap();
    assert!(url.contains("region=US"), "{url}");
    assert!(url.contains("quality=hires"), "{url}");
    assert!(url.contains("artist=The%20Weeknd"), "{url}");
    assert!(url.contains("q=blinding%20lights"), "{url}");
    // A lower tier picks the option that says so.
    client.search("x", Tier::High, "", "").unwrap();
    assert!(fake.asked().last().unwrap().contains("quality=high"));
}

#[test]
fn an_id_cannot_reach_another_endpoint() {
    let fake = Fake::default();
    fake.answer("/manifest.json", 200, MANIFEST);
    let client = Client::new(fake.clone(), BASE, None);
    let _ = client.stream("../search?q=x", Tier::Lossless);
    assert!(
        fake.asked()
            .iter()
            .any(|u| u.contains("/stream/..%2Fsearch%3Fq%3Dx"))
    );
}

#[test]
fn an_address_with_no_manifest_is_taken_when_its_search_answers() {
    let fake = Fake::default();
    fake.answer("/search", 200, r#"{"tracks":[]}"#);
    let client = Client::new(fake.clone(), BASE, None);
    let m = identify(&client).unwrap();
    assert_eq!(m.name, "addon.example");
    let nothing = Fake::default();
    assert_eq!(
        identify(&Client::new(nothing, BASE, None)).unwrap_err(),
        Error::NoManifest
    );
    let http = Fake::default();
    assert_eq!(
        identify(&Client::new(http, "http://addon.example", None)).unwrap_err(),
        Error::BadAddress
    );
}

#[test]
fn waits_and_retries_when_rate_limited() {
    let fake = Fake::default();
    fake.answer("/manifest.json", 429, "")
        .answer("/manifest.json", 200, MANIFEST);
    let client = Client::new(fake.clone(), BASE, None);
    assert!(client.manifest().is_ok());
    assert_eq!(fake.asked().len(), 2);
}

#[test]
fn reads_what_a_stream_is() {
    let s: Stream = serde_json::from_str(
        r#"{"url":"https://cdn.example/1.flac?sig=1","format":"FLAC 24-bit 96 kHz","encrypted":false}"#,
    )
    .unwrap();
    let f = s.format_info();
    assert_eq!(f.lossless, Some(true));
    assert_eq!(f.bit_depth, Some(24));
    assert_eq!(f.sample_rate, Some(96_000));
    assert_eq!(s.transport(), Transport::File);
    assert_eq!(s.extension(), "flac");
    assert!(!s.is_encrypted());
    let lossy: Stream = serde_json::from_str(
        r#"{"url":"https://x/a.m3u8","codec":"aac","bitrate":256000,"encrypted":"widevine"}"#,
    )
    .unwrap();
    assert_eq!(lossy.format_info().lossless, Some(false));
    assert_eq!(lossy.format_info().kbps, Some(256));
    assert_eq!(lossy.transport(), Transport::Hls);
    assert!(lossy.is_encrypted());
    assert!(f.beats(&lossy.format_info()));
}

#[test]
fn titles_keep_their_version_marks() {
    let live = parse_title("Blinding Lights (Live at the Garden)", "");
    assert!(live.versions.contains("live"));
    assert_eq!(live.core, "blindinglights");
    let plain = parse_title("Blinding Lights - Remastered 2020", "");
    assert!(plain.versions.is_empty());
    let feat = parse_title("Señorita (feat. Camila Cabello)", "");
    assert_eq!(feat.core, "senorita");
    let artist_first = parse_title("The Weeknd - Blinding Lights", "The Weeknd");
    assert_eq!(artist_first.core, "blindinglights");
    assert!(parse_title("Song (Radio Edit)", "").versions.is_empty());
}

#[test]
fn only_the_same_recording_matches() {
    let t = target();
    let row = |title: &str, artist: &str, secs: f64| Track {
        id: "1".into(),
        title: title.into(),
        artist: artist.into(),
        duration: Some(secs),
        ..Track::default()
    };
    assert!(score(&row("Blinding Lights", "The Weeknd", 201.0), &t).is_some());
    assert!(score(&row("Blinding Lights (Live)", "The Weeknd", 201.0), &t).is_none());
    assert!(score(&row("Blinding Lights", "Some Cover Band", 201.0), &t).is_none());
    assert!(score(&row("Blinding Lights", "The Weeknd", 260.0), &t).is_none());
    assert!(score(&row("Save Your Tears", "The Weeknd", 200.0), &t).is_none());
    assert!(shares_artist(
        "Daft Punk, Pharrell Williams",
        "Pharrell Williams"
    ));
    assert!(shares_artist("Beyoncé", "Beyonce"));
}

#[test]
fn finds_the_best_copy_and_refuses_previews_and_playlists() {
    let fake = Fake::default();
    fake.answer("/manifest.json", 200, MANIFEST).answer(
        "/search",
        200,
        &format!(
            r#"{{"tracks":[{},{},{}]}}"#,
            song("lossy", "Blinding Lights", "The Weeknd", 200.0, "HIGH"),
            song("flac", "Blinding Lights", "The Weeknd", 201.0, "LOSSLESS"),
            song(
                "live",
                "Blinding Lights (Live)",
                "The Weeknd",
                200.0,
                "HI_RES"
            ),
        ),
    );
    fake.answer(
        "/stream/flac",
        200,
        r#"{"url":"https://cdn.example/f.flac","codec":"flac","bitDepth":16,"sampleRate":44.1}"#,
    )
    .answer(
        "/stream/lossy",
        200,
        r#"{"url":"https://cdn.example/l.m4a","codec":"aac"}"#,
    );
    let t = target();
    let ask = Ask {
        target: &t,
        tolerance_secs: 5,
        tier: Tier::Lossless,
        file_only: false,
    };
    let found = resolve::find(
        &[source(&fake)],
        &ask,
        Duration::from_secs(5),
        Arc::new(whole_files),
    )
    .unwrap();
    assert_eq!(found.track_id, "flac");
    assert_eq!(found.format.sample_rate, Some(44_100));

    // A preview is too small for the song's length.
    let preview = |_: &str| Some(500_000);
    let fake2 = Fake::default();
    fake2
        .answer("/manifest.json", 200, MANIFEST)
        .answer(
            "/search",
            200,
            &format!(
                r#"{{"tracks":[{}]}}"#,
                song("p", "Blinding Lights", "The Weeknd", 200.0, "LOSSLESS")
            ),
        )
        .answer("/stream/p", 200, r#"{"url":"https://cdn.example/p.flac"}"#);
    assert!(
        resolve::find(
            &[source(&fake2)],
            &ask,
            Duration::from_secs(5),
            Arc::new(preview)
        )
        .is_none()
    );

    // HLS isn't played yet, so the song goes to YouTube Music instead.
    let fake3 = Fake::default();
    fake3
        .answer("/manifest.json", 200, MANIFEST)
        .answer(
            "/search",
            200,
            &format!(
                r#"{{"tracks":[{}]}}"#,
                song("h", "Blinding Lights", "The Weeknd", 200.0, "LOSSLESS")
            ),
        )
        .answer("/stream/h", 200, r#"{"url":"https://cdn.example/h.m3u8"}"#);
    assert!(
        resolve::find(
            &[source(&fake3)],
            &ask,
            Duration::from_secs(5),
            Arc::new(whole_files)
        )
        .is_none()
    );
}

#[test]
fn addons_read_from_an_android_backup() {
    let json = r#"[{"id":"abc","url":"https://a.example/u/t","name":"A","enabled":false,
        "pickedQuality":"hires","qualityOptions":[{"value":"hires","label":"Hi-Res"}],
        "allowDownloads":false,"needsLosslessOutput":true}]"#;
    let list: Vec<Addon> = serde_json::from_str(json).unwrap();
    assert!(!list[0].enabled);
    assert_eq!(list[0].picked_quality.as_deref(), Some("hires"));
    let back = serde_json::to_value(&list).unwrap();
    assert_eq!(back[0]["pickedQuality"], "hires");
    assert_eq!(back[0]["needsLosslessOutput"], true);
}
