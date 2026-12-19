//! Plays files back to back through the engine, as a device would, and writes what it hears to a
//! WAV file. Handy for checking that an album joins without gaps:
//!
//! ```sh
//! cargo run -p melo-engine --example render -- out.wav 01.flac 02.flac 03.flac
//! ```

use std::path::PathBuf;
use std::time::Duration;

use melo_engine::{Engine, TrackSource};

fn main() {
    let mut args = std::env::args().skip(1);
    let out_path = PathBuf::from(args.next().expect("usage: render OUT.wav FILE..."));
    let files: Vec<PathBuf> = args.map(PathBuf::from).collect();
    let rate = 48_000;
    let (tx, rx) = crossbeam_channel::unbounded();
    let (engine, mut renderer) = Engine::start_manual(rate, move |e| {
        let _ = tx.send(e);
    });

    let source = |i: usize| TrackSource {
        id: i as i64,
        path: files[i].clone(),
        gain_db: 0.0,
        album: None,
    };
    engine.load(source(0), 0, true);
    if files.len() > 1 {
        engine.set_next(0, Some(source(1)));
    }

    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&out_path, spec).expect("could not write output");
    let mut block = vec![0.0f32; 1024 * 2];
    let mut total = 0usize;
    loop {
        let frames = renderer.render_waiting(&mut block, 2, Duration::from_millis(500));
        for s in &block[..frames * 2] {
            writer.write_sample(*s).unwrap();
        }
        total += frames;
        while let Ok(event) = rx.try_recv() {
            println!("{event:?}");
            if let melo_engine::EngineEvent::NextTaken { id } = event {
                let next = id as usize + 1;
                engine.set_next(id, (next < files.len()).then(|| source(next)));
            }
        }
        if frames == 0 {
            break;
        }
    }
    writer.finalize().unwrap();
    println!("{total} frames, {:.3} s", total as f64 / f64::from(rate));
}
