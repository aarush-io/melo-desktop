//! Keeps the music going once the queue ends: looks up songs like the last one on YouTube
//! Music, and puts them after the listener's own. [`Similar`] decides when.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use melo_models::{SimilarView, Track};
use melo_player::{Ask, Rules, Similar};
use tauri::{AppHandle, Emitter, Listener, Manager};
use tracing::{info, warn};

use crate::playback::Playback;
use crate::state::AppState;
use crate::together::TogetherService;
use crate::youtube::{YouTubeService, queued_track};

/// How often to look while nothing changes, for a lookup that is due another try.
const LOOK_EVERY: Duration = Duration::from_secs(5);

/// Similar songs, and the token that brings more, or why there are none.
type Found = Result<(Vec<Track>, Option<String>), String>;

enum Msg {
    /// The player or a room changed.
    Look,
    Settings,
    Found(Box<(Ask, Found)>),
}

/// Managed by Tauri.
pub struct SimilarSongs {
    tx: Sender<Msg>,
    view: Mutex<SimilarView>,
}

impl SimilarSongs {
    /// Called from the player's event callback, so it only sends a message.
    pub fn player_changed(&self) {
        let _ = self.tx.send(Msg::Look);
    }

    pub fn view(&self) -> SimilarView {
        self.view.lock().map(|v| v.clone()).unwrap_or_default()
    }
}

/// Starts following the player. Called once the player and Together are ready.
pub fn start(app: &AppHandle) {
    let (tx, rx) = unbounded();
    let settings_tx = tx.clone();
    app.listen("settings://changed", move |_| {
        let _ = settings_tx.send(Msg::Settings);
    });
    let room_tx = tx.clone();
    app.listen("together://state", move |_| {
        let _ = room_tx.send(Msg::Look);
    });
    app.manage(SimilarSongs {
        tx: tx.clone(),
        view: Mutex::default(),
    });
    // The queue from last time is back already, so there is something to say about it.
    let _ = tx.send(Msg::Look);
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("melo-similar".into())
        .spawn(move || run(&worker, &tx, &rx));
    if let Err(e) = spawned {
        warn!(error = %e, "Melo won't look for similar songs");
    }
}

fn run(app: &AppHandle, tx: &Sender<Msg>, rx: &Receiver<Msg>) {
    let mut similar = Similar::default();
    let mut rules = rules(app);
    loop {
        let first = rx.recv_timeout(LOOK_EVERY);
        if matches!(first, Err(RecvTimeoutError::Disconnected)) {
            return;
        }
        let Some(playback) = app.try_state::<Playback>() else {
            continue;
        };
        let player = &playback.player;
        let mut found = Vec::new();
        for msg in first.into_iter().chain(rx.try_iter()) {
            match msg {
                Msg::Look => {}
                Msg::Settings => rules = self::rules(app),
                Msg::Found(answer) => found.push(*answer),
            }
        }
        rules.room = app
            .try_state::<TogetherService>()
            .is_some_and(|t| t.in_room());
        // First, so an answer for a queue that is gone by now isn't taken.
        let mut step = similar.step(Instant::now(), rules, &player.ending());
        for (ask, result) in found {
            if !similar.wanted(&ask) {
                continue;
            }
            match result {
                Ok((tracks, token)) => {
                    let added = player.add_similar(tracks);
                    info!(added, "similar songs");
                    similar.found(&ask, added, token);
                }
                Err(e) => {
                    warn!(error = %e, "could not look for similar songs");
                    similar.failed(&ask, Instant::now());
                }
            }
            step = similar.step(Instant::now(), rules, &player.ending());
        }
        if step.drop {
            player.drop_similar();
        }
        if let Some(ask) = step.ask {
            look_up(app, tx, ask);
        }
        show(app, step.view);
    }
}

fn rules(app: &AppHandle) -> Rules {
    let settings = app.state::<AppState>().settings();
    Rules {
        on: settings.similar_songs,
        offline: settings.offline_mode,
        room: false,
    }
}

/// Tells the UI, when something changed.
fn show(app: &AppHandle, view: SimilarView) {
    let Some(state) = app.try_state::<SimilarSongs>() else {
        return;
    };
    let Ok(mut shown) = state.view.lock() else {
        return;
    };
    if *shown != view {
        let _ = app.emit("player://similar", &view);
        *shown = view;
    }
}

/// Asks YouTube Music in the background, so a slow answer doesn't hold up the rest.
fn look_up(app: &AppHandle, tx: &Sender<Msg>, ask: Ask) {
    let (app, answer) = (app.clone(), tx.clone());
    let asked = ask.clone();
    let spawned = std::thread::Builder::new()
        .name("melo-similar-lookup".into())
        .spawn(move || {
            let result = songs_like(&app, &asked);
            let _ = answer.send(Msg::Found(Box::new((asked, result))));
        });
    if let Err(e) = spawned {
        let _ = tx.send(Msg::Found(Box::new((ask, Err(e.to_string())))));
    }
}

fn songs_like(app: &AppHandle, ask: &Ask) -> Found {
    let yt = app.state::<YouTubeService>().yt.clone();
    let video_id = if let Some(id) = &ask.like.video_id {
        id.clone()
    } else if ask.like.spotify_uri.is_some() {
        // A Spotify song that hasn't played yet has no match on YouTube Music so far.
        match crate::spotify::find_matches(&yt, app, &ask.like) {
            Ok(ids) => match ids.into_iter().next() {
                Some(id) => id,
                None => return Ok((Vec::new(), None)),
            },
            // It has none, as opposed to the network failing.
            Err(_) if crate::network::reachable() => return Ok((Vec::new(), None)),
            Err(e) => return Err(e),
        }
    } else {
        return Ok((Vec::new(), None));
    };
    let (songs, token) = yt
        .radio(&video_id, ask.token.as_deref())
        .map_err(|e| e.to_string())?;
    Ok((songs.iter().map(queued_track).collect(), token))
}
