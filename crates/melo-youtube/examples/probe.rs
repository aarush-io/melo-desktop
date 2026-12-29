//! Reads YouTube Music's pages, checks the solver for scrambled stream addresses, searches,
//! downloads the first song and decodes it with Melo's engine.
//!
//! `cargo run -p melo-youtube --example probe -- "101 seedhe maut" [out-dir]`
//!
//! Used by the YouTube live check in CI, since YouTube changes without notice. YouTube won't
//! hand out audio to servers such as CI runners, so there a refusal is reported as a warning
//! rather than a failure. When its wording could be about the one song, a video known to be
//! public has to be refused the same way too. Search and parsing are still checked.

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
    if let Err(e) = locked(&yt, &query) {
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
        Err(e) if network_blocked(&yt, &e) => {
            println!("::warning::YouTube refuses this network ({e}), so audio wasn't checked");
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

/// Whether a song failed because YouTube turns this whole network away, rather than because
/// of the song or of something Melo has to fix.
fn network_blocked(yt: &YouTube, e: &Error) -> bool {
    if !e.may_be_a_block() {
        return false;
    }
    // The bot check is always about the network. The other wording could be about the song,
    // so a video known to be public has to be refused the same way.
    let refused = yt.refuses_public_videos();
    matches!(e, Error::BotCheck) || refused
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
/// yt-dlp's known answers for one player script, from its solver's tests: the `tcl` variant
/// of player 3661b2b3.
const KNOWN_PLAYER: &str = "3661b2b3";
const KNOWN_N: (&str, &str) = ("rYKKd90cGmViBQaX", "40yTxc5suauj");
const KNOWN_SIG: (&str, &str) = (
    "000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F202122232425262728292A2B2C2D2E2F303132333435363738393A3B3C3D3E3F404142434445464748494A4B4C4D4E4F505152535455565758595A5B5C5D5E5F606162636465666768696A",
    "2E0102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F202122232425262728292A2B2C2D002F3031326A3435363738393A3B3C3D3E3F694142434445464748494A4B4C4D4E4F505152535455565758595A5B5C5D5E5F6061626364656667",
);

/// The path for songs the plain clients refuse: the solver gives yt-dlp's known answers for an
/// old player, works with YouTube's current one, and the TV app's unscrambled address
/// downloads.
fn locked(yt: &YouTube, query: &str) -> Result<(), String> {
    let sig_in = from_hex(KNOWN_SIG.0);
    let known = yt
        .check_unscrambling(Some(KNOWN_PLAYER), KNOWN_N.0, &sig_in)
        .map_err(|e| format!("solver, known player: {e}"))?;
    println!(
        "solver, known player {} (sts {}): {:.1}s",
        known.player_id, known.sts, known.seconds
    );
    if known.n.as_deref() != Some(KNOWN_N.1) {
        return Err(format!(
            "solver, known player: n gave {:?}, expected {:?}",
            known.n, KNOWN_N.1
        ));
    }
    if known.sig.as_deref().map(to_hex).as_deref() != Some(KNOWN_SIG.1) {
        return Err("solver, known player: the signature came out wrong".into());
    }

    let current = yt
        .check_unscrambling(None, KNOWN_N.0, &sig_in)
        .map_err(|e| format!("solver, current player: {e}"))?;
    println!(
        "solver, current player {} (sts {}): {:.1}s, n {:?}",
        current.player_id, current.sts, current.seconds, current.n
    );
    if current
        .n
        .as_deref()
        .is_none_or(|n| n.is_empty() || n == KNOWN_N.0)
    {
        return Err(format!("solver, current player: n gave {:?}", current.n));
    }
    if current
        .sig
        .as_deref()
        .is_none_or(|s| s.is_empty() || s == sig_in)
    {
        return Err("solver, current player: the signature didn't change".into());
    }
    // Asked again, the prepared player comes from disk and memory, so it should be quick.
    let again = yt
        .check_unscrambling(None, KNOWN_N.0, &sig_in)
        .map_err(|e| format!("solver, again: {e}"))?;
    println!("solver, current player again: {:.1}s", again.seconds);

    let song = yt
        .search(query)
        .map_err(|e| format!("search for the TV check: {e}"))?
        .into_iter()
        .next()
        .ok_or("no song for the TV check")?;
    let started = Instant::now();
    match yt.check_tv_audio(&song.video_id) {
        Ok(path) => {
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            println!("TV app: {size} bytes in {:?}", started.elapsed());
            if size < 100_000 {
                return Err(format!("TV app: only {size} bytes"));
            }
            decode(&path).map_err(|e| format!("TV app: {e}"))?;
        }
        Err(e) if network_blocked(yt, &e) => {
            println!("::warning::YouTube refuses this network ({e}), so the TV app wasn't checked");
        }
        Err(e) => return Err(format!("TV app: {e}")),
    }
    Ok(())
}

/// Decodes a whole file with Melo's engine and checks it isn't silent.
fn decode(path: &std::path::Path) -> Result<(), String> {
    let mut decoder = Decoder::open(path).map_err(|e| format!("decode failed: {e}"))?;
    let rate = decoder.sample_rate();
    let mut frames = 0u64;
    let mut peak = 0f32;
    while let Some(block) = decoder
        .next_block()
        .map_err(|e| format!("decode failed after {frames} frames: {e}"))?
    {
        frames += block.len() as u64 / 2;
        peak = block.iter().fold(peak, |p, s| p.max(s.abs()));
    }
    println!(
        "  decoded: {:.1} s at {rate} Hz, peak {peak:.3}",
        frames as f64 / f64::from(rate)
    );
    if peak < 0.01 {
        return Err("the audio is silent".into());
    }
    Ok(())
}

fn from_hex(hex: &str) -> String {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap() as char)
        .collect()
}

fn to_hex(text: &str) -> String {
    text.chars().map(|c| format!("{:02X}", c as u32)).collect()
}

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
    yt.check_account_calls()
        .map_err(|e| format!("likes and playlists: {e}"))?;
    println!("likes and playlists: their calls still answer");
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
