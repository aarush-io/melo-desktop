//! Melo Together, wired to the player: the client from `melo-together`, and a thread that
//! carries out what its follow logic decides.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use melo_models::{PlaybackStatus, Repeat, Track};
use melo_together::client::{Saved, new_device_id};
use melo_together::follow::{
    Action, Deck, Follower, HostView, PUBLISH_DEBOUNCE_MS, Publisher, TICK_MS,
};
use melo_together::room::position_at;
use melo_together::{
    Control, DEFAULT_SERVER, Event, Identity, Notice, RoomState, RoomTrack, SPOTIFY_TRACK_PREFIX,
    Together, YTM_TRACK_PREFIX,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tracing::{info, warn};

use crate::playback::Playback;
use crate::state::AppState;

/// What is kept on disk: this install's id, and the room it is in.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Stored {
    device_id: String,
    saved: Option<Saved>,
}

enum Msg {
    Room(Box<RoomState>),
    PlayerChanged,
    Seeked,
    LocalPause(bool),
}

/// The app's Together client. Managed by Tauri.
pub struct TogetherService {
    pub client: Together,
    tx: Sender<Msg>,
    path: PathBuf,
    stored: Mutex<Stored>,
}

impl TogetherService {
    pub fn start(app: AppHandle, data_dir: &Path) -> Self {
        let path = data_dir.join("together.json");
        let mut stored: Stored = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if stored.device_id.is_empty() {
            stored.device_id = new_device_id();
            write_stored(&path, &stored);
        }
        let (tx, rx) = unbounded();
        let sink_app = app.clone();
        let sink_tx = tx.clone();
        let client = Together::new(
            Identity {
                device_id: stored.device_id.clone(),
                display_name: default_name(),
                avatar_url: None,
            },
            move |event| on_event(&sink_app, &sink_tx, event),
        );
        let worker_app = app.clone();
        let spawned = std::thread::Builder::new()
            .name("melo-together-sync".into())
            .spawn(move || run(&worker_app, &rx));
        if let Err(e) = spawned {
            warn!(error = %e, "Together can't follow the player");
        }
        Self {
            client,
            tx,
            path,
            stored: Mutex::new(stored),
        }
    }

    /// Comes back into the room the app was in when it closed.
    pub fn restore(&self) {
        let saved = self.stored.lock().ok().and_then(|s| s.saved.clone());
        if let Some(saved) = saved {
            info!("coming back into the room from last time");
            self.client.restore(saved);
        }
    }

    /// Whether the app is in a room, or coming back into the one from last time.
    pub fn in_room(&self) -> bool {
        self.client.state().in_room() || self.stored.lock().is_ok_and(|s| s.saved.is_some())
    }

    /// Uses the name from the settings, if there is one, from the next join on.
    pub fn set_name(&self, name: &str) {
        let device_id = self
            .stored
            .lock()
            .map(|s| s.device_id.clone())
            .unwrap_or_default();
        let name = name.trim();
        self.client.set_identity(Identity {
            device_id,
            display_name: if name.is_empty() {
                default_name()
            } else {
                name.to_string()
            },
            avatar_url: None,
        });
    }

    fn save(&self, saved: Option<Saved>) {
        if let Ok(mut stored) = self.stored.lock() {
            stored.saved = saved;
            write_stored(&self.path, &stored);
        }
    }
}

fn write_stored(path: &Path, stored: &Stored) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match serde_json::to_vec(stored) {
        Ok(bytes) => {
            if let Err(e) = std::fs::write(path, bytes) {
                warn!(error = %e, "couldn't keep the Together room");
            }
        }
        Err(e) => warn!(error = %e, "couldn't keep the Together room"),
    }
}

/// The name others see when none is set: the computer's name, else Melo's.
fn default_name() -> String {
    ["COMPUTERNAME", "HOSTNAME"]
        .iter()
        .find_map(|k| std::env::var(k).ok())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "Melo Desktop".into())
}

/// The server new rooms go on: the one in the settings, else Melo's own.
pub fn server(app: &AppHandle) -> String {
    let set = app.state::<AppState>().settings().together_server;
    if set.trim().is_empty() {
        DEFAULT_SERVER.to_string()
    } else {
        set
    }
}

fn on_event(app: &AppHandle, tx: &Sender<Msg>, event: Event) {
    match event {
        Event::State(state) => {
            let _ = app.emit("together://state", &*state);
            let _ = tx.send(Msg::Room(state));
        }
        Event::Notice(notice) => {
            let _ = app.emit("together://notice", notice);
        }
        Event::Ended(reason) => {
            let _ = app.emit("together://ended", reason);
        }
        Event::Saved(saved) => {
            if let Some(service) = app.try_state::<TogetherService>() {
                service.save(saved);
            }
        }
    }
}

/// Tells the sync thread the player changed. Called from the player's event callback, so it
/// only sends a message.
pub fn player_changed(app: &AppHandle) {
    if let Some(service) = app.try_state::<TogetherService>() {
        let _ = service.tx.send(Msg::PlayerChanged);
    }
}

/// What a person did to the player, checked against the room before it happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Play,
    Pause,
    Toggle,
    Seek,
    /// Next, previous, jumping, or changing the queue.
    Skip,
}

/// Whether the player may do `op` itself. A listener's skips and seeks belong to the host;
/// pausing stays their own, and playing again catches up with the room.
pub fn allow(app: &AppHandle, op: Op) -> bool {
    let Some(service) = app.try_state::<TogetherService>() else {
        return true;
    };
    let room = service.client.state();
    if room.is_host() {
        if op == Op::Seek {
            let _ = service.tx.send(Msg::Seeked);
        }
        return true;
    }
    if !room.following() {
        return true;
    }
    let playing = app.state::<Playback>().player.state().status == PlaybackStatus::Playing;
    match op {
        Op::Pause => {
            let _ = service.tx.send(Msg::LocalPause(true));
            true
        }
        Op::Toggle if playing => {
            let _ = service.tx.send(Msg::LocalPause(true));
            true
        }
        Op::Play | Op::Toggle => {
            let _ = service.tx.send(Msg::LocalPause(false));
            false
        }
        Op::Seek | Op::Skip => {
            let _ = app.emit("together://notice", Notice::HostControls);
            false
        }
    }
}

/// Sends a listener's songs to the room instead of their own queue. True when it did, so the
/// caller leaves the player alone.
pub fn queue_from_listener(app: &AppHandle, tracks: &[Track], play_next: bool) -> bool {
    let Some(service) = app.try_state::<TogetherService>() else {
        return false;
    };
    let room_tracks = tracks.iter().filter_map(room_track).collect();
    service.client.queue_from_listener(room_tracks, play_next)
}

/// True when this device follows a room's host, for files nobody else can play.
pub fn following(app: &AppHandle) -> bool {
    app.try_state::<TogetherService>()
        .is_some_and(|s| s.client.state().following())
}

/// A song's id in a room: its Spotify URI, or its YouTube Music id.
pub fn room_id(track: &Track) -> Option<String> {
    if let Some(uri) = track
        .spotify_uri
        .as_deref()
        .filter(|u| u.starts_with(SPOTIFY_TRACK_PREFIX))
    {
        return Some(uri.to_string());
    }
    track
        .video_id
        .as_deref()
        .filter(|v| !v.is_empty())
        .map(|v| format!("{YTM_TRACK_PREFIX}{v}"))
}

/// A player track as a room shows it, if others can play it.
pub fn room_track(track: &Track) -> Option<RoomTrack> {
    Some(RoomTrack {
        video_id: room_id(track)?,
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone().unwrap_or_default(),
        thumbnail_url: track.art_url.clone().filter(|u| u.starts_with("https://")),
        duration_ms: (track.duration_ms > 0).then_some(track.duration_ms),
        from_autoplay: false,
        added_by: None,
    })
}

/// A room's song as a track the player can fetch.
pub fn player_track(room: &RoomTrack) -> Option<Track> {
    let base = Track {
        id: crate::youtube::track_id(&room.video_id),
        title: room.title.clone(),
        artist: room.artist.clone(),
        album: Some(room.album.clone()).filter(|a| !a.is_empty()),
        duration_ms: room.duration_ms.unwrap_or(0),
        art_url: room.artwork(),
        ..Default::default()
    };
    if let Some(id) = room.youtube_id() {
        return Some(Track {
            id: crate::youtube::track_id(id),
            video_id: Some(id.to_string()),
            ..base
        });
    }
    room.spotify_uri().map(|uri| Track {
        spotify_uri: Some(uri.to_string()),
        ..base
    })
}

fn player_tracks(room: &[RoomTrack]) -> Vec<Track> {
    room.iter().filter_map(player_track).collect()
}

/// The sync thread: follows the room as a listener, publishes the player as a host.
fn run(app: &AppHandle, rx: &Receiver<Msg>) {
    let started = Instant::now();
    let now_ms = || started.elapsed().as_millis() as i64;
    let tick = Duration::from_millis(TICK_MS);
    let mut room = RoomState::default();
    let mut follower = Follower::new();
    let mut publisher = Publisher::new();
    let mut role: Option<(String, bool)> = None;
    let mut publish_at: Option<Instant> = None;
    let mut next_tick = Instant::now() + tick;
    loop {
        let wake = publish_at.map_or(next_tick, |p| p.min(next_tick));
        let msg = rx.recv_timeout(wake.saturating_duration_since(Instant::now()));
        let Some(service) = app.try_state::<TogetherService>() else {
            continue;
        };
        let Some(playback) = app.try_state::<Playback>() else {
            continue;
        };
        let player = &playback.player;
        let client = &service.client;
        match msg {
            Ok(Msg::Room(state)) => {
                room = *state;
                let now_role = room.code.clone().map(|c| (c, room.is_host()));
                if now_role != role {
                    role = now_role;
                    follower = Follower::new();
                    publisher = Publisher::new();
                    if room.following() {
                        // The host decides what comes next.
                        player.set_repeat(Repeat::Off);
                        player.set_shuffle(false);
                    }
                }
                if room.is_host() {
                    if room.connection == melo_together::Connection::Live && !publisher.started() {
                        publish_at.get_or_insert(Instant::now());
                    }
                    adopt_guest_additions(player, &mut publisher, &room);
                } else if room.following() {
                    follow(client, player, &mut follower, &room, now_ms());
                }
            }
            Ok(Msg::PlayerChanged) => {
                if room.is_host() {
                    publish_at = Some(Instant::now() + Duration::from_millis(PUBLISH_DEBOUNCE_MS));
                }
            }
            Ok(Msg::Seeked) => {
                publisher.seeked();
                publish_at = Some(Instant::now() + Duration::from_millis(PUBLISH_DEBOUNCE_MS));
            }
            Ok(Msg::LocalPause(paused)) => {
                follower.set_locally_paused(paused);
                if !paused {
                    follow(client, player, &mut follower, &room, now_ms());
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => return,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
        }
        if let Some(at) = publish_at
            && Instant::now() >= at
        {
            publish_at = None;
            if room.is_host() && room.connection == melo_together::Connection::Live {
                let view = host_view(player);
                let anchor = client.server_now_ms();
                let position = position_at(&room.playback, anchor);
                for control in publisher.publish(&room, &view, position, anchor) {
                    client.send(&control);
                }
            }
        }
        if Instant::now() >= next_tick {
            next_tick = Instant::now() + tick;
            if room.is_host() && room.connection == melo_together::Connection::Live {
                let view = host_view(player);
                let anchor = client.server_now_ms();
                let position = position_at(&room.playback, anchor);
                if !publisher.started() {
                    publish_at.get_or_insert(Instant::now());
                } else if let Some(control) =
                    publisher.host_check(&room, &view, position, anchor, now_ms())
                {
                    client.send(&control);
                }
            } else if room.following() {
                follow(client, player, &mut follower, &room, now_ms());
            }
        }
    }
}

fn follow(
    client: &Together,
    player: &melo_player::Player,
    follower: &mut Follower,
    room: &RoomState,
    now_ms: i64,
) {
    let deck = deck(player);
    let want = position_at(&room.playback, client.server_now_ms());
    for action in follower.reconcile(room, want, &deck, now_ms) {
        match action {
            Action::Load {
                queue,
                start,
                position_ms,
                play,
            } => {
                let start_id = queue.get(start).map(|t| t.video_id.clone());
                let tracks = player_tracks(&queue);
                let start = start_id
                    .and_then(|id| {
                        tracks
                            .iter()
                            .position(|t| room_id(t).as_deref() == Some(&id))
                    })
                    .unwrap_or(0);
                if !tracks.is_empty() {
                    player.load_tracks(tracks, start, position_ms.max(0) as u64, play);
                }
            }
            Action::Seek(ms) => player.seek(ms.max(0) as u64),
            Action::PlayFrom(ms) => {
                player.seek(ms.max(0) as u64);
                player.play();
            }
            Action::Pause => player.pause(),
            Action::SetUpcoming(tracks) => player.replace_upcoming(player_tracks(&tracks)),
        }
    }
}

/// The queue without the similar songs Melo adds, which a room never gets.
fn own_queue(player: &melo_player::Player) -> melo_models::QueueView {
    let mut queue = player.queue();
    queue.tracks.truncate(queue.own);
    queue
}

fn deck(player: &melo_player::Player) -> Deck {
    let state = player.state();
    let queue = own_queue(player);
    let upcoming = match queue.index {
        Some(i) => queue.tracks[i + 1..]
            .iter()
            .map(|t| room_id(t).unwrap_or_default())
            .collect(),
        None => Vec::new(),
    };
    Deck {
        track_id: state.track.as_ref().and_then(room_id),
        position_ms: player.position_ms() as i64,
        playing: state.status == PlaybackStatus::Playing,
        ready: player.audible(),
        upcoming,
    }
}

fn host_view(player: &melo_player::Player) -> HostView {
    let state = player.state();
    let queue = own_queue(player);
    let from = queue.index.unwrap_or(0);
    let shared: Vec<RoomTrack> = queue
        .tracks
        .iter()
        .skip(from)
        .filter_map(room_track)
        .take(melo_together::control::MAX_QUEUE)
        .collect();
    HostView {
        current: state.track.as_ref().and_then(room_track),
        current_key: player.current_key(),
        queue: shared,
        position_ms: player.position_ms() as i64,
        playing: state.status == PlaybackStatus::Playing,
        ready: player.audible(),
    }
}

/// Puts songs listeners added to the room into the host's queue, after the song they follow.
fn adopt_guest_additions(
    player: &melo_player::Player,
    publisher: &mut Publisher,
    room: &RoomState,
) {
    for (track, before) in publisher.guest_additions(room) {
        let Some(new) = player_track(&track) else {
            continue;
        };
        let queue = own_queue(player);
        let from = queue.index.unwrap_or(0);
        let at = before
            .and_then(|id| {
                queue.tracks[from..]
                    .iter()
                    .position(|t| room_id(t).as_deref() == Some(id.as_str()))
                    .map(|i| from + i + 1)
            })
            .unwrap_or(queue.tracks.len());
        player.insert_at(at, vec![new]);
    }
}

/// Sends a control from the UI, such as removing a member.
pub fn send(app: &AppHandle, control: &Control) {
    if let Some(service) = app.try_state::<TogetherService>() {
        service.client.send(control);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_cross_between_the_player_and_the_room() {
        let yt = Track {
            title: "Kesariya".into(),
            video_id: Some("abc".into()),
            duration_ms: 268_000,
            ..Default::default()
        };
        let room = room_track(&yt).unwrap();
        assert_eq!(room.video_id, "ytm:track:abc");
        let back = player_track(&room).unwrap();
        assert_eq!(back.video_id.as_deref(), Some("abc"));
        assert_eq!(back.id, crate::youtube::track_id("abc"));

        // A Spotify song keeps its Spotify id even once it has a YouTube match.
        let sp = Track {
            spotify_uri: Some("spotify:track:1".into()),
            video_id: Some("xyz".into()),
            ..Default::default()
        };
        assert_eq!(room_id(&sp).as_deref(), Some("spotify:track:1"));
        let back = player_track(&room_track(&sp).unwrap()).unwrap();
        assert_eq!(back.spotify_uri.as_deref(), Some("spotify:track:1"));
        assert!(back.video_id.is_none());

        // A file on this computer is not shared.
        let file = Track {
            path: "/music/a.flac".into(),
            ..Default::default()
        };
        assert!(room_track(&file).is_none());
    }
}
