//! When to save the queue, so Melo can open where it was closed.

use std::time::{Duration, Instant};

/// Changes to the queue are saved at most this often.
const QUEUE_EVERY: Duration = Duration::from_secs(2);
/// While music plays, the place in it is saved this often.
const PLACE_EVERY: Duration = Duration::from_secs(15);

/// What to save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Save {
    /// The songs, their order and the place in them.
    Queue,
    /// Only which song, and how far into it.
    Place,
}

/// Decides when the queue is saved. A Together room's songs are never saved, so the last queue
/// from before the room is what comes back.
#[derive(Debug, Default)]
pub struct Keeper {
    queue_changed: bool,
    place_changed: bool,
    last: Option<Instant>,
    /// The songs a room last left in the queue. They count as the room's until they change.
    room: Option<Vec<i64>>,
}

impl Keeper {
    /// The songs or their order changed.
    pub fn queue_changed(&mut self) {
        self.queue_changed = true;
    }

    /// The music paused, or another song started.
    pub fn place_changed(&mut self) {
        self.place_changed = true;
    }

    /// What to save now, if anything. `songs` gives the ids of the songs queued, and is asked
    /// only when a room has to do with it.
    pub fn due(
        &mut self,
        now: Instant,
        playing: bool,
        in_room: bool,
        songs: impl Fn() -> Vec<i64>,
    ) -> Option<Save> {
        if !self.ours(in_room, songs) {
            return None;
        }
        let since = self.last.map(|l| now.saturating_duration_since(l));
        let past = |wait| since.is_none_or(|s| s >= wait);
        let save = if self.queue_changed {
            // The place goes with it, so that waits too.
            past(QUEUE_EVERY).then_some(Save::Queue)
        } else {
            (self.place_changed || (playing && past(PLACE_EVERY))).then_some(Save::Place)
        }?;
        self.last = Some(now);
        self.queue_changed = false;
        self.place_changed = false;
        Some(save)
    }

    /// What to save as Melo closes.
    pub fn closing(&mut self, in_room: bool, songs: impl Fn() -> Vec<i64>) -> Option<Save> {
        self.ours(in_room, songs).then_some(if self.queue_changed {
            Save::Queue
        } else {
            Save::Place
        })
    }

    /// Whether the queue is the listener's own, not a room's.
    fn ours(&mut self, in_room: bool, songs: impl Fn() -> Vec<i64>) -> bool {
        if in_room {
            if self.room.is_none() || self.queue_changed {
                self.room = Some(songs());
            }
        } else if self.room.is_none() {
            return true;
        } else if self.queue_changed && self.room != Some(songs()) {
            self.room = None;
            return true;
        }
        self.queue_changed = false;
        self.place_changed = false;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    #[test]
    fn a_changed_queue_is_saved_at_most_every_two_seconds() {
        let (mut k, t) = (Keeper::default(), Instant::now());
        assert_eq!(k.due(t, false, false, Vec::new), None);
        k.queue_changed();
        assert_eq!(k.due(t, false, false, Vec::new), Some(Save::Queue));
        k.queue_changed();
        k.place_changed();
        assert_eq!(k.due(t + S, false, false, Vec::new), None);
        assert_eq!(k.due(t + 2 * S, false, false, Vec::new), Some(Save::Queue));
        assert_eq!(k.due(t + 9 * S, false, false, Vec::new), None);
    }

    #[test]
    fn the_place_is_saved_on_pause_and_now_and_then_while_playing() {
        let (mut k, t) = (Keeper::default(), Instant::now());
        k.place_changed();
        assert_eq!(k.due(t, false, false, Vec::new), Some(Save::Place));
        assert_eq!(k.due(t + 14 * S, true, false, Vec::new), None);
        assert_eq!(k.due(t + 15 * S, true, false, Vec::new), Some(Save::Place));
        assert_eq!(k.due(t + 60 * S, false, false, Vec::new), None);
    }

    #[test]
    fn a_rooms_songs_are_not_saved_even_after_leaving_it() {
        let (mut k, t) = (Keeper::default(), Instant::now());
        k.queue_changed();
        assert_eq!(k.due(t, true, true, || vec![1, 2]), None);
        k.queue_changed();
        assert_eq!(k.due(t + 20 * S, true, true, || vec![1, 2, 3]), None);
        // Left the room: its songs play on, and one is fetched, which counts as a change.
        k.queue_changed();
        assert_eq!(k.due(t + 40 * S, true, false, || vec![1, 2, 3]), None);
        assert_eq!(k.closing(false, || vec![1, 2, 3]), None);
        // The listener picks something of their own.
        k.queue_changed();
        assert_eq!(
            k.due(t + 60 * S, true, false, || vec![9]),
            Some(Save::Queue)
        );
        assert_eq!(k.closing(false, || vec![9]), Some(Save::Place));
    }

    #[test]
    fn closing_saves_a_change_that_was_still_waiting() {
        let (mut k, t) = (Keeper::default(), Instant::now());
        k.queue_changed();
        k.due(t, false, false, Vec::new);
        k.queue_changed();
        assert_eq!(k.closing(false, Vec::new), Some(Save::Queue));
    }
}
