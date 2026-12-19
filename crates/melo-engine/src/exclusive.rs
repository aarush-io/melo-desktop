//! Bit-perfect output on Windows: the device opened in WASAPI exclusive mode at the track's
//! own sample rate, so Windows' mixer never touches the samples.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use wasapi::{
    DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat, calculate_period_100ns,
    initialize_mta,
};

use crate::render::Renderer;

/// Formats tried, best first: 24 bits in a 32-bit container is what most DACs take, and holds
/// 16- and 24-bit music exactly.
const FORMATS: [(usize, usize, SampleType); 4] = [
    (32, 24, SampleType::Int),
    (24, 24, SampleType::Int),
    (32, 32, SampleType::Int),
    (16, 16, SampleType::Int),
];

/// An exclusive stream, running on its own thread until dropped.
pub(crate) struct ExclusiveStream {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for ExclusiveStream {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Opens the default device exclusively at `rate`. `failed` is set if the stream stops later.
pub(crate) fn open(
    rate: u32,
    mut renderer: Renderer,
    failed: Arc<AtomicBool>,
) -> Result<ExclusiveStream, crate::Error> {
    let (ready_tx, ready_rx) = crossbeam_channel::bounded::<Result<(), String>>(1);
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = stop.clone();
    let thread = std::thread::Builder::new()
        .name("melo-exclusive".into())
        .spawn(move || {
            let started = match start(rate) {
                Ok(started) => started,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let _ = ready_tx.send(Ok(()));
            if let Err(e) = run(started, &mut renderer, &thread_stop) {
                tracing::warn!(error = %e, "bit-perfect output stopped");
                failed.store(true, Ordering::Release);
            }
        })
        .map_err(|e| crate::Error::Output(e.to_string()))?;
    match ready_rx.recv() {
        Ok(Ok(())) => Ok(ExclusiveStream {
            stop,
            thread: Some(thread),
        }),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(crate::Error::Output(e))
        }
        Err(_) => Err(crate::Error::Output("the output thread ended".into())),
    }
}

struct Started {
    client: wasapi::AudioClient,
    render: wasapi::AudioRenderClient,
    /// How often the device takes audio.
    period: Duration,
    format: WaveFormat,
}

/// How much audio the device's buffer holds. Timer-driven exclusive mode needs a buffer
/// longer than the device period; this is long enough to ride out a busy moment.
const BUFFER_HNS: i64 = 1_000_000; // 100 ms

/// How long the device may take nothing before the stream counts as stuck.
const STALL: Duration = Duration::from_secs(2);

fn start(rate: u32) -> Result<Started, String> {
    let text = |e: wasapi::WasapiError| e.to_string();
    initialize_mta().ok().map_err(|e| e.to_string())?;
    let device = DeviceEnumerator::new()
        .map_err(text)?
        .get_default_device(Direction::Render)
        .map_err(text)?;
    let mut client = device.get_iaudioclient().map_err(text)?;
    let format = FORMATS
        .iter()
        .find_map(|(bits, valid, kind)| {
            let wanted = WaveFormat::new(*bits, *valid, *kind, rate as usize, 2, None);
            client.is_supported_exclusive_with_quirks(&wanted).ok()
        })
        .ok_or_else(|| format!("the device can't play {rate} Hz exclusively"))?;
    let (default_period, _) = client.get_device_period().map_err(text)?;
    // Timer-driven rather than event-driven: many USB and HDMI drivers never signal the
    // event in exclusive mode, which looked like a device that stopped answering.
    let mode = StreamMode::PollingExclusive {
        period_hns: default_period,
        buffer_duration_hns: BUFFER_HNS,
    };
    if let Err(e) = client.initialize_client(&format, Direction::Render, mode, None) {
        // Some devices want the buffer lined up with their own size; ask again with that.
        let frames = client.get_buffer_size().map_err(text)?;
        let aligned = calculate_period_100ns(i64::from(frames), rate as i64);
        tracing::debug!(error = %e, aligned, "trying an aligned buffer");
        client = device.get_iaudioclient().map_err(text)?;
        let mode = StreamMode::PollingExclusive {
            period_hns: default_period,
            buffer_duration_hns: aligned,
        };
        client
            .initialize_client(&format, Direction::Render, mode, None)
            .map_err(text)?;
    }
    let render = client.get_audiorenderclient().map_err(text)?;
    let period = Duration::from_micros((default_period / 10).max(1000) as u64);
    Ok(Started {
        client,
        render,
        period,
        format,
    })
}

fn run(started: Started, renderer: &mut Renderer, stop: &AtomicBool) -> Result<(), String> {
    let text = |e: wasapi::WasapiError| e.to_string();
    let Started {
        client,
        render,
        period,
        format,
    } = started;
    let block_align = format.get_blockalign() as usize;
    let bytes = block_align / 2;
    let mut samples: Vec<f32> = Vec::new();
    let mut data: Vec<u8> = Vec::new();
    let mut fill = |frames: usize| -> Result<(), String> {
        samples.resize(frames * 2, 0.0);
        renderer.render(&mut samples, 2);
        data.resize(frames * block_align, 0);
        for (out, &s) in data.chunks_exact_mut(bytes).zip(samples.iter()) {
            write_sample(out, s);
        }
        render.write_to_device(&data, None).map_err(text)
    };
    fill(client.get_available_space_in_frames().map_err(text)? as usize)?;
    client.start_stream().map_err(text)?;
    tracing::info!(
        rate = format.get_samplespersec(),
        bits = format.get_validbitspersample(),
        period_ms = period.as_secs_f32() * 1000.0,
        "bit-perfect output open"
    );
    let mut last_taken = Instant::now();
    while !stop.load(Ordering::Acquire) {
        // Half a period keeps the buffer topped up well before it runs dry.
        std::thread::sleep(period / 2);
        let frames = client.get_available_space_in_frames().map_err(text)? as usize;
        if frames > 0 {
            fill(frames)?;
            last_taken = Instant::now();
        } else if last_taken.elapsed() > STALL {
            let _ = client.stop_stream();
            return Err("the device stopped taking audio".into());
        }
    }
    let _ = client.stop_stream();
    Ok(())
}

/// Writes one sample as little-endian integer of `out.len()` bytes, left-aligned the way
/// WASAPI expects. Music read at 16 or 24 bits comes back out exactly.
fn write_sample(out: &mut [u8], s: f32) {
    let full = (f64::from(s.clamp(-1.0, 1.0)) * 2_147_483_648.0)
        .round()
        .clamp(-2_147_483_648.0, 2_147_483_647.0) as i32;
    let bytes = full.to_le_bytes();
    // The top bytes of the 32-bit value hold the sample, whatever the container's width.
    let skip = 4 - out.len();
    out.copy_from_slice(&bytes[skip..]);
}
