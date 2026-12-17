//! Reads YouTube Music's pages, searches it, downloads the first song and decodes it with
//! Melo's engine.
//!
//! `cargo run -p melo-youtube --example probe -- "101 seedhe maut" [out-dir]`
//!
//! Used by the YouTube live check in CI, since YouTube changes without notice. YouTube asks
//! servers such as CI runners to sign in before it hands out audio, so that refusal is reported
//! as a warning there rather than a failure; search and parsing are still checked.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use melo_engine::Decoder;
use melo_models::{
    YouTubeBrowse, YouTubeCard, YouTubeCardKind, YouTubeItem, YouTubePage, YouTubeSearchFilter,
};
use melo_youtube::{Error, MoreFrom, Quality, YouTube};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter("melo_youtube=debug")
        .init();
    let mut args = std::env::args().skip(1);
    let query = args.next().unwrap_or_else(|| "101 seedhe maut".into());
    let out = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("melo-youtube-probe"));

    let yt = YouTube::new(out.clone(), u64::MAX);
    if let Err(e) = pages(&yt, &query) {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    let started = Instant::now();
    let songs = match yt.search(&query) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("search failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("search: {} songs in {:?}", songs.len(), started.elapsed());
    for s in songs.iter().take(5) {
        println!("  {}", serde_json::to_string(s).unwrap());
    }
    let Some(first) = songs.first() else {
        eprintln!("no songs found");
        return ExitCode::FAILURE;
    };

    let started = Instant::now();
    let audio = match yt.audio(
        &first.video_id,
        Quality::High,
        &|_, _| {},
        &AtomicBool::new(false),
    ) {
        Ok(a) => a,
        Err(Error::BotCheck) => {
            println!("::warning::YouTube asked this network to sign in, so audio wasn't checked");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("audio failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    let size = std::fs::metadata(&audio.path).map(|m| m.len()).unwrap_or(0);
    println!(
        "audio: {} ({size} bytes, loudness {:?} dB) in {:?}",
        audio.path.display(),
        audio.loudness_db,
        started.elapsed()
    );

    let mut decoder = match Decoder::open(&audio.path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("decode failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    let rate = decoder.sample_rate();
    let mut frames = 0u64;
    let mut peak = 0f32;
    loop {
        match decoder.next_block() {
            Ok(Some(block)) => {
                frames += block.len() as u64 / 2;
                peak = block.iter().fold(peak, |p, s| p.max(s.abs()));
            }
            Ok(None) => break,
            Err(e) => {
                eprintln!("decode failed after {frames} frames: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let seconds = frames as f64 / f64::from(rate);
    println!("decoded: {seconds:.1} s at {rate} Hz, peak {peak:.3}");
    let expected = first.duration_ms as f64 / 1000.0;
    if expected > 0.0 && (seconds - expected).abs() > 3.0 {
        eprintln!("decoded length {seconds:.1} s doesn't match the listed {expected:.1} s");
        return ExitCode::FAILURE;
    }
    if peak < 0.01 {
        eprintln!("the audio is silent");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn songs_in(page: &YouTubePage) -> usize {
    page.shelves
        .iter()
        .flat_map(|s| &s.items)
        .filter(|i| matches!(i, YouTubeItem::Song(_)))
        .count()
}

fn first_card(items: &[YouTubeItem], kind: YouTubeCardKind) -> Option<YouTubeCard> {
    items.iter().find_map(|i| match i {
        YouTubeItem::Card(c) if c.kind == kind => Some(c.clone()),
        _ => None,
    })
}

fn open(yt: &YouTube, what: &str, browse_id: &str) -> Result<YouTubePage, String> {
    let started = Instant::now();
    let page = yt
        .browse(&YouTubeBrowse {
            browse_id: browse_id.to_string(),
            params: None,
        })
        .map_err(|e| format!("{what} page failed: {e}"))?;
    println!(
        "{what}: {:?} \"{}\", {} shelves, {} songs, more: {} in {:?}",
        page.kind,
        page.header.as_ref().map_or("", |h| h.title.as_str()),
        page.shelves.len(),
        songs_in(&page),
        page.continuation.is_some() || page.shelves.iter().any(|s| s.continuation.is_some()),
        started.elapsed()
    );
    if page.shelves.is_empty() {
        return Err(format!("{what} page has no shelves"));
    }
    Ok(page)
}

/// Every kind of page Melo reads, so a change in their shape shows up here.
fn pages(yt: &YouTube, query: &str) -> Result<(), String> {
    let home = open(yt, "home", melo_youtube::HOME)?;
    if home.chips.is_empty() {
        println!("::warning::Home has no mood chips");
    }
    if let Some(token) = &home.continuation {
        let more = yt
            .more(MoreFrom::Browse, token)
            .map_err(|e| format!("more of home failed: {e}"))?;
        println!("home, more: {} shelves", more.shelves.len());
    }
    open(yt, "moods", melo_youtube::MOODS)?;

    let all = yt
        .search_filtered(query, None)
        .map_err(|e| format!("search failed: {e}"))?;
    println!("search, all: {} shelves", all.shelves.len());
    if all.shelves.is_empty() {
        return Err("search found nothing".into());
    }
    let mut found = Vec::new();
    for filter in [
        YouTubeSearchFilter::Songs,
        YouTubeSearchFilter::Videos,
        YouTubeSearchFilter::Albums,
        YouTubeSearchFilter::Artists,
        YouTubeSearchFilter::Playlists,
    ] {
        let results = yt
            .search_filtered(query, Some(filter))
            .map_err(|e| format!("{filter:?} search failed: {e}"))?;
        println!(
            "search, {filter:?}: {} results, more: {}",
            results.items.len(),
            results.continuation.is_some()
        );
        if results.items.is_empty() {
            return Err(format!("{filter:?} search found nothing"));
        }
        if filter == YouTubeSearchFilter::Songs
            && let Some(token) = &results.continuation
        {
            let more = yt
                .more(MoreFrom::Search, token)
                .map_err(|e| format!("more songs failed: {e}"))?;
            println!("search, more songs: {} results", more.items.len());
            if more.items.is_empty() {
                return Err("the next page of songs was empty".into());
            }
        }
        found.extend(results.items);
    }

    let suggestions = yt
        .suggestions(&query[..query.len().min(6)])
        .map_err(|e| format!("suggestions failed: {e}"))?;
    println!("suggestions: {suggestions:?}");

    let artist = first_card(&found, YouTubeCardKind::Artist).ok_or("no artist found")?;
    open(yt, "artist", &artist.browse.browse_id)?;
    let album = first_card(&found, YouTubeCardKind::Album).ok_or("no album found")?;
    let album_page = open(yt, "album", &album.browse.browse_id)?;
    if songs_in(&album_page) == 0 {
        return Err("the album has no songs".into());
    }
    let playlist = first_card(&found, YouTubeCardKind::Playlist).ok_or("no playlist found")?;
    let playlist_page = open(yt, "playlist", &playlist.browse.browse_id)?;
    let token = playlist_page.continuation.clone().or_else(|| {
        playlist_page
            .shelves
            .iter()
            .find_map(|s| s.continuation.clone())
    });
    if let Some(token) = token {
        let more = yt
            .more(MoreFrom::Browse, &token)
            .map_err(|e| format!("more of the playlist failed: {e}"))?;
        let count = more.items.len() + more.shelves.iter().map(|s| s.items.len()).sum::<usize>();
        println!("playlist, more: {count} songs");
        if count == 0 {
            return Err("the next part of the playlist was empty".into());
        }
    }
    // A radio never ends, so more than its first part means the queue's next parts load.
    let song = found
        .iter()
        .find_map(|i| match i {
            YouTubeItem::Song(s) => Some(s.video_id.clone()),
            YouTubeItem::Card(_) => None,
        })
        .ok_or("no song found")?;
    let (first, _) = yt
        .queue(Some(&song), Some(&format!("RDAMVM{song}")))
        .map_err(|e| format!("radio failed: {e}"))?;
    let radio = yt
        .playlist_songs(&format!("RDAMVM{song}"), 100)
        .map_err(|e| format!("radio songs failed: {e}"))?;
    println!(
        "radio: {} songs at first, {} in all",
        first.len(),
        radio.len()
    );
    if radio.len() <= first.len() {
        return Err("the radio's next part didn't load".into());
    }
    if let Some(id) = playlist_page.header.and_then(|h| h.play_playlist_id) {
        let songs = yt
            .playlist_songs(&id, 200)
            .map_err(|e| format!("playlist songs failed: {e}"))?;
        println!("playlist, songs to play: {}", songs.len());
        if songs.is_empty() {
            return Err("the playlist plays no songs".into());
        }
    }
    Ok(())
}
