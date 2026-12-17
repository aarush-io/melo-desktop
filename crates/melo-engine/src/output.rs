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
                let mut stream: Option<Stream> = None;
                let mut reported = false;
                loop {
                    if stream.is_none() || failed.swap(false, Ordering::AcqRel) {
                        stream = None;
                        thread_open.store(false, Ordering::Release);
                        match open_stream(template.fork(), failed.clone()) {
                            Ok((s, rate)) => {
                                tracing::info!(rate, "audio output open");
                                if rate != shared.out_rate.load(Ordering::Relaxed) {
                                    let _ = cmd.send(Cmd::OutputRate(rate));
                                }
                                stream = Some(s);
                                thread_open.store(true, Ordering::Release);
                                reported = false;
                            }
                            Err(e) => {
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
                    // Wakes once a second to reopen a failed device; ends when the engine drops.
                    match stop_rx.recv_timeout(Duration::from_secs(1)) {
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                        _ => break,
                    }
                }
                thread_open.store(false, Ordering::Release);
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
