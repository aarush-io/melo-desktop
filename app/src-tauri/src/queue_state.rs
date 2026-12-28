//! Keeps the queue between runs: saves it as it changes, and puts it back, paused, when Melo
//! opens. Also notes how long each song in the play log was really heard.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use melo_models::{PlaybackStatus, PlayerState, SavedQueue};
use melo_player::{Keeper, Save};
use tauri::{AppHandle, Manager};
use tracing::{info, warn};

use crate::playback::{Playback, already_logged, play_key};
use crate::state::AppState;
use crate::together::TogetherService;

/// How often to look at whether the place has to be saved.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// Time heard is written this often.
const HEARD_EVERY: Duration = Duration::from_secs(15);

enum Msg {
    Queue,
    Place,
}

/// Managed by Tauri.
pub struct QueueState {
    tx: Sender<Msg>,
    work: Mutex<Work>,
    /// The song and status last seen, to tell a pause or a new song from other changes.
    seen: Mutex<(PlaybackStatus, Option<usize>)>,
}

#[derive(Default)]
struct Work {
    keeper: Keeper,
    /// The saved queue, while a room from last time comes back in its place.
    held: Option<SavedQueue>,
    heard: Heard,
}

/// Time heard that is not written yet.
#[derive(Default)]
struct Heard {
    key: Option<String>,
    time: Duration,
    looked: Option<Instant>,
}

impl QueueState {
    /// The songs in the queue or their order changed. Called from the player's event callback,
    /// so it only sends a message.
    pub fn queue_changed(&self) {
        let _ = self.tx.send(Msg::Queue);
    }

    /// The player's state changed. Called like [`Self::queue_changed`].
    pub fn player_changed(&self, state: &PlayerState) {
        let now = (state.status, state.queue_index);
        let Ok(mut seen) = self.seen.lock() else {
            return;
        };
        if *seen != now {
            *seen = now;
            let _ = self.tx.send(Msg::Place);
        }
    }
}

/// Puts the saved queue back and starts keeping it. Called once the player and Together are
/// ready, before Together comes back into a room.
pub fn start(app: &AppHandle) {
    let (tx, rx) = unbounded();
    let held = app.state::<AppState>().db.lock().ok().and_then(|db| {
        if db.settings().unwrap_or_default().remember_queue {
            db.saved_queue()
                .inspect_err(|e| warn!(error = %e, "could not read the saved queue"))
                .ok()
                .flatten()
        } else {
            let _ = db.clear_saved_queue();
            None
        }
    });
    app.manage(QueueState {
        tx,
        work: Mutex::new(Work {
            held,
            ..Default::default()
        }),
        seen: Mutex::default(),
    });
    put_back(app);
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("melo-queue-state".into())
        .spawn(move || run(&worker, &rx));
    if let Err(e) = spawned {
        warn!(error = %e, "the queue won't be remembered");
    }
}

/// Saves what is still waiting. Called on exit.
pub fn close(app: &AppHandle) {
    let (Some(state), Some(playback)) =
        (app.try_state::<QueueState>(), app.try_state::<Playback>())
    else {
        return;
    };
    let player = &playback.player;
    let Ok(mut work) = state.work.lock() else {
        return;
    };
    note_heard(app, &mut work.heard, true);
    let save = work.keeper.closing(in_room(app), || player.song_ids());
    if let Some(save) = save {
        write(app, save);
    }
}

fn run(app: &AppHandle, rx: &Receiver<Msg>) {
    loop {
        let first = rx.recv_timeout(LOOK_EVERY);
        if matches!(first, Err(RecvTimeoutError::Disconnected)) {
            return;
        }
        let (Some(state), Some(playback)) =
            (app.try_state::<QueueState>(), app.try_state::<Playback>())
        else {
            continue;
        };
        put_back(app);
        let player = &playback.player;
        let Ok(mut work) = state.work.lock() else {
            return;
        };
        for msg in first.into_iter().chain(rx.try_iter()) {
            match msg {
                Msg::Queue => work.keeper.queue_changed(),
                Msg::Place => work.keeper.place_changed(),
            }
        }
        note_heard(app, &mut work.heard, false);
        let playing = player.audible();
        let save = work
            .keeper
            .due(Instant::now(), playing, in_room(app), || player.song_ids());
        if let Some(save) = save {
            write(app, save);
        }
    }
}

/// In a Together room, or coming back into the one from last time.
fn in_room(app: &AppHandle) -> bool {
    app.try_state::<TogetherService>()
        .is_some_and(|t| t.in_room())
}

/// Puts the saved queue back, unless a room is taking its place.
fn put_back(app: &AppHandle) {
    let Some(state) = app.try_state::<QueueState>() else {
        return;
    };
    let held = match state.work.lock() {
        Ok(mut work) if work.held.is_some() && !in_room(app) => work.held.take(),
        _ => return,
    };
    let Some(saved) = held else {
        return;
    };
    // Carrying on with a song is not another play of it.
    let carried_on = saved
        .index
        .filter(|_| saved.position_ms > 0)
        .and_then(|i| saved.tracks.get(i))
        .map(play_key);
    let songs = saved.tracks.len();
    if app.state::<Playback>().player.restore(saved) {
        info!(songs, "the queue from last time is back");
        if let Some(key) = carried_on {
            already_logged(key);
        }
    }
}

fn write(app: &AppHandle, save: Save) {
    // Read before the database is locked: the player's own callback waits for the database.
    let player = &app.state::<Playback>().player;
    let (queue, place) = match save {
        Save::Queue => (Some(player.save()), None),
        Save::Place => (None, Some(player.place())),
    };
    let state = app.state::<AppState>();
    let Ok(db) = state.db.lock() else {
        return;
    };
    // Checked under the same lock that turning it off clears the saved queue with.
    if !db.settings().unwrap_or_default().remember_queue {
        return;
    }
    let saved = match (queue, place) {
        (Some(queue), _) => db.save_queue(&queue),
        (_, Some((index, position_ms))) => db.save_queue_place(index, position_ms),
        _ => Ok(()),
    };
    if let Err(e) = saved {
        warn!(error = %e, "could not save the queue");
    }
}

/// Counts the time since the last look towards the song that was sounding then.
fn note_heard(app: &AppHandle, heard: &mut Heard, closing: bool) {
    let player = &app.state::<Playback>().player;
    let now = Instant::now();
    if let Some(looked) = heard.looked.take() {
        // Longer gaps mean the computer slept.
        heard.time += (now - looked).min(2 * LOOK_EVERY);
    }
    let sounding = player.audible();
    let key = if sounding {
        player.state().track.as_ref().map(play_key)
    } else {
        heard.key.clone()
    };
    if (closing || key != heard.key || heard.time >= HEARD_EVERY)
        && let Some(old) = heard.key.take()
        && !heard.time.is_zero()
    {
        let ms = std::mem::take(&mut heard.time).as_millis() as u64;
        if let Ok(db) = app.state::<AppState>().db.lock()
            && let Err(e) = db.add_heard(&old, ms)
        {
            warn!(error = %e, "could not note how long a song was heard");
        }
    }
    heard.key = key;
    heard.looked = sounding.then_some(now);
}
