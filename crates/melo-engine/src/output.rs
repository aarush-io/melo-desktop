//! Opens the default output device with cpal and keeps it open, reopening it after errors.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{DeviceId, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use crossbeam_channel::{Sender, bounded};

use crate::render::Renderer;
use crate::shared::Shared;
use crate::worker::Cmd;
use crate::{EngineEvent, EventSink};

/// Keeps the output thread alive; dropping it closes the device.
pub(crate) struct OutputHandle {
    open: Arc<AtomicBool>,
    _stop: Sender<()>,
}

/// How the device is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Through the system mixer, at the device's own rate.
    Shared,
    /// Bit-perfect, at this rate.
    Exclusive(u32),
}

/// An open device stream of either kind.
enum Open {
    Shared(#[allow(dead_code)] Stream),
    #[cfg(windows)]
    Exclusive(#[allow(dead_code)] crate::exclusive::ExclusiveStream),
}

/// A device stream on a thread of its own. Windows sets up each thread's audio (COM) state once,
/// so a fresh thread for every open has no history from the last one. Dropping this closes the
/// stream and ends the thread.
struct Holder {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Holder {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl OutputHandle {
    pub fn spawn(
        template: Renderer,
        shared: Arc<Shared>,
        cmd: Sender<Cmd>,
        events: EventSink,
    ) -> Self {
        let open = Arc::new(AtomicBool::new(false));
        let (stop_tx, stop_rx) = bounded::<()>(0);
        let thread_open = open.clone();
        std::thread::Builder::new()
            .name("melo-output".into())
            .spawn(move || {
                let failed = Arc::new(AtomicBool::new(false));
                let mut stream: Option<(Holder, Mode)> = None;
                let mut reported = false;
                // Whether a device has been open since the start, and since when this one has
                // been missing: a device that comes back within moments (earbuds connecting)
                // is not worth an error.
                let mut had_output = false;
                let mut missing_since: Option<Instant> = None;
                // Rates the device wouldn't take exclusively, until bit-perfect is turned
                // off and on again.
                let mut refused: Vec<u32> = Vec::new();
                // Set when bit-perfect output broke while playing; the mixer plays on until
                // bit-perfect is turned off and on again.
                let mut broken = false;
                let mut wanted_before = false;
                // The device opened directly, when the one that follows the system's choice
                // wouldn't open. The stream stays on it, so a change of choice is watched for.
                let mut pinned: Option<DeviceId> = None;
                loop {
                    let wanted = shared.exclusive.load(Ordering::Relaxed);
                    if wanted && !wanted_before {
                        refused.clear();
                        broken = false;
                    }
                    wanted_before = wanted;
                    let moved = pinned.is_some() && pinned != default_device_id();
                    let dropped = failed.swap(false, Ordering::AcqRel) || moved;
                    if dropped && matches!(stream, Some((_, Mode::Exclusive(_)))) {
                        broken = true;
                        tracing::warn!("bit-perfect output broke while playing; using the mixer");
                        events(EngineEvent::OutputError {
                            message: "Bit-perfect output stopped working on this device, so Melo is playing the usual way. Turn bit-perfect off and on to try again.".into(),
                        });
                    }
                    let mode = desired_mode(&shared, wanted && !broken, &refused);
                    let changed = stream.as_ref().is_some_and(|(_, m)| *m != mode);
                    if stream.is_none() || changed || dropped {
                        stream = None;
                        pinned = None;
                        thread_open.store(false, Ordering::Release);
                        shared.exclusive_open.store(false, Ordering::Release);
                        match open_mode(mode, &template, &failed) {
                            Ok((s, rate, direct)) => {
                                tracing::info!(rate, ?mode, "audio output open");
                                pinned = direct;
                                if let Some(since) = missing_since {
                                    tracing::info!(after = ?since.elapsed(), "audio output is back");
                                }
                                if rate != shared.out_rate.load(Ordering::Relaxed) {
                                    let _ = cmd.send(Cmd::OutputRate(rate));
                                }
                                shared
                                    .exclusive_open
                                    .store(matches!(mode, Mode::Exclusive(_)), Ordering::Release);
                                stream = Some((s, mode));
                                thread_open.store(true, Ordering::Release);
                                reported = false;
                                had_output = true;
                                missing_since = None;
                            }
                            Err(e) => {
                                if let Mode::Exclusive(rate) = mode {
                                    // Play on through the mixer instead, and say why once.
                                    tracing::warn!(rate, error = %e, "no bit-perfect output at this rate");
                                    events(EngineEvent::OutputError {
                                        message: format!(
                                            "Bit-perfect output isn't available for this song ({e}). Playing it the usual way."
                                        ),
                                    });
                                    refused.push(rate);
                                    continue;
                                }
                                let since = *missing_since.get_or_insert_with(Instant::now);
                                if !reported && (!had_output || since.elapsed() >= RECONNECT_GRACE) {
                                    tracing::warn!(error = %e, "no audio output, will keep trying");
                                    events(EngineEvent::OutputError {
                                        message: e.to_string(),
                                    });
                                    reported = true;
                                } else if !reported {
                                    tracing::debug!(error = %e, "audio output not back yet");
                                }
                            }
                        }
                    }
                    // Wakes to reopen a failed device, and quickly while bit-perfect output
                    // follows each song's rate; ends when the engine drops.
                    let wait = if wanted && !broken {
                        Duration::from_millis(40)
                    } else if stream.is_none() {
                        Duration::from_millis(250)
                    } else {
                        Duration::from_secs(1)
                    };
                    match stop_rx.recv_timeout(wait) {
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                        _ => break,
                    }
                }
                thread_open.store(false, Ordering::Release);
                shared.exclusive_open.store(false, Ordering::Release);
            })
            .expect("could not start the output thread");
        Self {
            open,
            _stop: stop_tx,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }
}

/// Bit-perfect at the playing song's rate when that's asked for and the device took that rate
/// before; otherwise through the mixer.
fn desired_mode(shared: &Shared, wanted: bool, refused: &[u32]) -> Mode {
    if !wanted || !cfg!(windows) {
        return Mode::Shared;
    }
    let rate = match shared.track_rate.load(Ordering::Relaxed) {
        0 => shared.out_rate.load(Ordering::Relaxed),
        rate => rate,
    };
    if refused.contains(&rate) {
        Mode::Shared
    } else {
        Mode::Exclusive(rate)
    }
}

/// How long a missing device may stay missing before Melo says so.
const RECONNECT_GRACE: Duration = Duration::from_secs(4);

/// Opens the device on a thread of its own and waits to hear how it went.
fn open_mode(
    mode: Mode,
    template: &Renderer,
    failed: &Arc<AtomicBool>,
) -> Result<(Holder, u32, Option<DeviceId>), crate::Error> {
    let renderer = template.fork();
    let failed = failed.clone();
    let (result_tx, result_rx) = bounded::<Result<(u32, Option<DeviceId>), crate::Error>>(1);
    let (stop_tx, stop_rx) = bounded::<()>(0);
    let thread = std::thread::Builder::new()
        .name("melo-stream".into())
        .spawn(move || match open_here(mode, renderer, failed) {
            Ok((open, rate, direct)) => {
                let _ = result_tx.send(Ok((rate, direct)));
                // Holds the stream open until the holder is dropped.
                let _open = open;
                let _ = stop_rx.recv();
            }
            Err(e) => {
                let _ = result_tx.send(Err(e));
            }
        })
        .map_err(|e| crate::Error::Output(e.to_string()))?;
    let holder = Holder {
        stop: Some(stop_tx),
        thread: Some(thread),
    };
    match result_rx.recv() {
        Ok(Ok((rate, direct))) => Ok((holder, rate, direct)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(crate::Error::Output("the audio thread stopped".into())),
    }
}

fn open_here(
    mode: Mode,
    renderer: Renderer,
    failed: Arc<AtomicBool>,
) -> Result<(Open, u32, Option<DeviceId>), crate::Error> {
    match mode {
        Mode::Shared => {
            open_shared(renderer, failed).map(|(s, rate, direct)| (Open::Shared(s), rate, direct))
        }
        #[cfg(windows)]
        Mode::Exclusive(rate) => {
            crate::exclusive::open(rate, renderer, failed).map(|s| (Open::Exclusive(s), rate, None))
        }
        #[cfg(not(windows))]
        Mode::Exclusive(_) => Err(crate::Error::Output(
            "bit-perfect output is only on Windows for now".into(),
        )),
    }
}

/// Opens the default device through the mixer. Windows can refuse the way of opening it that
/// follows the system's choice of device ("Cannot change thread mode after it is set") for a
/// while after that choice changes, as when earbuds connect. The chosen device is then opened
/// directly, and its id returned.
fn open_shared(
    renderer: Renderer,
    failed: Arc<AtomicBool>,
) -> Result<(Stream, u32, Option<DeviceId>), crate::Error> {
    // Before cpal can pick the other mode for this thread: Windows' activation expects this one.
    // It fails only if a mode is set already, which a new thread has not.
    #[cfg(windows)]
    let _ = wasapi::initialize_mta();
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| crate::Error::Output("no output device found".into()))?;
    let error = match open_stream(&device, renderer.fork(), failed.clone()) {
        Ok((stream, rate)) => return Ok((stream, rate, None)),
        Err(e) => e,
    };
    if cfg!(windows) {
        let id = default_device_id();
        let direct = host
            .output_devices()
            .ok()
            .and_then(|mut all| all.find(|d| d.id().ok() == id));
        if let (Some(id), Some(direct)) = (id, direct)
            && let Ok((stream, rate)) = open_stream(&direct, renderer, failed)
        {
            tracing::warn!(error = %error, "opened the audio device directly instead");
            return Ok((stream, rate, Some(id)));
        }
    }
    Err(error)
}

/// The device the system plays through now.
fn default_device_id() -> Option<DeviceId> {
    cpal::default_host().default_output_device()?.id().ok()
}

fn open_stream(
    device: &cpal::Device,
    renderer: Renderer,
    failed: Arc<AtomicBool>,
) -> Result<(Stream, u32), crate::Error> {
    let supported = device
        .default_output_config()
        .map_err(|e| crate::Error::Output(e.to_string()))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let rate = config.sample_rate;
    let stream = match format {
        SampleFormat::F32 => build::<f32>(device, config, renderer, failed),
        SampleFormat::I16 => build::<i16>(device, config, renderer, failed),
        SampleFormat::I32 => build::<i32>(device, config, renderer, failed),
        SampleFormat::U16 => build::<u16>(device, config, renderer, failed),
        SampleFormat::F64 => build::<f64>(device, config, renderer, failed),
        other => {
            return Err(crate::Error::Output(format!(
                "sample format {other} is not supported"
            )));
        }
    }?;
    stream
        .play()
        .map_err(|e| crate::Error::Output(e.to_string()))?;
    Ok((stream, rate))
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    mut renderer: Renderer,
    failed: Arc<AtomicBool>,
) -> Result<Stream, crate::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels);
    let mut scratch: Vec<f32> = vec![0.0; 8192 * channels];
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                if scratch.len() < data.len() {
                    scratch.resize(data.len(), 0.0);
                }
                let buf = &mut scratch[..data.len()];
                renderer.render(buf, channels);
                for (out, &s) in data.iter_mut().zip(buf.iter()) {
                    *out = T::from_sample(s);
                }
            },
            move |err| match err.kind() {
                cpal::ErrorKind::Xrun => tracing::debug!("audio output underrun"),
                _ => {
                    tracing::warn!(error = %err, "audio output failed, reopening");
                    failed.store(true, Ordering::Release);
                }
            },
            None,
        )
        .map_err(|e| crate::Error::Output(e.to_string()))
}
