//! This device's offset from the Together server's clock.
//!
//! Everything a room shares is on the server's timeline, so this is what lets a device be in
//! time at all. The method is NTP's over one WebSocket: each ping is stamped on the way out and
//! the pong carries the server's own reading.
//!
//! ```text
//! offset    = serverMs - (t0 + t1) / 2
//! roundTrip = t1 - t0
//! ```
//!
//! The error is at most half the round trip, so the sample with the smallest round trip wins
//! rather than the newest or an average: one ping delayed behind a busy network would be off
//! by hundreds of milliseconds, and averaging would fold that in.
//!
//! The local half is monotonic. The wall clock is stepped by the network, the user or daylight
//! saving, and every step would move this device's playhead.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Instant;

/// How many samples are kept.
const WINDOW: usize = 12;
/// Samples older than this are passed over, so the offset follows slow drift between clocks.
const SAMPLE_TTL_MS: i64 = 120_000;

#[derive(Debug, Clone, Copy)]
struct Sample {
    offset_ms: i64,
    round_trip_ms: i64,
    taken_at_ms: i64,
}

#[derive(Debug, Default)]
struct Inner {
    samples: VecDeque<Sample>,
    offset_ms: Option<i64>,
    round_trip_ms: i64,
}

/// The server's clock, read from here. Shared between the socket thread and the player.
#[derive(Debug)]
pub struct ServerClock {
    start: Instant,
    inner: Mutex<Inner>,
}

impl Default for ServerClock {
    fn default() -> Self {
        Self::new()
    }
}

impl ServerClock {
    pub fn new() -> Self {
        Self {
            start: Instant::now(),
            inner: Mutex::new(Inner::default()),
        }
    }

    /// This device's monotonic reading, for stamping a ping.
    pub fn now_ms(&self) -> i64 {
        self.start.elapsed().as_millis() as i64
    }

    /// Takes in one round trip: the local time the ping left, the server's reading in the pong,
    /// and the local time the pong arrived.
    pub fn record(&self, sent_at_ms: i64, server_ms: i64, received_at_ms: i64) {
        let mut inner = self.lock();
        let round_trip = (received_at_ms - sent_at_ms).max(0);
        let midpoint = sent_at_ms + round_trip / 2;
        inner.samples.push_back(Sample {
            offset_ms: server_ms - midpoint,
            round_trip_ms: round_trip,
            taken_at_ms: received_at_ms,
        });
        while inner.samples.len() > WINDOW {
            inner.samples.pop_front();
        }
        // Old samples go first, or one lucky early round trip would pin the offset for the
        // whole session while the two clocks drift apart.
        let cutoff = received_at_ms - SAMPLE_TTL_MS;
        let fresh = inner.samples.iter().filter(|s| s.taken_at_ms >= cutoff);
        let best = fresh
            .min_by_key(|s| s.round_trip_ms)
            .or_else(|| inner.samples.iter().min_by_key(|s| s.round_trip_ms))
            .copied();
        if let Some(best) = best {
            inner.offset_ms = Some(best.offset_ms);
            inner.round_trip_ms = best.round_trip_ms;
        }
    }

    /// The server's clock now. `None` until the first pong lands.
    pub fn server_now_ms(&self) -> Option<i64> {
        self.server_at(self.now_ms())
    }

    /// The server's clock at a local reading.
    pub fn server_at(&self, local_ms: i64) -> Option<i64> {
        self.lock().offset_ms.map(|offset| local_ms + offset)
    }

    /// True once at least one round trip has completed.
    pub fn synced(&self) -> bool {
        self.lock().offset_ms.is_some()
    }

    /// The round trip of the sample in use.
    pub fn round_trip_ms(&self) -> i64 {
        self.lock().round_trip_ms
    }

    /// Forgets every sample: after a reconnect the offset has not been measured since.
    pub fn reset(&self) {
        *self.lock() = Inner::default();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_offset_comes_from_the_midpoint_of_the_round_trip() {
        let clock = ServerClock::new();
        assert!(!clock.synced());
        // Sent at 1000, the server read 50_100, back at 1200: midpoint 1100.
        clock.record(1000, 50_100, 1200);
        assert_eq!(clock.server_at(2000), Some(51_000));
        assert_eq!(clock.round_trip_ms(), 200);
    }

    #[test]
    fn the_quickest_round_trip_wins() {
        let clock = ServerClock::new();
        clock.record(0, 10_050, 100);
        // A slow one whose midpoint guess is 400 ms off.
        clock.record(1000, 11_900, 2000);
        assert_eq!(clock.server_at(0), Some(10_000));
        clock.record(3000, 13_010, 3020);
        assert_eq!(clock.server_at(0), Some(10_000));
        assert_eq!(clock.round_trip_ms(), 20);
    }

    #[test]
    fn stale_samples_give_way_to_fresh_ones() {
        let clock = ServerClock::new();
        clock.record(0, 10_005, 10);
        // Two minutes on, the clocks have drifted by 30 ms; the old quick sample is passed over.
        clock.record(130_000, 140_080, 130_100);
        assert_eq!(clock.server_at(0), Some(10_030));
    }

    #[test]
    fn only_the_last_twelve_are_kept() {
        let clock = ServerClock::new();
        clock.record(0, 1_000, 2);
        for i in 1..=12 {
            let t = i * 1000;
            clock.record(t, t + 2_000 + 50, t + 100);
        }
        assert_eq!(clock.server_at(0), Some(2_000));
        clock.reset();
        assert_eq!(clock.server_now_ms(), None);
    }
}
