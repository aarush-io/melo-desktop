//! Opens the default output device with cpal and keeps it open, reopening it after errors.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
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
                let mut stream: Option<(Open, Mode)> = None;
                let mut reported = false;
                // Rates the device wouldn't take exclusively, until bit-perfect is turned
                // off and on again.
                let mut refused: Vec<u32> = Vec::new();
                // Set when bit-perfect output broke while playing; the mixer plays on until
                // bit-perfect is turned off and on again.
                let mut broken = false;
                let mut wanted_before = false;
                loop {
                    let wanted = shared.exclusive.load(Ordering::Relaxed);
                    if wanted && !wanted_before {
                        refused.clear();
                        broken = false;
                    }
                    wanted_before = wanted;
                    let dropped = failed.swap(false, Ordering::AcqRel);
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
                        thread_open.store(false, Ordering::Release);
                        shared.exclusive_open.store(false, Ordering::Release);
                        match open_mode(mode, &template, &failed) {
                            Ok((s, rate)) => {
                                tracing::info!(rate, ?mode, "audio output open");
                                if rate != shared.out_rate.load(Ordering::Relaxed) {
                                    let _ = cmd.send(Cmd::OutputRate(rate));
                                }
                                shared
                                    .exclusive_open
                                    .store(matches!(mode, Mode::Exclusive(_)), Ordering::Release);
                                stream = Some((s, mode));
                                thread_open.store(true, Ordering::Release);
                                reported = false;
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
                                if !reported {
                                    tracing::warn!(error = %e, "no audio output, will keep trying");
                                    events(EngineEvent::OutputError {
                                        message: e.to_string(),
                                    });
                                    reported = true;
                                }
                            }
                        }
                    }
                    // Wakes to reopen a failed device, and quickly while bit-perfect output
                    // follows each song's rate; ends when the engine drops.
                    let wait = if wanted && !broken {
                        Duration::from_millis(40)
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

fn open_mode(
    mode: Mode,
    template: &Renderer,
    failed: &Arc<AtomicBool>,
) -> Result<(Open, u32), crate::Error> {
    match mode {
        Mode::Shared => {
            open_stream(template.fork(), failed.clone()).map(|(s, rate)| (Open::Shared(s), rate))
        }
        #[cfg(windows)]
        Mode::Exclusive(rate) => crate::exclusive::open(rate, template.fork(), failed.clone())
            .map(|s| (Open::Exclusive(s), rate)),
        #[cfg(not(windows))]
        Mode::Exclusive(_) => Err(crate::Error::Output(
            "bit-perfect output is only on Windows for now".into(),
        )),
    }
}

fn open_stream(renderer: Renderer, failed: Arc<AtomicBool>) -> Result<(Stream, u32), crate::Error> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| crate::Error::Output("no output device found".into()))?;
    let supported = device
        .default_output_config()
        .map_err(|e| crate::Error::Output(e.to_string()))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let rate = config.sample_rate;
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, config, renderer, failed),
        SampleFormat::I16 => build::<i16>(&device, config, renderer, failed),
        SampleFormat::I32 => build::<i32>(&device, config, renderer, failed),
        SampleFormat::U16 => build::<u16>(&device, config, renderer, failed),
        SampleFormat::F64 => build::<f64>(&device, config, renderer, failed),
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
