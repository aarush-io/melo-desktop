//! When a play counts as a listen.
//!
//! A song counts once it has been heard for half its length or four minutes, whichever comes
//! first, and only if it is longer than thirty seconds: the rule Last.fm sets for every client.
//! Only time actually heard counts, so pausing stops the clock and seeking ahead doesn't skip
//! it forward.

/// The counting rule.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// The share of the song to hear, from 0 to 1.
    pub share: f32,
    /// Heard this long counts whatever the length.
    pub max_secs: u32,
    /// Songs this short or shorter never count.
    pub min_duration_secs: u32,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            share: 0.5,
            max_secs: 240,
            min_duration_secs: 30,
        }
    }
}

/// A reading of the player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    /// The queue place playing, which changes even when the same song plays again.
    pub key: Option<i64>,
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub position_ms: u64,
    /// Whether sound is coming out.
    pub playing: bool,
}

/// One play of one song.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listen {
    pub artist: String,
    pub track: String,
    pub album: Option<String>,
    pub duration_secs: u32,
    /// When it started, in Unix seconds: what the services know the listen by.
    pub started_at_secs: i64,
}

/// What a reading leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Tell the services this is playing now.
    NowPlaying(Listen),
    /// The listen counts: queue it.
    Count(Listen),
}

#[derive(Debug)]
struct Current {
    key: i64,
    listen: Listen,
    announced: bool,
    counted: bool,
    heard_ms: u64,
    last_tick_ms: Option<i64>,
    last_position_ms: u64,
}

/// Follows the player and says when to announce and count.
#[derive(Debug, Default)]
pub struct Tracker {
    rules: Rules,
    current: Option<Current>,
}

impl Tracker {
    pub fn new(rules: Rules) -> Self {
        Self {
            rules,
            current: None,
        }
    }

    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
    }

    /// Takes a reading. `now_ms` is a monotonic clock; `wall_secs` is the Unix time.
    pub fn update(&mut self, reading: &Reading, now_ms: i64, wall_secs: i64) -> Vec<Outcome> {
        let mut out = Vec::new();
        let Some(key) = reading.key.filter(|_| !reading.title.trim().is_empty()) else {
            self.current = None;
            return out;
        };
        let replayed = self.current.as_ref().is_some_and(|c| {
            c.key == key
                && c.counted
                && reading.position_ms < 3_000
                && c.last_position_ms > reading.position_ms + 10_000
        });
        if replayed || self.current.as_ref().is_none_or(|c| c.key != key) {
            self.current = Some(Current {
                key,
                listen: Listen {
                    artist: reading.artist.trim().to_string(),
                    track: reading.title.trim().to_string(),
                    album: reading.album.clone().filter(|a| !a.trim().is_empty()),
                    duration_secs: (reading.duration_ms / 1000) as u32,
                    // Its start, less what already played: resuming mid-song still dates it.
                    started_at_secs: wall_secs - (reading.position_ms / 1000) as i64,
                },
                announced: false,
                counted: false,
                heard_ms: 0,
                last_tick_ms: None,
                last_position_ms: reading.position_ms,
            });
        }
        let rules = self.rules;
        let Some(current) = self.current.as_mut() else {
            return out;
        };
        // The length is often unknown until the song is fetched.
        if current.listen.duration_secs == 0 && reading.duration_ms > 0 {
            current.listen.duration_secs = (reading.duration_ms / 1000) as u32;
        }
        if let Some(last) = current.last_tick_ms {
            // A gap longer than a few seconds is the computer asleep, not listening.
            let gap = (now_ms - last).clamp(0, 5_000) as u64;
            current.heard_ms += gap;
        }
        current.last_tick_ms = reading.playing.then_some(now_ms);
        current.last_position_ms = reading.position_ms;
        if reading.playing && !current.announced {
            current.announced = true;
            out.push(Outcome::NowPlaying(current.listen.clone()));
        }
        let duration = u64::from(current.listen.duration_secs);
        if !current.counted && duration > u64::from(rules.min_duration_secs) {
            let share = (duration as f64 * 1000.0 * f64::from(rules.share.clamp(0.0, 1.0))) as u64;
            let needed = share.min(u64::from(rules.max_secs) * 1000);
            if current.heard_ms >= needed {
                current.counted = true;
                out.push(Outcome::Count(current.listen.clone()));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(key: i64, playing: bool, position_ms: u64, duration_ms: u64) -> Reading {
        Reading {
            key: Some(key),
            artist: "Arijit Singh".into(),
            title: "Kesariya".into(),
            album: Some("Brahmastra".into()),
            duration_ms,
            position_ms,
            playing,
        }
    }

    /// Plays for `secs` seconds in one-second readings and returns what was counted.
    fn play(
        t: &mut Tracker,
        key: i64,
        from_ms: &mut i64,
        secs: i64,
        duration_ms: u64,
    ) -> Vec<Outcome> {
        let mut out = Vec::new();
        for _ in 0..secs {
            *from_ms += 1000;
            out.extend(t.update(&reading(key, true, 0, duration_ms), *from_ms, 1_700_000_000));
        }
        out
    }

    fn counts(out: &[Outcome]) -> usize {
        out.iter()
            .filter(|o| matches!(o, Outcome::Count(_)))
            .count()
    }

    #[test]
    fn half_the_song_counts_once() {
        let mut t = Tracker::new(Rules::default());
        let mut now = 0;
        let first = t.update(&reading(1, true, 0, 200_000), now, 1_700_000_000);
        assert!(matches!(first[..], [Outcome::NowPlaying(_)]));
        assert_eq!(counts(&play(&mut t, 1, &mut now, 99, 200_000)), 0);
        assert_eq!(counts(&play(&mut t, 1, &mut now, 1, 200_000)), 1);
        assert_eq!(counts(&play(&mut t, 1, &mut now, 100, 200_000)), 0);
    }

    #[test]
    fn a_long_song_counts_after_four_minutes() {
        let mut t = Tracker::new(Rules::default());
        let mut now = 0;
        t.update(&reading(1, true, 0, 3_600_000), now, 0);
        assert_eq!(counts(&play(&mut t, 1, &mut now, 240, 3_600_000)), 1);
    }

    #[test]
    fn short_songs_and_paused_time_never_count() {
        let mut t = Tracker::new(Rules::default());
        let mut now = 0;
        t.update(&reading(1, true, 0, 25_000), now, 0);
        assert_eq!(counts(&play(&mut t, 1, &mut now, 25, 25_000)), 0);

        let mut t = Tracker::new(Rules::default());
        let mut now = 0;
        t.update(&reading(2, false, 0, 200_000), now, 0);
        for _ in 0..500 {
            now += 1000;
            assert!(t.update(&reading(2, false, 0, 200_000), now, 0).is_empty());
        }
    }

    #[test]
    fn seeking_ahead_does_not_skip_the_clock() {
        let mut t = Tracker::new(Rules::default());
        t.update(&reading(1, true, 0, 200_000), 0, 0);
        // Jumped to the last second right away: still only one second heard.
        let out = t.update(&reading(1, true, 199_000, 200_000), 1000, 0);
        assert_eq!(counts(&out), 0);
    }

    #[test]
    fn the_same_song_again_is_a_new_listen() {
        let mut t = Tracker::new(Rules::default());
        let mut now = 0;
        t.update(&reading(1, true, 0, 60_000), now, 1000);
        assert_eq!(counts(&play(&mut t, 1, &mut now, 30, 60_000)), 1);
        // Another queue place with the same song.
        let out = t.update(&reading(2, true, 0, 60_000), now, 2000);
        assert!(matches!(out[..], [Outcome::NowPlaying(_)]));
        assert_eq!(counts(&play(&mut t, 2, &mut now, 30, 60_000)), 1);
        // Repeat one: the same place, back at the start.
        t.update(&reading(2, true, 58_000, 60_000), now, 0);
        let out = t.update(&reading(2, true, 500, 60_000), now + 1000, 3000);
        assert!(matches!(out[..], [Outcome::NowPlaying(_)]));
    }

    #[test]
    fn the_start_is_dated_back_by_what_already_played() {
        let mut t = Tracker::new(Rules::default());
        let out = t.update(&reading(1, true, 30_000, 200_000), 0, 1_000_000);
        let Outcome::NowPlaying(l) = &out[0] else {
            panic!()
        };
        assert_eq!(l.started_at_secs, 999_970);
        assert_eq!(l.album.as_deref(), Some("Brahmastra"));
    }
}
