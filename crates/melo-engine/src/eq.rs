//! A ten-band graphic equalizer, run on the audio thread so a change is heard at once.
//!
//! The control side writes the bands into [`EqControl`], a set of atomics. The renderer's
//! [`Equalizer`] sees the version change and recomputes its filters, without allocating, and
//! keeps the filters' state so the sound doesn't click.

use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};

/// The centre of each band, in Hz.
pub const EQ_BANDS_HZ: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
/// How far a band or the preamp can go either way, in dB.
pub const EQ_MAX_DB: f32 = 12.0;
/// One octave wide.
const Q: f64 = std::f64::consts::SQRT_2;

/// Equalizer settings, in dB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EqSettings {
    pub preamp_db: f32,
    pub gains_db: [f32; 10],
}

/// What the control side sets and the audio thread reads.
pub(crate) struct EqControl {
    enabled: AtomicBool,
    /// Hundredths of a dB.
    preamp: AtomicI32,
    gains: [AtomicI32; 10],
    version: AtomicU64,
}

impl EqControl {
    pub fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            preamp: AtomicI32::new(0),
            gains: Default::default(),
            version: AtomicU64::new(0),
        }
    }

    pub fn set(&self, eq: Option<EqSettings>) {
        let hundredths = |db: f32| (db.clamp(-EQ_MAX_DB, EQ_MAX_DB) * 100.0).round() as i32;
        match eq {
            Some(eq) => {
                self.preamp
                    .store(hundredths(eq.preamp_db), Ordering::Relaxed);
                for (band, db) in self.gains.iter().zip(eq.gains_db) {
                    band.store(hundredths(db), Ordering::Relaxed);
                }
                self.enabled.store(true, Ordering::Relaxed);
            }
            None => self.enabled.store(false, Ordering::Relaxed),
        }
        self.version.fetch_add(1, Ordering::Release);
    }

    fn read(&self) -> Option<EqSettings> {
        if !self.enabled.load(Ordering::Relaxed) {
            return None;
        }
        let db = |a: &AtomicI32| a.load(Ordering::Relaxed) as f32 / 100.0;
        let mut gains_db = [0.0; 10];
        for (g, band) in gains_db.iter_mut().zip(&self.gains) {
            *g = db(band);
        }
        Some(EqSettings {
            preamp_db: db(&self.preamp),
            gains_db,
        })
    }

    fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }
}

/// One second-order filter, transposed direct form II, in double precision so the lowest
/// band stays clean at high sample rates.
#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    /// State per channel.
    z: [[f64; 2]; 2],
}

#[derive(Debug, Clone, Copy)]
enum Shape {
    LowShelf,
    Peak,
    HighShelf,
}

impl Biquad {
    /// Robert Bristow-Johnson's cookbook filters.
    fn set(&mut self, shape: Shape, hz: f64, gain_db: f64, rate: f64) {
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * (hz / rate).min(0.49);
        let (sin, cos) = w0.sin_cos();
        let (b0, b1, b2, a0, a1, a2) = match shape {
            Shape::Peak => {
                let alpha = sin / (2.0 * Q);
                (
                    1.0 + alpha * a,
                    -2.0 * cos,
                    1.0 - alpha * a,
                    1.0 + alpha / a,
                    -2.0 * cos,
                    1.0 - alpha / a,
                )
            }
            Shape::LowShelf | Shape::HighShelf => {
                // Shelf slope 1.
                let alpha = sin / 2.0 * 2f64.sqrt();
                let root = 2.0 * a.sqrt() * alpha;
                let sign = if matches!(shape, Shape::LowShelf) {
                    1.0
                } else {
                    -1.0
                };
                let (ap, am) = (a + 1.0, a - 1.0);
                (
                    a * (ap - sign * am * cos + root),
                    sign * 2.0 * a * (am - sign * ap * cos),
                    a * (ap - sign * am * cos - root),
                    ap + sign * am * cos + root,
                    -sign * 2.0 * (am + sign * ap * cos),
                    ap + sign * am * cos - root,
                )
            }
        };
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    #[inline]
    fn run(&mut self, channel: usize, x: f64) -> f64 {
        let z = &mut self.z[channel];
        let y = self.b0 * x + z[0];
        z[0] = self.b1 * x - self.a1 * y + z[1];
        z[1] = self.b2 * x - self.a2 * y;
        y
    }
}

/// The audio thread's equalizer.
pub(crate) struct Equalizer {
    filters: [Biquad; 10],
    /// Bands set to 0 dB are skipped.
    active: [bool; 10],
    gain: f32,
    on: bool,
    version: u64,
    rate: u32,
}

impl Equalizer {
    pub fn new() -> Self {
        Self {
            filters: [Biquad::default(); 10],
            active: [false; 10],
            gain: 1.0,
            on: false,
            version: u64::MAX,
            rate: 0,
        }
    }

    /// Picks up new settings or a new sample rate. Cheap when nothing changed.
    pub fn update(&mut self, control: &EqControl, rate: u32) {
        let version = control.version();
        if version == self.version && rate == self.rate {
            return;
        }
        self.version = version;
        let rate_changed = rate != self.rate;
        self.rate = rate;
        let Some(eq) = control.read() else {
            self.on = false;
            return;
        };
        if !self.on || rate_changed {
            // Start clean, so old state from other settings can't pop.
            for f in &mut self.filters {
                f.z = [[0.0; 2]; 2];
            }
        }
        self.on = true;
        for (i, (filter, db)) in self.filters.iter_mut().zip(eq.gains_db).enumerate() {
            let shape = match i {
                0 => Shape::LowShelf,
                9 => Shape::HighShelf,
                _ => Shape::Peak,
            };
            self.active[i] = db.abs() >= 0.05;
            filter.set(
                shape,
                f64::from(EQ_BANDS_HZ[i]),
                f64::from(db),
                f64::from(rate),
            );
        }
        // Room for the loudest boost, so boosting doesn't clip.
        let boost = eq.gains_db.iter().copied().fold(0.0f32, f32::max);
        self.gain = 10f32.powf((eq.preamp_db - boost) / 20.0);
    }

    /// Runs one stereo frame through the bands.
    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.on {
            return (l, r);
        }
        let (mut l, mut r) = (f64::from(l * self.gain), f64::from(r * self.gain));
        for (filter, active) in self.filters.iter_mut().zip(self.active) {
            if active {
                l = filter.run(0, l);
                r = filter.run(1, r);
            }
        }
        (l as f32, r as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level a sine at `hz` comes out at, in dB.
    fn response(eq: EqSettings, hz: f32) -> f32 {
        let control = EqControl::new();
        control.set(Some(eq));
        let mut e = Equalizer::new();
        let rate = 48_000;
        e.update(&control, rate);
        let mut peak = 0.0f32;
        for n in 0..rate {
            let x = (2.0 * std::f32::consts::PI * hz * n as f32 / rate as f32).sin() * 0.25;
            let (l, _) = e.process(x, x);
            // After the filters settle.
            if n > rate / 2 {
                peak = peak.max(l.abs());
            }
        }
        20.0 * (peak / 0.25).log10()
    }

    fn flat() -> EqSettings {
        EqSettings {
            preamp_db: 0.0,
            gains_db: [0.0; 10],
        }
    }

    #[test]
    fn flat_changes_nothing() {
        for hz in [50.0, 1000.0, 10_000.0] {
            assert!(response(flat(), hz).abs() < 0.1, "{hz} Hz");
        }
    }

    #[test]
    fn a_band_moves_its_own_frequencies() {
        let mut cut = flat();
        cut.gains_db[5] = -6.0;
        assert!((response(cut, 1000.0) + 6.0).abs() < 0.5);
        assert!(response(cut, 125.0).abs() < 0.5);
        // 12 kHz: four samples a cycle, so the measured peak is the true one.
        assert!(response(cut, 12_000.0).abs() < 0.5);
    }

    #[test]
    fn a_boost_is_made_room_for_and_never_clips() {
        let mut bass = flat();
        bass.gains_db[0] = 9.0;
        bass.gains_db[1] = 9.0;
        // The headroom takes the boost back off, so the loudest band ends near 0 dB.
        assert!(response(bass, 40.0) < 0.5);
        assert!((response(bass, 4000.0) + 9.0).abs() < 0.5);
    }

    #[test]
    fn the_preamp_is_heard_everywhere() {
        let quieter = EqSettings {
            preamp_db: -3.0,
            gains_db: [0.0; 10],
        };
        for hz in [100.0, 3000.0] {
            assert!((response(quieter, hz) + 3.0).abs() < 0.2, "{hz} Hz");
        }
    }

    #[test]
    fn off_is_a_straight_wire() {
        let control = EqControl::new();
        let mut e = Equalizer::new();
        e.update(&control, 44_100);
        assert_eq!(e.process(0.5, -0.25), (0.5, -0.25));
    }
}
