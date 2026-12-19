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
        album: None,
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
            album: None,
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

#[test]
fn a_file_the_engine_can_decode_passes_the_check() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("tone.wav");
    write_tone(&good, RATE, 0, RATE as u64);
    assert!(check_playable(&good).is_ok());

    let bad = dir.path().join("not-audio.m4a");
    std::fs::write(&bad, b"this is not audio at all").unwrap();
    assert!(check_playable(&bad).is_err());

    // A proper file in a codec the engine has no decoder for (AC-3).
    let ac3 = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/ac3-dash.m4a");
    assert!(check_playable(&ac3).is_err());
}

/// YouTube's Opus streams come in WebM. The fixture is one second of a 440 Hz sine, made with
/// `ffmpeg -f lavfi -i sine=frequency=440:duration=1:sample_rate=48000 -ac 2 -c:a libopus
/// -b:a 64k -f webm fixtures/tone-440hz.webm`.
#[test]
fn opus_in_webm_decodes_to_the_tone() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/tone-440hz.webm");
    assert!(check_playable(&path).is_ok());
    let mut decoder = Decoder::open(&path).unwrap();
    assert_eq!(decoder.sample_rate(), 48_000);
    // The length comes from the file's own header, before anything is decoded.
    let length = decoder.duration_ms().unwrap();
    assert!((990..=1010).contains(&length), "{length} ms");
    let mut left = Vec::new();
    while let Some(block) = decoder.next_block().unwrap() {
        left.extend(block.as_chunks::<2>().0.iter().map(|f| f[0]));
    }
    // About a second, with the encoder's pre-skip taken off.
    assert!(
        (46_000..=49_000).contains(&left.len()),
        "{} frames",
        left.len()
    );
    // Real sound, not silence: ffmpeg's sine is at 1/8 of full scale.
    let middle = &left[4_800..43_200];
    let rms = (middle.iter().map(|s| s * s).sum::<f32>() / middle.len() as f32).sqrt();
    assert!((0.05..0.15).contains(&rms), "rms {rms}");
    // And at the right pitch: 440 Hz crosses zero 880 times a second.
    let crossings = middle
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    let per_second = crossings as f32 * 48_000.0 / middle.len() as f32;
    assert!(
        (860.0..900.0).contains(&per_second),
        "{per_second} crossings a second"
    );

    // Seeking lands near the asked-for place and still gives sound.
    let mut decoder = Decoder::open(&path).unwrap();
    let at = decoder.seek(500).unwrap() * 1000 / 48_000;
    assert!((400..=600).contains(&at), "seeked to {at} ms");
    let block = decoder.next_block().unwrap().unwrap();
    assert!(block.iter().any(|s| s.abs() > 0.01));
}

#[test]
fn opus_moves_from_webm_to_ogg_unchanged() {
    let webm = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/tone-440hz.webm");
    let dir = tempfile::tempdir().unwrap();
    let ogg = dir.path().join("tone.opus");
    crate::webm_opus_to_ogg(&webm, &ogg).unwrap();

    let decode = |path: &Path| {
        let mut decoder = Decoder::open(path).unwrap();
        let mut samples = Vec::new();
        while let Some(block) = decoder.next_block().unwrap() {
            samples.extend_from_slice(block);
        }
        (decoder.sample_rate(), samples)
    };
    let (rate, from_ogg) = decode(&ogg);
    let (_, from_webm) = decode(&webm);
    assert_eq!(rate, 48_000);
    // The same packets decode to the same sound; only the very end may differ by a frame.
    let frames = |s: &[f32]| s.len() / 2;
    assert!(
        frames(&from_ogg).abs_diff(frames(&from_webm)) <= 960,
        "{} frames from Ogg, {} from WebM",
        frames(&from_ogg),
        frames(&from_webm)
    );
    let n = from_ogg.len().min(from_webm.len());
    assert!(
        from_ogg[..n]
            .iter()
            .zip(&from_webm[..n])
            .all(|(a, b)| (a - b).abs() < 1e-6)
    );
    assert!(
        Decoder::open(&ogg)
            .unwrap()
            .duration_ms()
            .is_some_and(|ms| (980..=1020).contains(&ms))
    );
}

/// Plays `fixture` while it is "downloaded": only the first quarter is written at first, and
/// the decoder must open it and give sound from that alone. Then, as the rest arrives, it
/// seeks two thirds of the way in and reads to the end. Once the file is whole, it seeks back.
fn decodes_while_downloading(fixture: &str, length_ms: u64) {
    use std::io::Write;

    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(fixture);
    let bytes = std::fs::read(&source).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join(fixture);
    let part = dest.with_extension("part");
    let mut out = std::fs::File::create(&part).unwrap();
    let growing = melo_stream::Growing::new(&part, Some(bytes.len() as u64));
    melo_stream::register(&dest, growing.clone());

    let quarter = bytes.len() / 4;
    out.write_all(&bytes[..quarter]).unwrap();
    growing.advance(quarter as u64);

    let mut decoder = Decoder::open(&dest).expect("opens from the first quarter");
    let first = decoder
        .next_block()
        .unwrap()
        .expect("sound from the first quarter");
    assert!(!first.is_empty());

    let writer = {
        let dest = dest.clone();
        std::thread::spawn(move || {
            for chunk in bytes[quarter..].chunks(4096) {
                std::thread::sleep(Duration::from_millis(2));
                out.write_all(chunk).unwrap();
                growing.advance(growing.written() + chunk.len() as u64);
            }
            std::fs::rename(&part, &dest).unwrap();
            growing.finish();
            melo_stream::unregister(&dest);
        })
    };

    let seek_ms = length_ms * 2 / 3;
    let at = decoder.seek(seek_ms).unwrap() * 1000 / u64::from(decoder.sample_rate());
    assert!(
        at.abs_diff(seek_ms) <= 50,
        "seeked to {at} ms, not {seek_ms}"
    );
    let mut frames = 0;
    while let Some(block) = decoder.next_block().unwrap() {
        frames += block.len() / 2;
    }
    writer.join().unwrap();
    let ms = frames as u64 * 1000 / u64::from(decoder.sample_rate());
    let rest = length_ms - seek_ms;
    assert!(
        ms.abs_diff(rest) <= 100,
        "decoded {ms} ms of the last {rest} ms"
    );

    // Whole now: back to the start of the second quarter.
    let back = length_ms / 4;
    let at = decoder.seek(back).unwrap() * 1000 / u64::from(decoder.sample_rate());
    assert!(
        at.abs_diff(back) <= 50,
        "seeked back to {at} ms, not {back}"
    );
    let block = decoder.next_block().unwrap().unwrap();
    assert!(block.iter().any(|s| s.abs() > 0.01));
}

/// YouTube's AAC streams are fragmented MP4, as made by `ffmpeg -f lavfi -i
/// sine=frequency=440:duration=3:sample_rate=44100 -ac 2 -c:a aac -b:a 128k -movflags
/// +dash+global_sidx -frag_duration 500000 fixtures/tone-440hz-dash.m4a`.
#[test]
fn fragmented_mp4_plays_while_downloading() {
    decodes_while_downloading("tone-440hz-dash.m4a", 3_000);
}

/// YouTube's Opus streams are WebM with the seek index (cues) before the audio, as made by
/// `ffmpeg -f lavfi -i sine=frequency=440:duration=3:sample_rate=48000 -ac 2 -c:a libopus
/// -b:a 64k -f webm -dash 1 -cues_to_front 1 -reserve_index_space 1024 -cluster_time_limit 500
/// fixtures/tone-440hz-dash.webm`.
#[test]
fn webm_plays_while_downloading() {
    decodes_while_downloading("tone-440hz-dash.webm", 3_000);
}

/// WebM as ffmpeg writes it by default, with the seek index after the audio: `ffmpeg -f lavfi
/// -i sine=frequency=440:duration=3:sample_rate=48000 -ac 2 -c:a libopus -b:a 64k -f webm
/// fixtures/tone-440hz-cues-last.webm`.
#[test]
fn webm_with_its_index_last_plays_while_downloading() {
    decodes_while_downloading("tone-440hz-cues-last.webm", 3_000);
}

/// Every seek lands where it was asked, in all three of YouTube's layouts: what's left to
/// decode after it is the rest of the song.
#[test]
fn seeks_land_where_asked() {
    for fixture in [
        "tone-440hz-dash.m4a",
        "tone-440hz-dash.webm",
        "tone-440hz-cues-last.webm",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture);
        let mut decoder = Decoder::open(&path).unwrap();
        // Backwards as well as forwards, through the same decoder.
        for ms in [2_250, 500, 1_250, 2_750, 125] {
            let rate = u64::from(decoder.sample_rate());
            let at = decoder.seek(ms).unwrap() * 1000 / rate;
            assert!(
                at.abs_diff(ms) <= 50,
                "{fixture}: asked {ms} ms, at {at} ms"
            );
            let mut frames = 0;
            while let Some(block) = decoder.next_block().unwrap() {
                frames += block.len() / 2;
            }
            let left = frames as u64 * 1000 / rate;
            assert!(
                left.abs_diff(3_000 - ms) <= 60,
                "{fixture}: after a seek to {ms} ms, {left} ms were left"
            );
        }
    }
}

#[test]
fn a_crossfade_overlaps_the_songs() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    write_tone(&a, RATE, 0, 48_000);
    write_tone(&b, RATE, 7, 48_000);

    let (engine, mut renderer, events) = engine(RATE);
    engine.set_crossfade(500);
    engine.load(source(1, a), 0, true);
    engine.set_next(1, Some(source(2, b)));
    let out = render_all(&mut renderer);

    // The fade starts at the first decoded block within half a second of the end, so it can
    // be a block shorter.
    let frames = out.len() / 2;
    assert!(
        (72_000..72_000 + 2_048).contains(&frames),
        "the last half second of the first song lies under the second: {frames} frames"
    );
    // The curves are smooth: no click where the fade starts or ends.
    let step = largest_step(&out);
    assert!(step < 0.05, "the fade clicked: largest step {step}");
    assert!(wait_for(&events, |e| *e == EngineEvent::TrackStarted { id: 2 }));
    assert!(wait_for(&events, |e| *e == EngineEvent::Ended { id: 2 }));
}

#[test]
fn songs_from_one_album_never_crossfade() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    write_tone(&a, RATE, 0, 24_000);
    write_tone(&b, RATE, 24_000, 24_000);
    let on_album = |id, path| TrackSource {
        album: Some("Live at the Hall".into()),
        ..source(id, path)
    };

    let (engine, mut renderer, _events) = engine(RATE);
    engine.set_crossfade(500);
    engine.load(on_album(1, a), 0, true);
    engine.set_next(1, Some(on_album(2, b)));
    let out = render_all(&mut renderer);

    assert_eq!(
        out.len() / 2,
        48_000,
        "the album runs on without a gap or overlap"
    );
    assert!(largest_step(&out) < 0.02);
}

/// A seek into a song's last moments, or past its end, leaves only what is left of the song:
/// WebM indexes don't cover the last seconds, and a failed seek must not start the song over.
#[test]
fn seeks_at_the_end_leave_nothing_more() {
    for fixture in [
        "tone-440hz-dash.m4a",
        "tone-440hz-dash.webm",
        "tone-440hz-cues-last.webm",
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures")
            .join(fixture);
        for ms in [2_950, 3_000, 3_500, 60_000] {
            let mut decoder = Decoder::open(&path).unwrap();
            decoder.seek(ms).unwrap();
            let rate = u64::from(decoder.sample_rate());
            let mut frames = 0;
            while let Some(block) = decoder.next_block().unwrap() {
                frames += block.len() / 2;
            }
            let left = frames as u64 * 1000 / rate;
            assert!(
                left <= 3_000u64.saturating_sub(ms) + 60,
                "{fixture}: after a seek to {ms} ms, {left} ms were left"
            );
        }
    }
}

#[test]
fn a_seek_past_the_end_moves_on_to_the_next_song() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    write_tone(&a, RATE, 0, RATE as u64);
    write_tone(&b, RATE, 0, RATE as u64 / 2);

    let (engine, mut renderer, events) = engine(RATE);
    engine.load(source(1, a), 0, true);
    engine.set_next(1, Some(source(2, b)));
    let mut block = vec![0.0f32; 512 * 2];
    renderer.render_waiting(&mut block, 2, Duration::from_millis(500));
    engine.seek(5_000);
    std::thread::sleep(Duration::from_millis(100));
    let out = render_all(&mut renderer);
    assert_eq!(
        out.len() / 2,
        RATE as usize / 2,
        "only the next song is left"
    );
    assert!(wait_for(&events, |e| *e == EngineEvent::TrackStarted { id: 2 }));
    assert!(wait_for(&events, |e| *e == EngineEvent::Ended { id: 2 }));
}
