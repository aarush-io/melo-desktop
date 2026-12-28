//! When to look for songs like the listener's last one, so the music carries on once their
//! queue ends.

use std::time::{Duration, Instant};

use melo_models::{SimilarStatus, SimilarView, Track};

/// A lookup that failed is tried again after this long.
const RETRY_EVERY: Duration = Duration::from_secs(10);
/// Lookups in a row that bring nothing new before giving up on a song.
const EMPTY_LIMIT: u8 = 3;

/// What the listener allows, and what gets in the way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rules {
    pub on: bool,
    pub room: bool,
    pub offline: bool,
}

/// How the queue ends, as the player sees it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ending {
    pub playing: bool,
    /// Songs after the current one, similar ones included.
    pub left: usize,
    /// Similar songs waiting in the queue.
    pub similar: usize,
    pub repeat: bool,
    /// The sleep timer stops the music after this song.
    pub stops: bool,
    /// The song the listener added last, with its key in the queue.
    pub chosen: Option<(i64, Track)>,
    /// The last song in the queue, whoever added it.
    pub last: Option<(i64, Track)>,
}

/// Songs to look up: ones like `like`, or with a token, more of the same.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub like: Track,
    pub token: Option<String>,
    ticket: u64,
}

/// What to do now.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    /// Take the similar songs out of the queue.
    pub drop: bool,
    pub ask: Option<Ask>,
    pub view: SimilarView,
}

/// Decides when similar songs are looked up, and from which song.
#[derive(Debug, Default)]
pub struct Similar {
    /// The key of the listener's last song when this began.
    chosen: Option<i64>,
    /// The song asked about, and its key.
    seed: Option<(i64, Track)>,
    /// Brings more songs like `seed`.
    token: Option<String>,
    /// Whether `seed` was answered once.
    answered: bool,
    empty: u8,
    looking: bool,
    retry_at: Option<Instant>,
    /// Goes up when a lookup under way is no longer wanted.
    ticket: u64,
    /// The song those in the queue are like.
    like: Option<String>,
}

impl Similar {
    pub fn step(&mut self, now: Instant, rules: Rules, end: &Ending) -> Step {
        let off = if !rules.on {
            Some(SimilarStatus::Off)
        } else if rules.room {
            Some(SimilarStatus::Room)
        } else if rules.offline {
            Some(SimilarStatus::Offline)
        } else if end.repeat {
            Some(SimilarStatus::Repeat)
        } else {
            None
        };
        if let Some(status) = off {
            self.restart(None);
            return Step {
                drop: end.similar > 0,
                view: SimilarView { status, like: None },
                ask: None,
            };
        }
        let chosen = end.chosen.as_ref().map(|(k, _)| *k);
        if chosen != self.chosen {
            self.restart(chosen);
        }
        let ask = (end.playing && end.left <= 1 && !end.stops)
            .then(|| self.ask(now, end))
            .flatten();
        let status = if end.stops {
            SimilarStatus::Sleep
        } else if end.similar > 0 {
            SimilarStatus::Ready
        } else if self.looking {
            SimilarStatus::Looking
        } else if self.retry_at.is_some() {
            SimilarStatus::Failed
        } else if first_seed(end).is_none() && end.chosen.is_some() {
            SimilarStatus::File
        } else if self.empty >= EMPTY_LIMIT {
            SimilarStatus::Nothing
        } else {
            SimilarStatus::Waiting
        };
        let like = if status == SimilarStatus::Ready {
            self.like.clone()
        } else {
            first_seed(end).map(|(_, t)| t.title.clone())
        };
        Step {
            drop: false,
            ask,
            view: SimilarView { status, like },
        }
    }

    /// Whether the answer to `ask` is still wanted. Asked before its songs join the queue.
    pub fn wanted(&self, ask: &Ask) -> bool {
        self.looking && ask.ticket == self.ticket
    }

    /// Songs came: `added` of them were new to the queue.
    pub fn found(&mut self, ask: &Ask, added: usize, token: Option<String>) {
        if !self.wanted(ask) {
            return;
        }
        self.looking = false;
        self.retry_at = None;
        self.answered = true;
        self.token = token;
        if added > 0 {
            self.empty = 0;
            self.like = Some(ask.like.title.clone());
        } else {
            self.empty += 1;
        }
    }

    pub fn failed(&mut self, ask: &Ask, now: Instant) {
        if self.wanted(ask) {
            self.looking = false;
            self.retry_at = Some(now + RETRY_EVERY);
        }
    }

    fn restart(&mut self, chosen: Option<i64>) {
        *self = Self {
            chosen,
            ticket: self.ticket + 1,
            // Songs already in the queue stay, and are still like the same song.
            like: self.like.take(),
            ..Self::default()
        };
    }

    fn ask(&mut self, now: Instant, end: &Ending) -> Option<Ask> {
        if self.looking || self.empty >= EMPTY_LIMIT || self.retry_at.is_some_and(|at| now < at) {
            return None;
        }
        if self.seed.is_none() {
            self.seed = Some(first_seed(end)?.clone());
        } else if self.answered && self.token.is_none() {
            // No more songs like that one, so carry on from the last song in the queue.
            let next = end.last.as_ref().filter(|(_, t)| can_look_up(t));
            match next.filter(|(k, _)| self.seed.as_ref().is_none_or(|(s, _)| s != k)) {
                Some(next) => {
                    self.seed = Some(next.clone());
                    self.answered = false;
                }
                None => {
                    self.empty = EMPTY_LIMIT;
                    return None;
                }
            }
        }
        self.looking = true;
        self.retry_at = None;
        Some(Ask {
            like: self.seed.as_ref()?.1.clone(),
            token: self.token.clone(),
            ticket: self.ticket,
        })
    }
}

/// The song to start from: the one the listener added last, or when that is only a file, the
/// last similar song that played after it.
fn first_seed(end: &Ending) -> Option<&(i64, Track)> {
    [&end.chosen, &end.last]
        .into_iter()
        .flatten()
        .find(|(_, t)| can_look_up(t))
}

/// Files on this computer aren't looked up: no match is guessed for them.
fn can_look_up(track: &Track) -> bool {
    track.video_id.is_some() || track.spotify_uri.is_some() || track.addon.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Rules = Rules {
        on: true,
        room: false,
        offline: false,
    };

    fn song(key: i64) -> Option<(i64, Track)> {
        let track = Track {
            title: format!("Song {key}"),
            video_id: Some(format!("video{key}")),
            ..Track::default()
        };
        Some((key, track))
    }

    /// The last song is playing.
    fn end(key: i64) -> Ending {
        Ending {
            playing: true,
            chosen: song(key),
            last: song(key),
            ..Ending::default()
        }
    }

    #[test]
    fn songs_are_looked_up_with_one_left_and_only_while_playing() {
        let (mut s, t) = (Similar::default(), Instant::now());
        let mut e = Ending { left: 2, ..end(1) };
        let step = s.step(t, ON, &e);
        assert_eq!((step.ask, step.view.status), (None, SimilarStatus::Waiting));
        e.left = 1;
        e.playing = false;
        assert_eq!(s.step(t, ON, &e).ask, None);
        e.playing = true;
        let step = s.step(t, ON, &e);
        assert_eq!(step.ask.unwrap().like.title, "Song 1");
        assert_eq!(step.view.status, SimilarStatus::Looking);
        // Once is enough.
        assert_eq!(s.step(t, ON, &e).ask, None);
    }

    #[test]
    fn more_songs_come_from_the_same_song_then_from_the_last_one() {
        let (mut s, t) = (Similar::default(), Instant::now());
        let ask = s.step(t, ON, &end(1)).ask.unwrap();
        s.found(&ask, 20, Some("more".into()));
        let e = Ending {
            left: 20,
            similar: 20,
            last: song(9),
            ..end(1)
        };
        let step = s.step(t, ON, &e);
        assert_eq!((step.ask, step.view.status), (None, SimilarStatus::Ready));
        assert_eq!(step.view.like.as_deref(), Some("Song 1"));

        let e = Ending { left: 1, ..e };
        let ask = s.step(t, ON, &e).ask.unwrap();
        assert_eq!(ask.token.as_deref(), Some("more"));
        s.found(&ask, 5, None);
        let ask = s.step(t, ON, &e).ask.unwrap();
        assert_eq!((ask.like.title.as_str(), &ask.token), ("Song 9", &None));
    }

    #[test]
    fn a_failed_lookup_is_tried_again_later() {
        let (mut s, t) = (Similar::default(), Instant::now());
        let ask = s.step(t, ON, &end(1)).ask.unwrap();
        s.failed(&ask, t);
        let step = s.step(t + Duration::from_secs(9), ON, &end(1));
        assert_eq!((step.ask, step.view.status), (None, SimilarStatus::Failed));
        assert!(s.step(t + RETRY_EVERY, ON, &end(1)).ask.is_some());
    }

    #[test]
    fn it_gives_up_when_nothing_new_comes_until_another_song_is_added() {
        let (mut s, t) = (Similar::default(), Instant::now());
        let ask = s.step(t, ON, &end(1)).ask.unwrap();
        s.found(&ask, 0, None);
        let step = s.step(t, ON, &end(1));
        assert_eq!((step.ask, step.view.status), (None, SimilarStatus::Nothing));
        assert!(s.step(t, ON, &end(2)).ask.is_some());
    }

    #[test]
    fn an_answer_for_an_old_queue_is_not_wanted() {
        let (mut s, t) = (Similar::default(), Instant::now());
        let old = s.step(t, ON, &end(1)).ask.unwrap();
        assert!(s.wanted(&old));
        let new = s.step(t, ON, &end(2)).ask.unwrap();
        assert!(!s.wanted(&old));
        s.found(&old, 3, None);
        assert!(s.wanted(&new));
        s.step(t, Rules::default(), &end(2));
        assert!(!s.wanted(&new));
    }

    #[test]
    fn each_thing_in_the_way_is_named_and_empties_the_similar_songs() {
        let t = Instant::now();
        let full = Ending {
            left: 9,
            similar: 9,
            ..end(1)
        };
        let is = |rules: Rules, e: &Ending| {
            let step = Similar::default().step(t, rules, e);
            assert_eq!(step.ask, None);
            (step.drop, step.view.status)
        };
        assert_eq!(is(Rules::default(), &full), (true, SimilarStatus::Off));
        assert_eq!(
            is(Rules { room: true, ..ON }, &full),
            (true, SimilarStatus::Room)
        );
        let offline = Rules {
            offline: true,
            ..ON
        };
        assert_eq!(is(offline, &full), (true, SimilarStatus::Offline));
        let repeat = Ending {
            repeat: true,
            ..end(1)
        };
        assert_eq!(is(ON, &repeat), (false, SimilarStatus::Repeat));
        // These only wait: the songs are still there tomorrow.
        let stops = Ending {
            stops: true,
            ..full
        };
        assert_eq!(is(ON, &stops), (false, SimilarStatus::Sleep));
        let file = Some((1, Track::default()));
        let file = Ending {
            chosen: file.clone(),
            last: file,
            ..end(1)
        };
        assert_eq!(is(ON, &file), (false, SimilarStatus::File));
    }
}
