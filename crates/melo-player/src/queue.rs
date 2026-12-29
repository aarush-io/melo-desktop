//! The play queue: what plays, in which order, and what comes next.

use std::collections::{HashSet, VecDeque};

use melo_models::{Repeat, SavedQueue, Track};

/// Tracks remembered in the play history.
const HISTORY_LEN: usize = 200;

/// One place in the queue. The same track can be queued twice, so each place has its own key.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: i64,
    pub track: Track,
}

#[derive(Debug, Default)]
pub struct Queue {
    /// Play order: the listener's own tracks, then the similar ones Melo added. With shuffle
    /// on, the listener's own are in the shuffled order.
    entries: Vec<Entry>,
    /// How many of `entries` are the listener's own. The current track always is: a similar
    /// one becomes theirs as it starts.
    own: usize,
    /// Tracks Melo picked that became the listener's by playing, not by being asked for.
    picked: HashSet<i64>,
    /// The order the listener's own tracks were added in, kept so shuffle can be turned off
    /// again.
    original: Vec<i64>,
    index: Option<usize>,
    shuffle: bool,
    repeat: Repeat,
    next_key: i64,
    history: VecDeque<Track>,
    /// Changes each time the queue is filled anew or emptied, so the rest of a long playlist
    /// goes only to the queue its first part started.
    filling: u64,
    rng: Rng,
}

impl Queue {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed),
            next_key: 1,
            ..Self::default()
        }
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn index(&self) -> Option<usize> {
        self.index
    }

    pub fn current(&self) -> Option<&Entry> {
        self.index.and_then(|i| self.entries.get(i))
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Which filling of the queue this is.
    pub fn filling(&self) -> u64 {
        self.filling
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// How many tracks are the listener's own. Similar ones come after them.
    pub fn own(&self) -> usize {
        self.own
    }

    /// The track the listener added last, leaving out those Melo picked.
    pub fn last_chosen(&self) -> Option<&Entry> {
        let key = self
            .original
            .iter()
            .rev()
            .find(|k| !self.picked.contains(k))?;
        self.entries.iter().find(|e| e.key == *key)
    }

    /// Adds similar tracks after everything else.
    pub fn add_similar(&mut self, tracks: Vec<Track>) {
        let new: Vec<Entry> = tracks.into_iter().map(|t| self.entry(t)).collect();
        self.entries.extend(new);
        self.adopt();
    }

    /// Takes out the similar tracks that haven't played. True when there were any.
    pub fn drop_similar(&mut self) -> bool {
        let any = self.entries.len() > self.own;
        self.entries.truncate(self.own);
        any
    }

    /// Makes the similar track at `index` the last of the listener's own.
    pub fn keep(&mut self, index: usize) -> bool {
        if index < self.own || index >= self.entries.len() {
            return false;
        }
        let entry = self.entries.remove(index);
        self.original.push(entry.key);
        self.entries.insert(self.own, entry);
        self.own += 1;
        true
    }

    /// Makes the similar tracks up to the current one the listener's own.
    fn adopt(&mut self) {
        while self.index.is_some_and(|i| i >= self.own) {
            let key = self.entries[self.own].key;
            self.original.push(key);
            self.picked.insert(key);
            self.own += 1;
        }
    }

    /// Forgets marks of tracks that are gone.
    fn tidy(&mut self) {
        let original = &self.original;
        self.picked.retain(|k| original.contains(k));
    }

    /// Recently played tracks, newest first.
    pub fn history(&self) -> impl Iterator<Item = &Track> {
        self.history.iter()
    }

    /// Swaps the track at `key` for `track`, such as once a song has been fetched.
    pub fn replace_track(&mut self, key: i64, track: Track) -> bool {
        match self.entries.iter_mut().find(|e| e.key == key) {
            Some(entry) => {
                entry.track = track;
                true
            }
            None => false,
        }
    }

    pub fn position_of(&self, key: i64) -> Option<usize> {
        self.entries.iter().position(|e| e.key == key)
    }

    fn entry(&mut self, track: Track) -> Entry {
        let key = self.next_key;
        self.next_key += 1;
        Entry { key, track }
    }

    /// Replaces the queue and makes `start` current. With shuffle on, the start stays first
    /// and the rest is shuffled.
    pub fn set(&mut self, tracks: Vec<Track>, start: usize) {
        self.filling += 1;
        self.entries = tracks.into_iter().map(|t| self.entry(t)).collect();
        self.original = self.entries.iter().map(|e| e.key).collect();
        self.own = self.entries.len();
        self.picked.clear();
        self.index = (!self.entries.is_empty()).then(|| start.min(self.entries.len() - 1));
        if self.shuffle {
            self.shuffle_after_current();
        }
    }

    /// The queue as it can be kept between runs, without the similar tracks: those are looked
    /// up again. The place in the song is the player's to fill in.
    pub fn save(&self) -> SavedQueue {
        let own = &self.entries[..self.own];
        let places: std::collections::HashMap<i64, usize> =
            own.iter().enumerate().map(|(i, e)| (e.key, i)).collect();
        SavedQueue {
            tracks: own.iter().map(|e| e.track.clone()).collect(),
            original: self
                .original
                .iter()
                .filter_map(|k| places.get(k).copied())
                .collect(),
            shuffle: self.shuffle,
            index: self.index,
            position_ms: 0,
        }
    }

    /// Puts a saved queue back exactly as it was: the same shuffled order, and the same order
    /// for when shuffle is turned off.
    pub fn restore(&mut self, saved: SavedQueue) {
        self.filling += 1;
        let want_shuffle = self.shuffle;
        self.entries = saved.tracks.into_iter().map(|t| self.entry(t)).collect();
        let count = self.entries.len();
        self.own = count;
        self.picked.clear();
        let mut places = saved.original.clone();
        places.sort_unstable();
        let whole = places.iter().copied().eq(0..count);
        self.original = if whole {
            saved
                .original
                .iter()
                .map(|i| self.entries[*i].key)
                .collect()
        } else {
            self.entries.iter().map(|e| e.key).collect()
        };
        self.index = (count > 0).then(|| saved.index.unwrap_or(0).min(count - 1));
        self.shuffle = saved.shuffle;
        // The setting wins if it was changed after the queue was last saved.
        self.set_shuffle(want_shuffle);
    }

    /// Adds tracks at the end of the listener's own.
    pub fn append(&mut self, tracks: Vec<Track>) {
        let mut new: Vec<Entry> = tracks.into_iter().map(|t| self.entry(t)).collect();
        self.original.extend(new.iter().map(|e| e.key));
        let count = new.len();
        if self.shuffle {
            // Mix the new tracks in among those still to come, which keep their order. In one
            // go, because a long playlist brings thousands.
            for i in (1..new.len()).rev() {
                let j = self.rng.below(i + 1);
                new.swap(i, j);
            }
            let from = self.index.map_or(0, |i| i + 1);
            let coming: Vec<Entry> = self.entries.drain(from..self.own).collect();
            let mut mixed = Vec::with_capacity(coming.len() + count);
            let (mut coming, mut new) = (coming.into_iter(), new.into_iter());
            loop {
                let left = coming.len() + new.len();
                if left == 0 {
                    break;
                }
                let from_new = self.rng.below(left) < new.len();
                mixed.extend(if from_new { new.next() } else { coming.next() });
            }
            self.entries.splice(from..from, mixed);
        } else {
            self.entries.splice(self.own..self.own, new);
        }
        self.own += count;
    }

    /// Adds tracks right after the current one.
    pub fn insert_next(&mut self, tracks: Vec<Track>) {
        let new: Vec<Entry> = tracks.into_iter().map(|t| self.entry(t)).collect();
        let at = self.index.map_or(0, |i| i + 1);
        let original_at = self
            .current()
            .and_then(|c| self.original.iter().position(|k| *k == c.key))
            .map_or(0, |i| i + 1);
        for (offset, entry) in new.into_iter().enumerate() {
            self.original.insert(original_at + offset, entry.key);
            self.entries.insert(at + offset, entry);
            self.own += 1;
        }
    }

    /// Adds tracks at `index` in the play order, or at the end of the listener's
    /// own past them. A track put before the current one moves the current index along with it.
    pub fn insert_at(&mut self, index: usize, tracks: Vec<Track>) {
        let at = index.min(self.own);
        let new: Vec<Entry> = tracks.into_iter().map(|t| self.entry(t)).collect();
        let count = new.len();
        let original_at = self
            .entries
            .get(at)
            .and_then(|e| self.original.iter().position(|k| *k == e.key))
            .unwrap_or(self.original.len());
        for (offset, entry) in new.into_iter().enumerate() {
            self.original.insert(original_at + offset, entry.key);
            self.entries.insert(at + offset, entry);
            self.own += 1;
        }
        match self.index {
            Some(i) if at <= i => self.index = Some(i + count),
            None if !self.entries.is_empty() => self.index = Some(0),
            _ => {}
        }
    }

    /// Replaces every track after the current one with `tracks`, leaving the current one.
    pub fn replace_upcoming(&mut self, tracks: Vec<Track>) {
        self.filling += 1;
        let keep = self.index.map_or(0, |i| i + 1);
        self.entries.truncate(keep);
        let kept: Vec<i64> = self.entries.iter().map(|e| e.key).collect();
        self.original.retain(|k| kept.contains(k));
        let new: Vec<Entry> = tracks.into_iter().map(|t| self.entry(t)).collect();
        self.original.extend(new.iter().map(|e| e.key));
        self.entries.extend(new);
        self.own = self.entries.len();
        self.tidy();
        if self.index.is_none() && !self.entries.is_empty() {
            self.index = Some(0);
        }
    }

    /// Removes the track at `index`. Removing the current track makes the one after it
    /// current; the caller decides whether to play it.
    pub fn remove(&mut self, index: usize) -> Option<Entry> {
        if index >= self.entries.len() {
            return None;
        }
        let entry = self.entries.remove(index);
        self.original.retain(|k| *k != entry.key);
        self.picked.remove(&entry.key);
        if index < self.own {
            self.own -= 1;
        }
        self.index = match self.index {
            _ if self.entries.is_empty() => None,
            Some(i) if index < i => Some(i - 1),
            Some(i) if index == i => Some(i.min(self.entries.len() - 1)),
            other => other,
        };
        self.adopt();
        Some(entry)
    }

    /// Moves a track to another place in the play order. A similar track moved in among the
    /// listener's own becomes theirs; one of theirs goes no further than their last.
    pub fn move_entry(&mut self, from: usize, to: usize) {
        if from >= self.entries.len() || to >= self.entries.len() {
            return;
        }
        let to = if from < self.own {
            to.min(self.own - 1)
        } else {
            to
        };
        if from == to {
            return;
        }
        let current = self.current().map(|e| e.key);
        let entry = self.entries.remove(from);
        if from >= self.own && to < self.own {
            self.original.push(entry.key);
            self.own += 1;
        }
        self.entries.insert(to, entry);
        if !self.shuffle {
            self.original = self.entries[..self.own].iter().map(|e| e.key).collect();
        }
        self.index = current.and_then(|k| self.position_of(k));
    }

    pub fn clear(&mut self) {
        self.filling += 1;
        self.entries.clear();
        self.original.clear();
        self.own = 0;
        self.picked.clear();
        self.index = None;
    }

    /// Makes `index` current.
    pub fn jump(&mut self, index: usize) -> Option<&Entry> {
        if index < self.entries.len() {
            self.index = Some(index);
            self.adopt();
        }
        self.current()
    }

    /// Notes that the current track was heard, for the history.
    pub fn record_played(&mut self) {
        if let Some(track) = self.current().map(|e| e.track.clone()) {
            self.history.push_front(track);
            self.history.truncate(HISTORY_LEN);
        }
    }

    /// What plays when the current track ends by itself.
    pub fn auto_next(&self) -> Option<usize> {
        self.auto_next_from(self.index?)
    }

    /// What plays when the track at `i` ends by itself.
    pub fn auto_next_from(&self, i: usize) -> Option<usize> {
        match self.repeat {
            Repeat::One => Some(i),
            _ if i + 1 < self.entries.len() => Some(i + 1),
            Repeat::All if !self.entries.is_empty() => Some(0),
            _ => None,
        }
    }

    /// What plays when the user presses next. Repeat one does not hold them on one track.
    pub fn manual_next(&self) -> Option<usize> {
        let i = self.index?;
        if i + 1 < self.entries.len() {
            Some(i + 1)
        } else if self.repeat != Repeat::Off {
            Some(0)
        } else {
            None
        }
    }

    /// What plays when the user presses previous.
    pub fn manual_previous(&self) -> Option<usize> {
        let i = self.index?;
        if i > 0 {
            Some(i - 1)
        } else if self.repeat != Repeat::Off && !self.entries.is_empty() {
            Some(self.entries.len() - 1)
        } else {
            None
        }
    }

    /// Changes repeat. Repeating the listener's own tracks leaves no place for similar ones.
    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
        if repeat != Repeat::Off {
            self.drop_similar();
        }
    }

    /// Turns shuffle on or off. The current track keeps playing either way, and similar tracks
    /// stay after the listener's own.
    pub fn set_shuffle(&mut self, on: bool) {
        if on == self.shuffle {
            return;
        }
        self.shuffle = on;
        if on {
            self.shuffle_after_current();
        } else {
            let current = self.current().map(|e| e.key);
            let similar = self.entries.split_off(self.own);
            let mut by_key: std::collections::HashMap<i64, Entry> =
                self.entries.drain(..).map(|e| (e.key, e)).collect();
            self.entries = self
                .original
                .iter()
                .filter_map(|k| by_key.remove(k))
                .collect();
            self.entries.extend(similar);
            self.index = current.and_then(|k| self.position_of(k));
        }
    }

    /// Puts the current track first and shuffles the rest of the listener's own after it.
    fn shuffle_after_current(&mut self) {
        if let Some(i) = self.index {
            let current = self.entries.remove(i);
            self.entries.insert(0, current);
            self.index = Some(0);
        }
        let from = usize::from(self.index.is_some());
        let rest = &mut self.entries[from..self.own];
        for i in (1..rest.len()).rev() {
            let j = self.rng.below(i + 1);
            rest.swap(i, j);
        }
    }
}

/// A small xorshift generator; shuffling needs nothing stronger.
#[derive(Debug)]
struct Rng(u64);

impl Default for Rng {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn below(&mut self, n: usize) -> usize {
        if n <= 1 {
            return 0;
        }
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x % n as u64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: i64) -> Track {
        Track {
            id,
            path: format!("/music/{id}.flac"),
            title: format!("Track {id}"),
            artist: "A".into(),
            album: None,
            album_id: None,
            album_artist: None,
            track_no: None,
            disc_no: None,
            year: None,
            duration_ms: 1_000,
            art: None,
            gain_db: None,
            ..Default::default()
        }
    }

    fn tracks(ids: impl IntoIterator<Item = i64>) -> Vec<Track> {
        ids.into_iter().map(track).collect()
    }

    fn ids(q: &Queue) -> Vec<i64> {
        q.entries().iter().map(|e| e.track.id).collect()
    }

    #[test]
    fn tracks_go_in_at_a_place_and_the_current_one_stays_current() {
        let mut q = Queue::new(7);
        q.set(tracks(1..=3), 1);
        q.insert_at(2, tracks([9]));
        assert_eq!(ids(&q), vec![1, 2, 9, 3]);
        assert_eq!(q.current().unwrap().track.id, 2);
        q.insert_at(0, tracks([8]));
        assert_eq!(q.current().unwrap().track.id, 2);
        q.insert_at(99, tracks([7]));
        assert_eq!(ids(&q), vec![8, 1, 2, 9, 3, 7]);
    }

    #[test]
    fn the_upcoming_tracks_are_replaced_and_the_current_one_kept() {
        let mut q = Queue::new(7);
        q.set(tracks(1..=4), 1);
        q.replace_upcoming(tracks([7, 8]));
        assert_eq!(ids(&q), vec![1, 2, 7, 8]);
        assert_eq!(q.current().unwrap().track.id, 2);
        q.set_shuffle(true);
        q.set_shuffle(false);
        assert_eq!(q.current().unwrap().track.id, 2);
        assert_eq!(q.len(), 4);
    }

    #[test]
    fn a_long_playlist_mixes_into_a_shuffled_queue_whole() {
        let mut q = Queue::new(7);
        q.set_shuffle(true);
        q.set(tracks(1..=100), 40);
        let filling = q.filling();
        q.append(tracks(101..=5000));
        assert_eq!(q.filling(), filling);
        assert_eq!(q.current().unwrap().track.id, 41);
        assert_eq!(q.own(), 5000);
        let mut all = ids(&q);
        // The first ones aren't kept in front of the rest.
        assert!(all[1..101].iter().filter(|id| **id <= 100).count() < 20);
        all.sort_unstable();
        assert_eq!(all, (1..=5000).collect::<Vec<_>>());
        q.set_shuffle(false);
        assert_eq!(ids(&q), (1..=5000).collect::<Vec<_>>());
        q.clear();
        assert_ne!(q.filling(), filling);
    }

    #[test]
    fn next_and_previous_follow_repeat() {
        let mut q = Queue::new(7);
        q.set(tracks(1..=3), 2);
        assert_eq!(q.auto_next(), None);
        assert_eq!(q.manual_previous(), Some(1));
        q.set_repeat(Repeat::All);
        assert_eq!(q.auto_next(), Some(0));
        q.set_repeat(Repeat::One);
        assert_eq!(q.auto_next(), Some(2));
        assert_eq!(
            q.manual_next(),
            Some(0),
            "next still moves on with repeat one"
        );
        q.jump(0);
        q.set_repeat(Repeat::Off);
        assert_eq!(q.manual_previous(), None);
    }

    #[test]
    fn shuffle_keeps_the_current_track_and_can_be_undone() {
        let mut q = Queue::new(42);
        q.set(tracks(1..=20), 5);
        q.set_shuffle(true);
        assert_eq!(q.index(), Some(0));
        assert_eq!(q.current().unwrap().track.id, 6);
        let mut shuffled = ids(&q);
        assert_ne!(shuffled, (1..=20).collect::<Vec<_>>());
        shuffled.sort();
        assert_eq!(shuffled, (1..=20).collect::<Vec<_>>());

        q.set_shuffle(false);
        assert_eq!(ids(&q), (1..=20).collect::<Vec<_>>());
        assert_eq!(q.current().unwrap().track.id, 6);
    }

    #[test]
    fn insert_next_and_append() {
        let mut q = Queue::new(1);
        q.set(tracks([1, 2, 3]), 0);
        q.insert_next(tracks([9, 8]));
        q.append(tracks([7]));
        assert_eq!(ids(&q), [1, 9, 8, 2, 3, 7]);
        assert_eq!(q.index(), Some(0));
    }

    #[test]
    fn tracks_added_while_shuffled_land_after_the_current_one() {
        let mut q = Queue::new(3);
        q.set(tracks(1..=5), 0);
        q.set_shuffle(true);
        q.append(tracks(10..=14));
        assert_eq!(q.current().unwrap().track.id, 1);
        assert_eq!(q.len(), 10);
        q.set_shuffle(false);
        assert_eq!(ids(&q), [1, 2, 3, 4, 5, 10, 11, 12, 13, 14]);
    }

    #[test]
    fn removing_and_moving_keep_the_current_track() {
        let mut q = Queue::new(1);
        q.set(tracks(1..=5), 2);
        q.remove(0);
        assert_eq!(q.current().unwrap().track.id, 3);
        q.move_entry(3, 0);
        assert_eq!(ids(&q), [5, 2, 3, 4]);
        assert_eq!(q.current().unwrap().track.id, 3);
        q.remove(2);
        assert_eq!(
            q.current().unwrap().track.id,
            4,
            "the next track takes its place"
        );
        q.remove(2);
        assert_eq!(
            q.current().unwrap().track.id,
            2,
            "at the end, the last track does"
        );
        q.clear();
        assert_eq!(q.current(), None);
    }

    #[test]
    fn the_same_track_can_be_queued_twice() {
        let mut q = Queue::new(1);
        q.set(tracks([1, 1]), 0);
        let keys: Vec<_> = q.entries().iter().map(|e| e.key).collect();
        assert_ne!(keys[0], keys[1]);
        assert_eq!(q.position_of(keys[1]), Some(1));
    }

    #[test]
    fn a_shuffled_queue_comes_back_in_the_same_order_and_can_be_unshuffled() {
        let mut q = Queue::new(42);
        q.set(tracks(1..=20), 5);
        q.set_shuffle(true);
        q.jump(3);
        let (order, current) = (ids(&q), q.current().unwrap().track.id);

        let mut back = Queue::new(7);
        back.set_shuffle(true);
        back.restore(q.save());
        assert_eq!(ids(&back), order);
        assert_eq!(back.current().unwrap().track.id, current);
        back.set_shuffle(false);
        assert_eq!(ids(&back), (1..=20).collect::<Vec<_>>());
        assert_eq!(back.current().unwrap().track.id, current);
    }

    #[test]
    fn the_same_song_twice_comes_back_at_the_right_one() {
        let mut q = Queue::new(1);
        q.set(tracks([1, 2, 1]), 2);
        let mut back = Queue::new(1);
        back.restore(q.save());
        assert_eq!(back.index(), Some(2));
        assert_eq!(ids(&back), [1, 2, 1]);
    }

    #[test]
    fn shuffle_turned_off_since_the_save_puts_the_added_order_back() {
        let mut q = Queue::new(42);
        q.set(tracks(1..=10), 0);
        q.set_shuffle(true);
        let mut back = Queue::new(7);
        back.restore(q.save());
        assert_eq!(ids(&back), (1..=10).collect::<Vec<_>>());
    }

    #[test]
    fn a_damaged_save_still_gives_every_song() {
        let mut back = Queue::new(1);
        back.restore(SavedQueue {
            tracks: tracks(1..=3),
            original: vec![0, 0, 9],
            shuffle: false,
            index: Some(40),
            position_ms: 0,
        });
        assert_eq!(ids(&back), [1, 2, 3]);
        assert_eq!(back.index(), Some(2));
        back.restore(SavedQueue::default());
        assert_eq!(back.current(), None);
    }

    #[test]
    fn history_is_newest_first() {
        let mut q = Queue::new(1);
        q.set(tracks(1..=3), 0);
        q.record_played();
        q.jump(2);
        q.record_played();
        let heard: Vec<_> = q.history().map(|t| t.id).collect();
        assert_eq!(heard, [3, 1]);
    }

    /// The listener's own tracks, and the similar ones.
    fn parts(q: &Queue) -> (Vec<i64>, Vec<i64>) {
        let all = ids(q);
        (all[..q.own()].to_vec(), all[q.own()..].to_vec())
    }

    #[test]
    fn similar_tracks_stay_after_the_listeners_own() {
        let mut q = Queue::new(7);
        q.set(tracks(1..=2), 0);
        q.add_similar(tracks([50, 51]));
        q.append(tracks([3]));
        q.insert_next(tracks([4]));
        q.insert_at(99, tracks([5]));
        assert_eq!(parts(&q), (vec![1, 4, 2, 3, 5], vec![50, 51]));

        q.set_shuffle(true);
        q.append(tracks(6..=20));
        let (mut own, similar) = parts(&q);
        own.sort_unstable();
        assert_eq!(own, (1..=20).collect::<Vec<_>>());
        assert_eq!(similar, vec![50, 51]);
        q.set_shuffle(false);
        assert_eq!(parts(&q).0[..5], [1, 4, 2, 3, 5]);
        assert_eq!(parts(&q).1, vec![50, 51]);
    }

    #[test]
    fn a_similar_track_becomes_the_listeners_as_it_plays() {
        let mut q = Queue::new(7);
        q.set(tracks([1]), 0);
        q.add_similar(tracks([50, 51, 52]));
        assert_eq!(q.auto_next(), Some(1));
        q.jump(2);
        assert_eq!(parts(&q), (vec![1, 50, 51], vec![52]));
        // The listener still added only the first.
        assert_eq!(q.last_chosen().unwrap().track.id, 1);
        q.append(tracks([2]));
        assert_eq!(q.last_chosen().unwrap().track.id, 2);
        assert_eq!(parts(&q), (vec![1, 50, 51, 2], vec![52]));
    }

    #[test]
    fn a_similar_track_can_be_kept_or_dragged_in() {
        let mut q = Queue::new(7);
        q.set(tracks(1..=2), 0);
        q.add_similar(tracks([50, 51, 52]));
        assert!(q.keep(3));
        assert_eq!(parts(&q), (vec![1, 2, 51], vec![50, 52]));
        assert_eq!(q.last_chosen().unwrap().track.id, 51);
        assert!(!q.keep(0));
        q.move_entry(4, 1);
        assert_eq!(parts(&q), (vec![1, 52, 2, 51], vec![50]));
        // One of the listener's own goes no further than their last.
        q.move_entry(1, 4);
        assert_eq!(parts(&q), (vec![1, 2, 51, 52], vec![50]));
        q.set_shuffle(true);
        q.set_shuffle(false);
        assert_eq!(parts(&q), (vec![1, 2, 51, 52], vec![50]));
    }

    #[test]
    fn removing_the_last_own_track_moves_on_to_a_similar_one() {
        let mut q = Queue::new(7);
        q.set(tracks([1]), 0);
        q.add_similar(tracks([50, 51]));
        q.remove(2);
        assert_eq!(parts(&q), (vec![1], vec![50]));
        q.remove(0);
        assert_eq!(parts(&q), (vec![50], vec![]));
        assert_eq!(q.current().unwrap().track.id, 50);
    }

    #[test]
    fn similar_tracks_are_not_saved_and_repeat_and_clear_drop_them() {
        let mut q = Queue::new(7);
        q.set(tracks(1..=2), 1);
        q.add_similar(tracks([50]));
        let saved = q.save();
        assert_eq!(saved.tracks.len(), 2);
        assert_eq!(saved.original, vec![0, 1]);
        q.set_repeat(Repeat::All);
        assert_eq!(parts(&q), (vec![1, 2], vec![]));
        assert_eq!(q.auto_next(), Some(0));
        q.set_repeat(Repeat::Off);
        q.add_similar(tracks([51]));
        q.clear();
        assert!(q.is_empty());
        assert_eq!(q.own(), 0);
    }
}
