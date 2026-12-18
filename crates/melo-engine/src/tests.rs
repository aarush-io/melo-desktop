//! Engine tests drive the renderer by hand, as a device would, and check what comes out.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;

const RATE: u32 = 48_000;
const TONE_HZ: f32 = 220.0;

/// Writes `frames` of a continuous sine, starting at `offset` frames into the wave, so two
/// files written back to back join into one unbroken tone.
fn write_tone(path: &Path, rate: u32, offset: u64, frames: u64) {
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for i in offset..offset + frames {
        let s = (i as f64 * f64::from(TONE_HZ) * std::f64::consts::TAU / f64::from(rate)).sin()
            as f32
            * 0.5;
        w.write_sample(s).unwrap();
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
}

fn source(id: i64, path: PathBuf) -> TrackSource {
    TrackSource {
        id,
        path,
        gain_db: 0.0,
    }
}

type Events = Arc<Mutex<Vec<EngineEvent>>>;

fn engine(rate: u32) -> (Engine, Renderer, Events) {
    let events: Events = Arc::default();
    let sink = events.clone();
    let (engine, renderer) = Engine::start_manual(rate, move |e| sink.lock().unwrap().push(e));
    (engine, renderer, events)
}

/// Renders until the engine has nothing more to give, returning stereo samples.
fn render_all(renderer: &mut Renderer) -> Vec<f32> {
    let mut out = Vec::new();
    let mut block = vec![0.0f32; 512 * 2];
    loop {
        let frames = renderer.render_waiting(&mut block, 2, Duration::from_millis(500));
        out.extend_from_slice(&block[..frames * 2]);
        if frames == 0 {
            return out;
        }
    }
}

fn wait_for(events: &Events, what: impl Fn(&EngineEvent) -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(5) {
        if events.lock().unwrap().iter().any(&what) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

/// Largest jump between neighbouring samples on the left channel.
fn largest_step(samples: &[f32]) -> f32 {
    samples
        .iter()
        .step_by(2)
        .copied()
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

#[test]
fn two_tracks_join_without_a_gap() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    write_tone(&a, RATE, 0, 30_011);
    write_tone(&b, RATE, 30_011, 20_000);

    let (engine, mut renderer, events) = engine(RATE);
    engine.load(source(1, a), 0, true);
    engine.set_next(1, Some(source(2, b)));
    let out = render_all(&mut renderer);

    assert_eq!(
        out.len() / 2,
        50_011,
        "every frame of both tracks, and nothing else"
    );
    // A 220 Hz tone at half scale moves at most about 0.015 between samples; a gap or a click
    // would be far larger.
    let step = largest_step(&out);
    assert!(step < 0.02, "the join clicked: largest step {step}");
    assert!(wait_for(&events, |e| *e == EngineEvent::TrackStarted { id: 2 }));
    assert!(wait_for(&events, |e| *e == EngineEvent::Ended { id: 2 }));
}

#[test]
fn a_late_next_track_is_not_played_twice() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    let c = dir.path().join("c.wav");
    write_tone(&a, RATE, 0, 4_800);
    // Longer than the engine decodes ahead, so the worker is still on it when told what follows.
    write_tone(&b, RATE, 4_800, 192_000);
    write_tone(&c, RATE, 196_800, 4_800);

    let (engine, mut renderer, events) = engine(RATE);
    engine.load(source(1, a), 0, true);
    engine.set_next(1, Some(source(2, b.clone())));
    // Nothing is heard yet, but the worker decodes ahead and moves on to track 2 by itself.
    assert!(wait_for(&events, |e| *e == EngineEvent::NextTaken { id: 2 }));
    // A late call about track 1 is ignored; the one about track 2 is the answer.
    engine.set_next(1, Some(source(2, b)));
    engine.set_next(2, Some(source(3, c)));
    let out = render_all(&mut renderer);

    assert_eq!(out.len() / 2, 201_600, "each track once, back to back");
    let step = largest_step(&out);
    assert!(step < 0.02, "a join clicked: largest step {step}");
    assert!(wait_for(&events, |e| *e == EngineEvent::Ended { id: 3 }));
}

#[test]
fn tracks_at_another_rate_keep_their_length_and_join() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    write_tone(&a, 44_100, 0, 44_100);
    write_tone(&b, 44_100, 44_100, 22_050);

    let (engine, mut renderer, _events) = engine(RATE);
    engine.load(source(1, a), 0, true);
    engine.set_next(1, Some(source(2, b)));
    let out = render_all(&mut renderer);

    assert_eq!(out.len() / 2, 48_000 + 24_000);
    // Ignore the very first and last samples, where the resampling filter starts and stops.
    let step = largest_step(&out[4_000..out.len() - 4_000]);
    assert!(step < 0.02, "the join clicked: largest step {step}");
}

#[test]
fn seek_starts_at_the_right_place() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    write_tone(&a, RATE, 0, RATE as u64);

    let (engine, mut renderer, _events) = engine(RATE);
    engine.load(source(1, a), 0, false);
    engine.seek(750);
    std::thread::sleep(Duration::from_millis(100));
    engine.play();
    let out = render_all(&mut renderer);
    assert_eq!(out.len() / 2, RATE as usize / 4);
    assert_eq!(engine.position_ms(), 1000);
}

#[test]
fn a_track_reports_how_long_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    write_tone(&a, RATE, 0, RATE as u64 * 2);

    let (engine, _renderer, events) = engine(RATE);
    engine.load(source(7, a), 0, false);
    assert!(wait_for(&events, |e| *e
        == EngineEvent::Duration {
            id: 7,
            duration_ms: 2000
        }));
}

#[test]
fn seeking_past_the_end_just_ends_the_track() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    write_tone(&a, RATE, 0, RATE as u64);

    let (engine, mut renderer, events) = engine(RATE);
    engine.load(source(1, a), 0, false);
    engine.seek(60_000);
    std::thread::sleep(Duration::from_millis(100));
    engine.play();
    let _ = render_all(&mut renderer);
    assert!(wait_for(&events, |e| *e == EngineEvent::Ended { id: 1 }));
    assert!(
        !events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, EngineEvent::TrackFailed { .. }))
    );
}

#[test]
fn pause_outputs_silence_and_keeps_the_place() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    write_tone(&a, RATE, 0, RATE as u64);

    let (engine, mut renderer, _events) = engine(RATE);
    engine.load(source(1, a), 0, true);
    let mut block = vec![0.0f32; 4_800 * 2];
    assert_eq!(
        renderer.render_waiting(&mut block, 2, Duration::from_secs(1)),
        4_800
    );
    engine.pause();
    assert_eq!(
        renderer.render_waiting(&mut block, 2, Duration::from_secs(1)),
        0
    );
    assert!(block.iter().all(|&s| s == 0.0));
    assert_eq!(engine.position_ms(), 100);
    engine.play();
    let rest = render_all(&mut renderer);
    assert_eq!(rest.len() / 2, RATE as usize - 4_800);
}

#[test]
fn volume_and_gain_scale_the_output() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    write_tone(&a, RATE, 0, 4_800);

    let (engine, mut renderer, _events) = engine(RATE);
    engine.set_volume(0.5);
    engine.load(
        TrackSource {
            id: 1,
            path: a,
            gain_db: -6.0206,
        },
        0,
        true,
    );
    let out = render_all(&mut renderer);
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    // Half-scale tone, halved by the gain, then 0.5³ from the volume curve.
    assert!((peak - 0.5 * 0.5 * 0.125).abs() < 0.002, "peak {peak}");
}

#[test]
fn a_missing_file_is_reported() {
    let (engine, _renderer, events) = engine(RATE);
    engine.load(source(7, PathBuf::from("/no/such/file.flac")), 0, true);
    assert!(wait_for(&events, |e| matches!(
        e,
        EngineEvent::TrackFailed { id: 7, .. }
    )));
}

#[test]
fn loading_replaces_what_was_queued() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    write_tone(&a, RATE, 0, RATE as u64);
    write_tone(&b, RATE, 0, 9_600);

    let (engine, mut renderer, events) = engine(RATE);
    engine.load(source(1, a), 0, true);
    let mut block = vec![0.0f32; 1_000 * 2];
    renderer.render_waiting(&mut block, 2, Duration::from_secs(1));
    engine.load(source(2, b), 0, true);
    std::thread::sleep(Duration::from_millis(100));
    let out = render_all(&mut renderer);
    assert_eq!(out.len() / 2, 9_600);
    assert!(wait_for(&events, |e| *e == EngineEvent::Ended { id: 2 }));
}

#[test]
fn loudness_of_a_known_tone() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    write_tone(&a, RATE, 0, RATE as u64 * 3);
    let l = analyze_loudness(&a).unwrap();
    assert!((l.peak - 0.5).abs() < 0.01, "peak {}", l.peak);
    assert!(
        l.integrated_lufs < -6.0 && l.integrated_lufs > -14.0,
        "{}",
        l.integrated_lufs
    );
}
