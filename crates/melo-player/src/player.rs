use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender, select, unbounded};
use melo_engine::{Engine, EngineEvent, EqSettings, Renderer, TrackSource};
use melo_models::{PlaybackStatus, PlayerState, QueueView, Repeat, SavedQueue, SleepTimer, Track};
use tracing::{debug, info, warn};

use crate::queue::{Entry, Queue};
use crate::similar::Ending;

/// Pressing previous later than this into a track starts it again instead.
const RESTART_AFTER_MS: u64 = 3_000;
/// A sleep timer fades the music out over this long before it pauses.
const SLEEP_FADE: Duration = Duration::from_secs(10);

/// What a sleep timer waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepRequest {
    /// Pause after this long.
    After(Duration),
    /// Stop when the current track ends.
    EndOfTrack,
}

#[derive(Debug, Clone, Copy)]
enum Sleep {
    At { deadline: Instant, wall_ms: u64 },
    EndOfTrack,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    /// Status, track, volume, shuffle, repeat or the queue position changed.
    State(Box<PlayerState>),
    /// The queue's contents or order changed.
    Queue(QueueView),
    /// The play position moved, roughly four times a second while playing.
    Position { position_ms: u64 },
}

type Sink = Arc<dyn Fn(PlayerEvent) + Send + Sync>;

/// What a [`Preparer`] made of a track: one ready to play, or why it can't be.
pub type Prepared = Result<Track, PrepareError>;

/// Why a track could not be fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrepareError {
    /// This track can't be had, so the player moves on to the next.
    Failed(String),
    /// Nothing can be fetched now, so moving on would only fail song after song. The player
    /// stays where it is, paused.
    NoNetwork,
}

impl From<String> for PrepareError {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

impl From<&str> for PrepareError {
    fn from(message: &str) -> Self {
        Self::Failed(message.into())
    }
}

/// Fetches tracks that aren't on disk yet, such as YouTube songs, just before they play.
pub trait Preparer: Send + Sync {
    /// Whether the track can be played as it is.
    fn ready(&self, track: &Track) -> bool;

    /// Starts fetching `track` and calls `done` when it is ready, from any thread. Must not
    /// block, since the player is locked while it is called.
    fn prepare(&self, track: Track, done: Box<dyn FnOnce(Prepared) + Send>);
}

/// A track waiting to be fetched before it plays.
#[derive(Debug, Clone, Copy)]
struct Pending {
    key: i64,
    start_ms: u64,
    play: bool,
}

/// The player. Every method takes `&self`, so it can be shared between threads.
///
/// Events are sent while the player is locked, so the event callback must not call back into
/// the player.
pub struct Player {
    inner: Arc<Mutex<Inner>>,
}

struct Inner {
    engine: Engine,
    queue: Queue,
    status: PlaybackStatus,
    position_ms: u64,
    volume: f32,
    normalize: bool,
    /// The queue entry the engine was last told to play.
    loaded: Option<i64>,
    /// Whether the engine has started the loaded entry, as opposed to still opening it.
    started: bool,
    /// The entry the engine is decoding now, which runs a few seconds ahead of what you hear.
    decoding: Option<i64>,
    /// The entry handed to the engine to follow `decoding`.
    next: Option<i64>,
    /// Entries that failed to play, skipped until the queue is replaced.
    failed: HashSet<i64>,
    /// Failed entries whose file is gone, which the queue shows as such.
    missing: HashSet<i64>,
    error: Option<String>,
    error_id: u64,
    sink: Sink,
    preparer: Option<Arc<dyn Preparer>>,
    /// Entries being fetched now.
    preparing: HashSet<i64>,
    /// The current entry, when it waits to be fetched.
    pending: Option<Pending>,
    prepared_tx: Sender<(i64, Prepared)>,
    sleep: Option<Sleep>,
}

impl Player {
    /// Starts a player on the system's default output device.
    pub fn new(events: impl Fn(PlayerEvent) + Send + Sync + 'static) -> Self {
        let (tx, rx) = unbounded();
        let engine = Engine::start(move |e| {
            let _ = tx.send(e);
        });
        Self::with_engine(engine, rx, Arc::new(events))
    }

    /// Starts a player without a device. The caller drives the returned [`Renderer`].
    pub fn new_manual(
        rate: u32,
        events: impl Fn(PlayerEvent) + Send + Sync + 'static,
    ) -> (Self, Renderer) {
        let (tx, rx) = unbounded();
        let (engine, renderer) = Engine::start_manual(rate, move |e| {
            let _ = tx.send(e);
        });
        (Self::with_engine(engine, rx, Arc::new(events)), renderer)
    }

    fn with_engine(engine: Engine, events: Receiver<EngineEvent>, sink: Sink) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        let (prepared_tx, prepared_rx) = unbounded();
        let inner = Arc::new(Mutex::new(Inner {
            engine,
            queue: Queue::new(seed),
            status: PlaybackStatus::Stopped,
            position_ms: 0,
            volume: 1.0,
            normalize: true,
            loaded: None,
            started: false,
            decoding: None,
            next: None,
            failed: HashSet::new(),
            missing: HashSet::new(),
            error: None,
            error_id: 0,
            sink,
            preparer: None,
            preparing: HashSet::new(),
            pending: None,
            prepared_tx,
            sleep: None,
        }));
        let weak = Arc::downgrade(&inner);
        std::thread::Builder::new()
            .name("melo-player".into())
            .spawn(move || run_events(weak, events, prepared_rx))
            .expect("could not start the player thread");
        Self { inner }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic while holding the lock leaves the queue usable; carry on with it.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Locks for something the user asked for, which clears the last error shown.
    fn act(&self) -> MutexGuard<'_, Inner> {
        let mut p = self.lock();
        p.error = None;
        p
    }

    /// Lets the queue hold tracks that are fetched just before they play.
    pub fn set_preparer(&self, preparer: Arc<dyn Preparer>) {
        self.lock().preparer = Some(preparer);
    }

    pub fn state(&self) -> PlayerState {
        self.lock().state()
    }

    pub fn queue(&self) -> QueueView {
        self.lock().queue_view()
    }

    /// Where the music is now, read from the engine rather than the last position event.
    pub fn position_ms(&self) -> u64 {
        self.lock().position_now()
    }

    /// The queue and the place in it, to keep between runs.
    pub fn save(&self) -> SavedQueue {
        let p = self.lock();
        let mut saved = p.queue.save();
        saved.position_ms = p.position_now();
        for track in &mut saved.tracks {
            // Fetched songs live in a cache that gets trimmed, so they are fetched again.
            if is_online(track) {
                track.path.clear();
            }
        }
        saved
    }

    /// Which song is current, and how far into it the music is.
    pub fn place(&self) -> (Option<usize>, u64) {
        let p = self.lock();
        (p.queue.index(), p.position_now())
    }

    /// The ids of the listener's own songs in the queue, in play order.
    pub fn song_ids(&self) -> Vec<i64> {
        let p = self.lock();
        p.queue.entries()[..p.queue.own()]
            .iter()
            .map(|e| e.track.id)
            .collect()
    }

    /// Puts a saved queue back, paused at its place, unless something is queued already.
    /// Nothing is fetched or opened until play is asked for. True when it was put back.
    pub fn restore(&self, saved: SavedQueue) -> bool {
        let mut p = self.lock();
        if !p.queue.is_empty() || saved.tracks.is_empty() {
            return false;
        }
        let position_ms = saved.position_ms;
        p.queue.restore(saved);
        let length = p.queue.current().map_or(0, |e| e.track.duration_ms);
        // A place past the end would skip the song on play.
        p.position_ms = if length > 0 && position_ms >= length {
            0
        } else {
            position_ms
        };
        p.status = PlaybackStatus::Paused;
        p.emit_queue();
        p.emit_state();
        true
    }

    /// How the queue ends, for deciding on similar songs.
    pub fn ending(&self) -> Ending {
        let p = self.lock();
        let pair = |e: &Entry| (e.key, e.track.clone());
        let len = p.queue.len();
        Ending {
            playing: p.status == PlaybackStatus::Playing,
            left: p.queue.index().map_or(len, |i| len - i - 1),
            similar: len - p.queue.own(),
            repeat: p.queue.repeat() != Repeat::Off,
            stops: matches!(p.sleep, Some(Sleep::EndOfTrack)),
            chosen: p.queue.last_chosen().map(pair),
            last: p.queue.entries().last().map(pair),
        }
    }

    /// Adds similar songs after everything queued, leaving out those already there. Returns
    /// how many were added: none with repeat on, or without a queue to follow.
    pub fn add_similar(&self, tracks: Vec<Track>) -> usize {
        let mut p = self.lock();
        if p.queue.is_empty() || p.queue.repeat() != Repeat::Off {
            return 0;
        }
        let mut seen: HashSet<i64> = p.queue.entries().iter().map(|e| e.track.id).collect();
        let videos: HashSet<String> = p
            .queue
            .entries()
            .iter()
            .filter_map(|e| e.track.video_id.clone())
            .collect();
        let new: Vec<Track> = tracks
            .into_iter()
            .filter(|t| t.video_id.as_ref().is_none_or(|v| !videos.contains(v)))
            .filter(|t| seen.insert(t.id))
            .collect();
        let added = new.len();
        if added > 0 {
            p.queue.add_similar(new);
            p.after_queue_change();
        }
        added
    }

    /// Takes the similar songs out of the queue. One that is playing stays.
    pub fn drop_similar(&self) {
        let mut p = self.lock();
        if p.queue.drop_similar() {
            p.after_queue_change();
        }
    }

    /// Moves a similar song to the end of the listener's own.
    pub fn keep_similar(&self, index: usize) {
        let mut p = self.lock();
        if p.queue.keep(index) {
            p.after_queue_change();
        }
    }

    /// Whether sound is actually coming out: playing, fetched and started.
    pub fn audible(&self) -> bool {
        let p = self.lock();
        p.status == PlaybackStatus::Playing && p.pending.is_none() && p.started
    }

    /// The queue place of the current track, which differs each time the same song is queued.
    pub fn current_key(&self) -> Option<i64> {
        self.lock().queue.current().map(|e| e.key)
    }

    /// Replaces the queue with `tracks` and opens `start` at `position_ms`, playing or paused.
    pub fn load_tracks(&self, tracks: Vec<Track>, start: usize, position_ms: u64, play: bool) {
        let mut p = self.act();
        p.failed.clear();
        p.missing.clear();
        p.queue.set(tracks, start);
        p.emit_queue();
        p.load_current(position_ms, play);
    }

    /// Replaces the tracks after the current one, leaving the current one playing.
    pub fn replace_upcoming(&self, tracks: Vec<Track>) {
        let mut p = self.lock();
        p.queue.replace_upcoming(tracks);
        p.after_queue_change();
    }

    /// Puts tracks at `index` in the queue.
    pub fn insert_at(&self, index: usize, tracks: Vec<Track>) {
        let mut p = self.lock();
        let was_empty = p.queue.is_empty();
        p.queue.insert_at(index, tracks);
        if was_empty {
            p.queue.jump(0);
        }
        p.after_queue_change();
    }

    /// Recently played tracks, newest first.
    pub fn history(&self) -> Vec<Track> {
        self.lock().queue.history().cloned().collect()
    }

    /// Replaces the queue with `tracks` and plays from `start`.
    pub fn play_tracks(&self, tracks: Vec<Track>, start: usize) {
        let mut p = self.act();
        p.failed.clear();
        p.missing.clear();
        p.queue.set(tracks, start);
        p.emit_queue();
        p.load_current(0, true);
    }

    /// Adds tracks to the end of the queue.
    pub fn enqueue(&self, tracks: Vec<Track>) {
        let mut p = self.act();
        let was_empty = p.queue.is_empty();
        p.queue.append(tracks);
        if was_empty {
            p.queue.jump(0);
        }
        p.after_queue_change();
    }

    /// Which filling of the queue this is, for [`Self::add_rest`].
    pub fn filling(&self) -> u64 {
        self.lock().queue.filling()
    }

    /// Adds the next part of a playlist whose first part is in the queue already. False, and
    /// nothing is added, when the queue has been filled anew or emptied since.
    pub fn add_rest(&self, filling: u64, tracks: Vec<Track>) -> bool {
        let mut p = self.lock();
        if p.queue.filling() != filling {
            return false;
        }
        p.queue.append(tracks);
        p.after_queue_change();
        true
    }

    /// Adds tracks to play right after the current one.
    pub fn play_next(&self, tracks: Vec<Track>) {
        let mut p = self.act();
        let was_empty = p.queue.is_empty();
        p.queue.insert_next(tracks);
        if was_empty {
            p.queue.jump(0);
        }
        p.after_queue_change();
    }

    pub fn remove(&self, index: usize) {
        let mut p = self.act();
        let was_current = p.queue.index() == Some(index);
        let Some(removed) = p.queue.remove(index) else {
            return;
        };
        // The current track may not be loaded: still being fetched, or not played since Melo
        // opened.
        let unopened = was_current && p.loaded.is_none();
        if unopened && p.pending.is_none() && !p.queue.is_empty() {
            p.position_ms = 0;
        } else if unopened || p.loaded == Some(removed.key) {
            let play = p.status == PlaybackStatus::Playing;
            if p.queue.is_empty() {
                p.stop_engine();
            } else {
                p.load_current(0, play);
            }
        }
        p.after_queue_change();
    }

    pub fn move_track(&self, from: usize, to: usize) {
        let mut p = self.lock();
        p.queue.move_entry(from, to);
        p.after_queue_change();
    }

    pub fn clear_queue(&self) {
        let mut p = self.act();
        p.queue.clear();
        p.stop_engine();
        p.after_queue_change();
    }

    /// Plays the track at `index` in the queue.
    pub fn jump(&self, index: usize) {
        let mut p = self.act();
        if index < p.queue.len() {
            p.jump(index);
            p.load_current(0, true);
        }
    }

    pub fn play(&self) {
        let mut p = self.act();
        p.clear_expired_sleep();
        match p.status {
            PlaybackStatus::Playing => {}
            PlaybackStatus::Paused if p.loaded.is_some() => {
                p.engine.play();
                p.set_status(PlaybackStatus::Playing);
            }
            // Stopped, or paused with nothing loaded: start the current track again.
            _ => {
                if p.queue.current().is_none() && !p.queue.is_empty() {
                    p.queue.jump(0);
                }
                let start = if p.loaded.is_none() { p.position_ms } else { 0 };
                p.load_current(start, true);
            }
        }
    }

    pub fn pause(&self) {
        let mut p = self.lock();
        if let Some(pending) = p.pending.as_mut() {
            pending.play = false;
            p.set_status(PlaybackStatus::Paused);
            return;
        }
        if p.status == PlaybackStatus::Playing {
            p.engine.pause();
            p.position_ms = p.engine.position_ms();
            p.set_status(PlaybackStatus::Paused);
        }
    }

    pub fn toggle(&self) {
        let playing = self.lock().status == PlaybackStatus::Playing;
        if playing {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn stop(&self) {
        let mut p = self.lock();
        p.stop_engine();
        p.emit_state();
    }

    pub fn next(&self) {
        let mut p = self.act();
        match p.queue.manual_next() {
            Some(i) => {
                p.jump(i);
                let play = p.status != PlaybackStatus::Paused;
                p.load_current(0, play);
            }
            None => {
                p.stop_engine();
                p.emit_state();
            }
        }
    }

    pub fn previous(&self) {
        let mut p = self.act();
        let position = p.position_now();
        let play = p.status != PlaybackStatus::Paused;
        if position > RESTART_AFTER_MS || p.queue.manual_previous().is_none() {
            if p.loaded.is_some() {
                p.engine.seek(0);
                p.position_ms = 0;
                p.emit_position();
            } else {
                p.load_current(0, play);
            }
            return;
        }
        if let Some(i) = p.queue.manual_previous() {
            p.queue.jump(i);
            p.load_current(0, play);
        }
    }

    pub fn seek(&self, ms: u64) {
        debug!(ms, "seek");
        let mut p = self.lock();
        // Never past the end: the engine then runs on to the next song as usual.
        let length = p.queue.current().map_or(0, |e| e.track.duration_ms);
        let ms = if length > 0 { ms.min(length) } else { ms };
        if p.loaded.is_some() {
            p.engine.seek(ms);
            p.position_ms = ms;
            p.emit_position();
        } else if p.queue.current().is_some() {
            if let Some(pending) = p.pending.as_mut() {
                pending.start_ms = ms;
            }
            p.position_ms = ms;
            p.emit_position();
        }
    }

    /// 0 to 1, as the slider gives it.
    pub fn set_volume(&self, volume: f32) {
        let mut p = self.lock();
        p.volume = volume.clamp(0.0, 1.0);
        p.engine.set_volume(p.volume);
        p.emit_state();
    }

    pub fn set_shuffle(&self, on: bool) {
        let mut p = self.lock();
        p.queue.set_shuffle(on);
        p.after_queue_change();
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        let mut p = self.lock();
        let before = p.queue.len();
        p.queue.set_repeat(repeat);
        p.sync_next();
        if p.queue.len() != before {
            p.emit_queue();
        }
        p.emit_state();
    }

    /// Starts, replaces or (with `None`) cancels the sleep timer.
    pub fn set_sleep_timer(&self, request: Option<SleepRequest>) {
        let mut p = self.lock();
        let was_end_of_track = matches!(p.sleep, Some(Sleep::EndOfTrack));
        p.sleep = request.map(|r| match r {
            SleepRequest::After(d) => Sleep::At {
                deadline: Instant::now() + d,
                wall_ms: unix_ms() + d.as_millis() as u64,
            },
            SleepRequest::EndOfTrack => Sleep::EndOfTrack,
        });
        // A cancelled fade gives the volume back at once.
        let volume = p.volume;
        p.engine.set_volume(volume);
        // Stopping after this track means no next track for the engine, and back again.
        if was_end_of_track || matches!(p.sleep, Some(Sleep::EndOfTrack)) {
            p.next = None;
            let decoding = p.decoding;
            if let Some(d) = decoding {
                p.engine.set_next(d, None);
            }
            p.sync_next();
        }
        p.emit_state();
    }

    /// How long one song fades into the next, 0 for none.
    pub fn set_crossfade(&self, ms: u32) {
        self.lock().engine.set_crossfade(ms);
    }

    /// Asks for bit-perfect output, where the system supports it.
    pub fn set_bit_perfect(&self, on: bool) {
        self.lock().engine.set_bit_perfect(on);
    }

    /// Turns the equalizer on with these settings, or off with `None`. Heard at once.
    pub fn set_equalizer(&self, eq: Option<EqSettings>) {
        self.lock().engine.set_equalizer(eq);
    }

    /// Turns loudness correction on or off. It applies from the next track that loads.
    pub fn set_normalize(&self, on: bool) {
        let mut p = self.lock();
        if p.normalize != on {
            p.normalize = on;
            // The prepared next track carries the old gain; prepare it again.
            p.next = None;
            p.sync_next();
        }
    }
}

/// Whether the track is fetched from somewhere, rather than a file of the listener's own.
fn is_online(track: &Track) -> bool {
    track.video_id.is_some() || track.spotify_uri.is_some() || track.addon.is_some()
}

impl Inner {
    fn position_now(&self) -> u64 {
        if self.loaded.is_some() && self.started {
            self.engine.position_ms()
        } else {
            self.position_ms
        }
    }

    fn source(&self, entry: &Entry) -> TrackSource {
        let gain_db = if self.normalize {
            entry.track.gain_db.unwrap_or(0.0)
        } else {
            0.0
        };
        TrackSource {
            id: entry.key,
            path: entry.track.path.clone().into(),
            gain_db,
            album: entry.track.album.clone().filter(|a| !a.is_empty()),
        }
    }

    fn state(&self) -> PlayerState {
        PlayerState {
            status: self.status,
            track: self.queue.current().map(|e| e.track.clone()),
            position_ms: self.position_ms,
            volume: self.volume,
            shuffle: self.queue.shuffle(),
            repeat: self.queue.repeat(),
            queue_index: self.queue.index(),
            queue_len: self.queue.len(),
            error: self.error.clone(),
            error_id: self.error_id,
            loading: self.pending.is_some(),
            sleep_timer: self.sleep.map(|s| match s {
                Sleep::At { wall_ms, .. } => SleepTimer::At {
                    ends_at_ms: wall_ms,
                },
                Sleep::EndOfTrack => SleepTimer::EndOfTrack,
            }),
        }
    }

    fn queue_view(&self) -> QueueView {
        QueueView {
            tracks: self
                .queue
                .entries()
                .iter()
                .map(|e| e.track.clone())
                .collect(),
            own: self.queue.own(),
            index: self.queue.index(),
            missing: self
                .queue
                .entries()
                .iter()
                .enumerate()
                .filter(|(_, e)| self.missing.contains(&e.key))
                .map(|(i, _)| i)
                .collect(),
        }
    }

    /// Makes `index` current. A similar song that starts becomes the listener's own, which the
    /// queue shows.
    fn jump(&mut self, index: usize) {
        let own = self.queue.own();
        self.queue.jump(index);
        if self.queue.own() != own {
            self.emit_queue();
        }
    }

    /// Plays what comes after the current track, or stops at the end of the queue.
    fn go_on(&mut self) {
        match self.upcoming() {
            Some(i) => {
                self.jump(i);
                self.load_current(0, true);
            }
            None => {
                self.stop_engine();
                self.emit_state();
            }
        }
    }

    fn emit_state(&self) {
        (self.sink)(PlayerEvent::State(Box::new(self.state())));
    }

    fn emit_queue(&self) {
        (self.sink)(PlayerEvent::Queue(self.queue_view()));
    }

    fn emit_position(&self) {
        (self.sink)(PlayerEvent::Position {
            position_ms: self.position_ms,
        });
    }

    fn set_status(&mut self, status: PlaybackStatus) {
        if self.status != status {
            self.status = status;
            self.emit_state();
        }
    }

    /// Tells the engine to play the current entry from `start_ms`.
    fn load_current(&mut self, start_ms: u64, play: bool) {
        let Some(entry) = self.queue.current().cloned() else {
            self.stop_engine();
            self.emit_state();
            return;
        };
        if !self.is_ready(&entry) {
            debug!(key = entry.key, "waiting for the track to be fetched");
            self.stop_engine();
            self.pending = Some(Pending {
                key: entry.key,
                start_ms,
                play,
            });
            self.position_ms = start_ms;
            self.status = if play {
                PlaybackStatus::Playing
            } else {
                PlaybackStatus::Paused
            };
            self.prepare(&entry);
            // Fetch what follows too, so it's ready when this one ends.
            if let Some(i) = self.queue.index().and_then(|i| self.upcoming_after(i)) {
                let upcoming = self.queue.entries()[i].clone();
                if !self.is_ready(&upcoming) {
                    self.prepare(&upcoming);
                }
            }
            self.emit_state();
            return;
        }
        debug!(key = entry.key, start_ms, play, "load");
        self.pending = None;
        self.engine.load(self.source(&entry), start_ms, play);
        self.engine.set_volume(self.volume);
        self.loaded = Some(entry.key);
        self.decoding = Some(entry.key);
        self.started = false;
        self.next = None;
        self.position_ms = start_ms;
        self.status = if play {
            PlaybackStatus::Playing
        } else {
            PlaybackStatus::Paused
        };
        self.sync_next();
        self.emit_state();
    }

    fn stop_engine(&mut self) {
        self.engine.stop();
        self.pending = None;
        self.loaded = None;
        self.decoding = None;
        self.started = false;
        self.next = None;
        self.position_ms = 0;
        self.status = PlaybackStatus::Stopped;
    }

    /// The entry that should follow the current one, skipping any that failed.
    fn upcoming(&self) -> Option<usize> {
        self.upcoming_after(self.queue.index()?)
    }

    /// The entry that should follow the one at `index`, skipping any that failed.
    fn upcoming_after(&self, index: usize) -> Option<usize> {
        if matches!(self.sleep, Some(Sleep::EndOfTrack)) {
            return None;
        }
        let mut i = self.queue.auto_next_from(index)?;
        let mut tries = 0;
        while self
            .queue
            .entries()
            .get(i)
            .is_some_and(|e| self.failed.contains(&e.key))
        {
            tries += 1;
            if tries > self.queue.len() {
                return None;
            }
            i += 1;
            if i >= self.queue.len() {
                if self.queue.repeat() == Repeat::Off {
                    return None;
                }
                i = 0;
            }
        }
        Some(i)
    }

    /// Hands the engine the entry that follows the one it is decoding, if that changed.
    fn sync_next(&mut self) {
        let Some(decoding) = self.decoding else {
            return;
        };
        // If the entry being decoded was removed from the queue, it still plays out and the
        // engine stops after it; Ended then picks up from the queue.
        let Some(index) = self.queue.position_of(decoding) else {
            return;
        };
        let mut want = self
            .upcoming_after(index)
            .map(|i| self.queue.entries()[i].clone());
        if let Some(entry) = want.as_ref().filter(|e| !self.is_ready(e)) {
            // The engine gets it once it has been fetched.
            self.prepare(&entry.clone());
            want = None;
        }
        let key = want.as_ref().map(|e| e.key);
        if key != self.next {
            debug!(after = decoding, ?key, "prepare next");
            self.engine
                .set_next(decoding, want.as_ref().map(|e| self.source(e)));
            self.next = key;
        }
    }

    fn is_ready(&self, entry: &Entry) -> bool {
        self.preparer.as_ref().is_none_or(|p| p.ready(&entry.track))
    }

    /// Starts fetching an entry, unless that's already under way.
    fn prepare(&mut self, entry: &Entry) {
        let Some(preparer) = self.preparer.clone() else {
            return;
        };
        if self.failed.contains(&entry.key) || !self.preparing.insert(entry.key) {
            return;
        }
        let tx = self.prepared_tx.clone();
        let key = entry.key;
        preparer.prepare(
            entry.track.clone(),
            Box::new(move |result| {
                let _ = tx.send((key, result));
            }),
        );
    }

    /// A fetch finished: play the track if it's the one waited for, or hand it to the engine
    /// as the next one.
    fn prepared(&mut self, key: i64, result: Prepared) {
        self.preparing.remove(&key);
        let waiting = self.pending.filter(|p| p.key == key);
        match result {
            Ok(track) => {
                if !self.queue.replace_track(key, track) {
                    return;
                }
                self.emit_queue();
                match waiting {
                    Some(p) => self.load_current(p.start_ms, p.play),
                    None => {
                        if self.next.is_none() {
                            self.sync_next();
                        }
                        if self.queue.current().is_some_and(|e| e.key == key) {
                            self.emit_state();
                        }
                    }
                }
            }
            Err(PrepareError::NoNetwork) => {
                // The entry hasn't failed: it is asked for again when its turn comes.
                let Some(p) = waiting else {
                    return;
                };
                let title = self
                    .queue
                    .current()
                    .map(|e| e.track.title.clone())
                    .unwrap_or_default();
                warn!(%title, "no network, so the track stays paused");
                self.pending = None;
                self.position_ms = p.start_ms;
                self.status = PlaybackStatus::Paused;
                if p.play {
                    self.set_error(format!(
                        "No internet connection. {title} is paused; press play to try again."
                    ));
                }
                self.emit_state();
            }
            Err(PrepareError::Failed(message)) => {
                let Some(pos) = self.queue.position_of(key) else {
                    return;
                };
                let title = self.queue.entries()[pos].track.title.clone();
                warn!(%title, %message, "a track could not be fetched");
                self.failed.insert(key);
                if waiting.is_some() {
                    self.set_error(format!("Couldn't play {title}: {message}"));
                    self.go_on();
                } else {
                    self.sync_next();
                }
            }
        }
    }

    fn set_error(&mut self, message: String) {
        self.error = Some(message);
        self.error_id += 1;
    }

    /// Fades the volume in the sleep timer's last seconds and pauses when it runs out.
    fn check_sleep(&mut self) {
        let Some(Sleep::At { deadline, .. }) = self.sleep else {
            return;
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            info!("sleep timer: pausing");
            self.sleep = None;
            self.engine.pause();
            self.position_ms = self.engine.position_ms();
            self.engine.set_volume(self.volume);
            self.set_status(PlaybackStatus::Paused);
            self.emit_state();
        } else if left < SLEEP_FADE {
            let share = left.as_secs_f32() / SLEEP_FADE.as_secs_f32();
            self.engine.set_volume(self.volume * share);
        }
    }

    /// A timer that ran out while paused has nothing left to do.
    fn clear_expired_sleep(&mut self) {
        if let Some(Sleep::At { deadline, .. }) = self.sleep
            && Instant::now() >= deadline
        {
            self.sleep = None;
            self.engine.set_volume(self.volume);
        }
    }

    fn after_queue_change(&mut self) {
        self.sync_next();
        self.emit_queue();
        self.emit_state();
    }

    fn handle(&mut self, event: EngineEvent) {
        if !matches!(event, EngineEvent::Position { .. }) {
            debug!(?event, "engine event");
        }
        match event {
            EngineEvent::TrackStarted { id } => {
                let Some(pos) = self.queue.position_of(id) else {
                    // The engine had already run on into a track that was then taken out of
                    // the queue: play what comes next instead.
                    if self.decoding == Some(id) && self.loaded.is_some_and(|l| l != id) {
                        self.go_on();
                    }
                    return;
                };
                // The engine had already run on into this track when "stop after this track"
                // was set; stop at its very start instead.
                if matches!(self.sleep, Some(Sleep::EndOfTrack))
                    && self.loaded.is_some_and(|l| l != id)
                {
                    info!("sleep timer: stopping after the track");
                    self.sleep = None;
                    self.jump(pos);
                    self.stop_engine();
                    self.emit_state();
                    return;
                }
                self.jump(pos);
                self.loaded = Some(id);
                // A file that was gone has come back.
                if self.missing.remove(&id) {
                    self.failed.remove(&id);
                    self.emit_queue();
                }
                self.started = true;
                self.position_ms = 0;
                self.queue.record_played();
                if self.status == PlaybackStatus::Stopped {
                    self.status = PlaybackStatus::Playing;
                }
                self.emit_state();
            }
            EngineEvent::NextTaken { id } => {
                self.decoding = Some(id);
                self.next = None;
                self.sync_next();
            }
            EngineEvent::Position { id, position_ms } => {
                if self.loaded == Some(id) && self.status == PlaybackStatus::Playing {
                    self.position_ms = position_ms;
                    self.emit_position();
                    self.check_sleep();
                }
            }
            EngineEvent::Ended { id } => {
                if self.loaded != Some(id) {
                    return;
                }
                // Something may have been queued too late for the engine to run straight on.
                match self.upcoming() {
                    Some(i) => {
                        self.jump(i);
                        self.load_current(0, true);
                    }
                    None if matches!(self.sleep, Some(Sleep::EndOfTrack)) => {
                        info!("sleep timer: stopping after the track");
                        self.sleep = None;
                        // Stay on the next track, so play carries on from there tomorrow.
                        if let Some(i) = self.queue.auto_next_from(self.queue.index().unwrap_or(0))
                        {
                            self.jump(i);
                        }
                        self.stop_engine();
                        self.emit_state();
                    }
                    None => {
                        info!("reached the end of the queue");
                        self.stop_engine();
                        self.emit_state();
                    }
                }
            }
            EngineEvent::TrackFailed { id, message } => {
                let track = self
                    .queue
                    .position_of(id)
                    .map(|i| self.queue.entries()[i].track.clone())
                    .unwrap_or_default();
                let title = &track.title;
                warn!(%title, %message, "a track could not be played");
                self.failed.insert(id);
                if !track.path.is_empty()
                    && !is_online(&track)
                    && !std::path::Path::new(&track.path).exists()
                {
                    let then = if self.loaded != Some(id) {
                        "Melo will skip it."
                    } else if self.upcoming().is_some() {
                        "Playing the next song."
                    } else {
                        "There is nothing left to play."
                    };
                    self.set_error(format!("{title} is no longer on this computer. {then}"));
                    self.missing.insert(id);
                    self.emit_queue();
                } else {
                    self.set_error(format!("Couldn't play {title}: {message}"));
                }
                if self.loaded == Some(id) && !self.started {
                    // It never started, so the engine has nothing to run on into.
                    self.go_on();
                } else {
                    // The engine moves on by itself; prepare what follows the failed track.
                    if self.next == Some(id) {
                        self.next = None;
                        self.sync_next();
                    }
                    self.emit_state();
                }
            }
            EngineEvent::OutputError { message } => {
                warn!(%message, "audio output problem");
                self.set_error(format!("Audio output problem: {message}"));
                self.emit_state();
            }
        }
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn run_events(
    inner: Weak<Mutex<Inner>>,
    events: Receiver<EngineEvent>,
    prepared: Receiver<(i64, Prepared)>,
) {
    loop {
        let message = select! {
            recv(events) -> e => e.map(Ok),
            recv(prepared) -> p => p.map(Err),
        };
        let Ok(message) = message else {
            return;
        };
        let Some(inner) = inner.upgrade() else {
            return;
        };
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        match message {
            Ok(event) => guard.handle(event),
            Err((key, result)) => guard.prepared(key, result),
        }
    }
}

#[cfg(test)]
mod tests;
