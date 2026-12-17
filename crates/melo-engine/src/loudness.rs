//! Loudness measurement (EBU R128). The gain it leads to is worked out in `melo-models`.

use std::path::Path;

use ebur128::{EbuR128, Mode};

use crate::decode::Decoder;

/// What a track measured at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Integrated loudness in LUFS.
    pub integrated_lufs: f64,
    /// Highest sample, 1.0 being full scale.
    pub peak: f32,
}

/// Decodes the whole file and measures it. Takes a fraction of the track's length.
pub fn analyze_loudness(path: &Path) -> Result<Loudness, crate::Error> {
    let mut decoder = Decoder::open(path)?;
    let mut meter = EbuR128::new(2, decoder.sample_rate(), Mode::I | Mode::SAMPLE_PEAK)
        .map_err(|e| crate::Error::Decode(e.to_string()))?;
    while let Some(block) = decoder.next_block()? {
        meter
            .add_frames_f32(block)
            .map_err(|e| crate::Error::Decode(e.to_string()))?;
    }
    let integrated_lufs = meter
        .loudness_global()
        .map_err(|e| crate::Error::Decode(e.to_string()))?;
    let peak = (0..2)
        .filter_map(|ch| meter.sample_peak(ch).ok())
        .fold(0.0f64, f64::max) as f32;
    Ok(Loudness {
        integrated_lufs,
        peak,
    })
}
