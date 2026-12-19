//! An add-on served over real HTTP from this test, with a real audio file behind it.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use melo_addons::{Addon, Ask, Client, Source, Target, Tier, fetch, resolve};

const AUDIO: &[u8] = include_bytes!("../../melo-engine/fixtures/tone-440hz-dash.m4a");

/// Serves the add-on's three endpoints and the file, one request per connection.
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let file_url = format!("{base}/files/tone.m4a");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let mut ranged = false;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
                ranged |= header.to_lowercase().starts_with("range: bytes=0-0");
            }
            let (status, kind, body, extra): (&str, &str, Vec<u8>, String) = if path
                .starts_with("/manifest.json")
            {
                (
                    "200 OK",
                    "application/json",
                    br#"{"id":"test","name":"Test add-on","resources":["search","stream"]}"#
                        .to_vec(),
                    String::new(),
                )
            } else if path.starts_with("/search") {
                let body = r#"{"tracks":[{"id":"t/1","title":"Tone","artist":"Melo","duration":1,"audioQuality":"HIGH"}]}"#;
                (
                    "200 OK",
                    "application/json",
                    body.as_bytes().to_vec(),
                    String::new(),
                )
            } else if path.starts_with("/stream/t%2F1") {
                let body = format!(r#"{{"url":"{file_url}","codec":"aac","bitrate":128}}"#);
                (
                    "200 OK",
                    "application/json",
                    body.into_bytes(),
                    String::new(),
                )
            } else if path.starts_with("/files/tone.m4a") && ranged {
                (
                    "206 Partial Content",
                    "audio/mp4",
                    AUDIO[..1].to_vec(),
                    format!("Content-Range: bytes 0-0/{}\r\n", AUDIO.len()),
                )
            } else if path.starts_with("/files/tone.m4a") {
                ("200 OK", "audio/mp4", AUDIO.to_vec(), String::new())
            } else {
                ("404 Not Found", "text/plain", Vec::new(), String::new())
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    base
}

#[test]
fn finds_a_song_in_an_addon_and_saves_its_file_while_it_plays() {
    let base = serve();
    let http = melo_net::Http::new();
    let client = Arc::new(Client::new(http.clone(), &base, None));
    let rows = client.search("tone", Tier::Lossless, "", "").unwrap();
    assert_eq!(rows[0].id, "t/1");

    let source = Source {
        addon: Addon {
            id: "test".into(),
            url: base.clone(),
            name: "Test add-on".into(),
            version: String::new(),
            enabled: true,
            picked_quality: None,
            quality_options: Vec::new(),
            allow_downloads: true,
            needs_lossless_output: false,
        },
        client,
    };
    let target = Target {
        title: "Tone".into(),
        artist: "Melo".into(),
        duration_secs: Some(1),
        album: None,
    };
    let ask = Ask {
        target: &target,
        tolerance_secs: 1,
        tier: Tier::Lossless,
        file_only: false,
    };
    let size_http = http.clone();
    let found = resolve::find(
        &[source],
        &ask,
        Duration::from_secs(10),
        Arc::new(move |url: &str| fetch::size(&size_http, url)),
    )
    .expect("the add-on holds the song");
    assert_eq!(found.format.lossless, Some(false));
    assert_eq!(found.stream.extension(), "m4a");
    assert_eq!(
        fetch::size(&http, &found.stream.url),
        Some(AUDIO.len() as u64)
    );

    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("tone.m4a");
    let started = AtomicBool::new(false);
    let bytes = fetch::save(
        &http,
        &found.stream.url,
        &dest,
        &|path| {
            // Readable through melo-stream while it arrives.
            melo_stream::open(path)
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        &|| started.store(true, Ordering::Release),
        &|_, _| {},
    )
    .unwrap();
    assert_eq!(bytes, AUDIO.len() as u64);
    assert!(started.load(Ordering::Acquire));
    assert_eq!(std::fs::read(&dest).unwrap(), AUDIO);
}
