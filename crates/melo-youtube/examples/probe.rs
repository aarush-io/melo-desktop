//! Searches YouTube Music, downloads the first song and decodes it with Melo's engine.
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
use melo_youtube::{Error, Quality, YouTube};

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
