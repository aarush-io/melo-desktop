//! Loudness measurement (EBU R128) and the gain that brings a track to Melo's target.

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

/// Melo plays everything at about the level streaming services use.
pub const TARGET_LUFS: f64 = -14.0;
/// ReplayGain tags are written against −18 LUFS.
const REPLAYGAIN_REFERENCE_LUFS: f64 = -18.0;
/// Quiet tracks are lifted by at most this much.
const MAX_BOOST_DB: f64 = 9.0;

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

/// The gain, in dB, that brings a track to [`TARGET_LUFS`] without clipping.
///
/// A ReplayGain track tag wins over a measurement, since the tagger saw the whole file.
pub fn normalization_gain_db(
    replaygain_db: Option<f32>,
    measured: Option<Loudness>,
    tag_peak: Option<f32>,
) -> f32 {
    let gain = match (replaygain_db, measured) {
        (Some(rg), _) => f64::from(rg) + (TARGET_LUFS - REPLAYGAIN_REFERENCE_LUFS),
        (None, Some(m)) if m.integrated_lufs.is_finite() => TARGET_LUFS - m.integrated_lufs,
        _ => return 0.0,
    };
    let mut gain = gain.min(MAX_BOOST_DB);
    let peak = tag_peak.or(measured.map(|m| m.peak)).filter(|p| *p > 0.0);
    if let Some(peak) = peak {
        let headroom = -20.0 * f64::from(peak).log10();
        gain = gain.min(headroom.max(0.0));
    }
    gain as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaygain_is_moved_to_our_target() {
        assert_eq!(normalization_gain_db(Some(-6.0), None, None), -2.0);
    }

    #[test]
    fn boost_stops_before_clipping() {
        let quiet = Loudness {
            integrated_lufs: -30.0,
            peak: 0.5,
        };
        let gain = normalization_gain_db(None, Some(quiet), None);
        assert!((gain - 6.0206).abs() < 0.01, "{gain}");
    }

    #[test]
    fn loud_tracks_come_down() {
        let loud = Loudness {
            integrated_lufs: -8.0,
            peak: 1.0,
        };
        assert_eq!(normalization_gain_db(None, Some(loud), None), -6.0);
    }

    #[test]
    fn nothing_known_means_no_change() {
        assert_eq!(normalization_gain_db(None, None, None), 0.0);
    }
}
