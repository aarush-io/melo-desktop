//! The client half of Melo Together: membership, the socket, the clock and the room's state.
//!
//! The socket is a loop, not a connection with error handling: a laptop loses its connection
//! over and over (sleep, a Wi-Fi change, the server restarting) and has to heal every time
//! without anyone touching it. The membership is handed to the app to keep ([`Saved`]), so a
//! restarted app comes back into the same room.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use melo_net::Http;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{debug, info, warn};
use tungstenite::{Message, WebSocket};

use crate::clock::ServerClock;
use crate::control::{Control, DEFAULT_SIZE, MAX_QUEUE, MAX_SIZE, MIN_SIZE};
use crate::invite::RoomInvite;
use crate::models::{
    ApiError, JoinRequest, RoomListing, RoomListingPage, RoomMembership, RoomPreview, RoomTrack,
    shareable_id,
};
use crate::room::{Connection, Effect, EndReason, Notice, RoomState, ServerFrame, position_at};
use crate::socket::{self, ConnectError, Stream};
use crate::{Error, Result};

const PING_BURST: u32 = 4;
const PING_BURST_GAP: Duration = Duration::from_millis(300);
const PING_EVERY: Duration = Duration::from_secs(15);
const REPORT_EVERY: Duration = Duration::from_secs(10);
const MAX_BACKOFF_MS: u64 = 30_000;
/// How long a room the server forgot is looked for again before it counts as gone.
const REVIVE_WINDOW: Duration = Duration::from_secs(3 * 60);
const REVIVE_RETRY: Duration = Duration::from_secs(4);
/// Refusals that may pass: the room is not back yet, or the server is still starting.
const RETRY_REVIVE: &[&str] = &[
    "no_such_party",
    "create_rate_limited",
    "server_full",
    "http_502",
    "http_503",
    "http_504",
];
/// How long the host's "end" has to reach the others before this device leaves anyway.
const END_GRACE: Duration = Duration::from_millis(1500);
/// A room outlives the app for at most this long; the server ends every room after 12 hours.
pub const RESTORE_WINDOW_MS: i64 = 12 * 60 * 60 * 1000;
pub const MAX_NAME: usize = 40;
pub const MAX_ROOM_NAME: usize = 48;

/// Who this device is to a room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    /// Stable for this install; a room knows a returning device by it.
    pub device_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

/// A membership worth keeping across restarts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub code: String,
    pub server: String,
    pub token: String,
    pub joined_at_ms: i64,
}

/// What the client tells the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The room changed. Sent after every change, with the whole state.
    State(Box<RoomState>),
    Notice(Notice),
    /// This device was put out of a room it did not leave itself.
    Ended(EndReason),
    /// The membership to keep, or `None` to forget it.
    Saved(Option<Saved>),
}

type Sink = Arc<dyn Fn(Event) + Send + Sync>;

struct Session {
    tx: Sender<Value>,
    stop: Arc<AtomicBool>,
}

struct Shared {
    http: Http,
    clock: ServerClock,
    state: Mutex<RoomState>,
    token: Mutex<Option<String>>,
    session: Mutex<Option<Session>>,
    identity: Mutex<Identity>,
    /// Joins, creates and leaves happen one at a time.
    membership: Mutex<()>,
    /// Songs this listener sent to the room's queue that the room has not shown yet.
    awaiting_add: Mutex<HashSet<String>>,
    generation: AtomicU64,
    sink: Sink,
}

/// A device's place in Melo Together. Cheap to clone; every clone is the same client.
#[derive(Clone)]
pub struct Together {
    shared: Arc<Shared>,
}

impl Together {
    pub fn new(identity: Identity, sink: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self {
            shared: Arc::new(Shared {
                http: Http::new(),
                clock: ServerClock::new(),
                state: Mutex::new(RoomState::default()),
                token: Mutex::new(None),
                session: Mutex::new(None),
                identity: Mutex::new(identity),
                membership: Mutex::new(()),
                awaiting_add: Mutex::new(HashSet::new()),
                generation: AtomicU64::new(0),
                sink: Arc::new(sink),
            }),
        }
    }

    /// Updates the name and picture the room sees from the next join on.
    pub fn set_identity(&self, identity: Identity) {
        *lock(&self.shared.identity) = identity;
    }

    pub fn state(&self) -> RoomState {
        lock(&self.shared.state).clone()
    }

    /// The server's clock read from here, or `None` before the first round trip.
    pub fn server_now_ms(&self) -> Option<i64> {
        self.shared.clock.server_now_ms()
    }

    /// Where this device should be in the room's song right now.
    pub fn position_ms(&self) -> Option<i64> {
        position_at(&lock(&self.shared.state).playback, self.server_now_ms())
    }

    /// Makes a room on `server` with this device as its host.
    pub fn create(
        &self,
        server: &str,
        name: &str,
        discoverable: bool,
        guests_can_queue: bool,
        max_members: Option<u32>,
    ) -> Result<String> {
        let _guard = lock(&self.shared.membership);
        let server = clean_server(server)?;
        if lock(&self.shared.state).in_room() {
            self.leave_locked(None);
        }
        let mut request = self.request();
        request.name = Some(name.trim().chars().take(MAX_ROOM_NAME).collect());
        request.discoverable = Some(discoverable);
        request.guests_can_queue = Some(guests_can_queue);
        request.max_members = Some(
            max_members
                .unwrap_or(DEFAULT_SIZE)
                .clamp(MIN_SIZE, MAX_SIZE),
        );
        let membership: RoomMembership =
            self.post(&format!("{server}/api/parties"), &request, None)?;
        Ok(self.enter(&server, membership))
    }

    /// Joins the room an invite names, on its own server or else `default_server`.
    pub fn join(&self, invite: &RoomInvite, default_server: &str) -> Result<String> {
        let _guard = lock(&self.shared.membership);
        let server = clean_server(invite.server.as_deref().unwrap_or(default_server))?;
        let code = invite.code.to_ascii_uppercase();
        {
            let state = lock(&self.shared.state);
            if state.code.as_deref() == Some(code.as_str())
                && state.server.as_deref() == Some(server.as_str())
            {
                return Ok(code);
            }
        }
        if lock(&self.shared.state).in_room() {
            self.leave_locked(None);
        }
        let membership: RoomMembership = self.post(
            &format!("{server}/api/parties/{code}/join"),
            &self.request(),
            None,
        )?;
        Ok(self.enter(&server, membership))
    }

    /// Comes back into a room kept from an earlier run, if it is recent enough.
    pub fn restore(&self, saved: Saved) -> bool {
        let _guard = lock(&self.shared.membership);
        if now_wall_ms() - saved.joined_at_ms > RESTORE_WINDOW_MS {
            self.emit(Event::Saved(None));
            return false;
        }
        *lock(&self.shared.token) = Some(saved.token);
        *lock(&self.shared.state) = RoomState {
            code: Some(saved.code),
            server: Some(saved.server),
            connection: Connection::Connecting,
            ..Default::default()
        };
        self.emit_state();
        self.connect();
        true
    }

    /// Who is in a room, without taking a place in it.
    pub fn preview(&self, invite: &RoomInvite, default_server: &str) -> Result<RoomPreview> {
        let server = clean_server(invite.server.as_deref().unwrap_or(default_server))?;
        let code = invite.code.to_ascii_uppercase();
        self.get(&format!("{server}/api/parties/{code}/preview"))
    }

    /// The rooms their hosts made discoverable on `server`.
    pub fn discoverable(&self, server: &str) -> Result<Vec<RoomListing>> {
        let server = clean_server(server)?;
        let page: RoomListingPage = self.get(&format!("{server}/api/parties"))?;
        Ok(page.rooms)
    }

    /// Gives up this device's place. A host leaving ends the room for everyone, unless
    /// `hand_to` names the member who takes it on.
    pub fn leave(&self, hand_to: Option<&str>) {
        let _guard = lock(&self.shared.membership);
        self.leave_locked(hand_to);
    }

    /// Ends the room for everyone. The host only; the server says so to anyone else.
    pub fn end(&self) {
        self.send(&Control::End);
        let me = self.clone();
        let code = lock(&self.shared.state).code.clone();
        thread::spawn(move || {
            thread::sleep(END_GRACE);
            let _guard = lock(&me.shared.membership);
            if lock(&me.shared.state).code == code && code.is_some() {
                me.leave_locked(None);
            }
        });
    }

    /// Sends a control to the room. Dropped quietly while the socket is down; the host's
    /// publisher sends the whole picture again once it is back.
    pub fn send(&self, control: &Control) {
        self.send_frame(control.to_frame());
    }

    /// Sends a listener's "add to queue" to the room. True when this device follows a room, so
    /// the caller leaves its own queue alone; the host's player takes the songs from there.
    pub fn queue_from_listener(&self, tracks: Vec<RoomTrack>, play_next: bool) -> bool {
        let state = self.state();
        if !state.following() {
            return false;
        }
        let shared: Vec<RoomTrack> = tracks
            .into_iter()
            .filter(|t| shareable_id(&t.video_id))
            .take(MAX_QUEUE - 1)
            .collect();
        if !state.guests_can_queue {
            self.emit(Event::Notice(Notice::HostControls));
        } else if shared.is_empty() {
            self.emit(Event::Notice(Notice::NotShareable));
        } else {
            *lock(&self.shared.awaiting_add) = shared.iter().map(|t| t.video_id.clone()).collect();
            self.send(&Control::QueueAdd {
                tracks: shared,
                play_next,
            });
        }
        true
    }

    // ---------------------------------------------------------------------------- membership --

    fn request(&self) -> JoinRequest {
        let identity = lock(&self.shared.identity).clone();
        let name: String = identity
            .display_name
            .trim()
            .chars()
            .take(MAX_NAME)
            .collect();
        JoinRequest {
            user_id: identity.device_id.clone(),
            device_id: identity.device_id,
            display_name: if name.is_empty() { "Melo".into() } else { name },
            avatar_url: identity.avatar_url.filter(|u| u.starts_with("https://")),
            ..Default::default()
        }
    }

    fn enter(&self, server: &str, membership: RoomMembership) -> String {
        let code = membership.code.clone();
        *lock(&self.shared.token) = Some(membership.token.clone());
        self.shared.clock.reset();
        {
            let mut state = lock(&self.shared.state);
            *state = RoomState {
                code: Some(code.clone()),
                server: Some(server.to_string()),
                you: Some(membership.you),
                connection: Connection::Connecting,
                ..Default::default()
            };
            state.adopt(membership.party);
            state.code = Some(code.clone());
        }
        self.emit(Event::Saved(Some(Saved {
            code: code.clone(),
            server: server.to_string(),
            token: membership.token,
            joined_at_ms: now_wall_ms(),
        })));
        self.emit_state();
        self.connect();
        code
    }

    fn leave_locked(&self, hand_to: Option<&str>) {
        let state = self.state();
        let Some(code) = state.code.clone() else {
            return;
        };
        let token = lock(&self.shared.token).clone();
        self.drop_membership();
        let host = state.is_host();
        if let (Some(server), Some(token)) = (state.server, token) {
            let query = match hand_to.filter(|_| host) {
                Some(id) => format!("?handTo={}", encode(id)),
                None => String::new(),
            };
            let auth = format!("Bearer {token}");
            let url = format!("{server}/api/parties/{code}/leave{query}");
            if let Err(e) = self
                .shared
                .http
                .raw("POST", &url, &[("Authorization", &auth)], None)
            {
                info!("leave left to the server's grace period: {e}");
            }
        }
    }

    fn drop_membership(&self) {
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(session) = lock(&self.shared.session).take() {
            session.stop.store(true, Ordering::SeqCst);
        }
        *lock(&self.shared.token) = None;
        self.shared.clock.reset();
        *lock(&self.shared.state) = RoomState::default();
        lock(&self.shared.awaiting_add).clear();
        self.emit(Event::Saved(None));
        self.emit_state();
    }

    fn ended_by(&self, reason: EndReason) {
        let was = self.state();
        if !was.in_room() {
            return;
        }
        self.drop_membership();
        // The host who ended the room needs no telling.
        if !(was.is_host() && reason == EndReason::Ended) {
            self.emit(Event::Ended(reason));
        }
    }

    // ------------------------------------------------------------------------------ socket --

    fn connect(&self) {
        let generation = self.shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        if let Some(old) = lock(&self.shared.session).replace(Session {
            tx,
            stop: stop.clone(),
        }) {
            old.stop.store(true, Ordering::SeqCst);
        }
        let me = self.clone();
        let spawned = thread::Builder::new()
            .name("melo-together".into())
            .spawn(move || me.socket_loop(generation, &stop, &rx));
        if let Err(e) = spawned {
            warn!("couldn't start the room's connection: {e}");
        }
    }

    fn current(&self, generation: u64, stop: &AtomicBool) -> bool {
        !stop.load(Ordering::SeqCst) && self.shared.generation.load(Ordering::SeqCst) == generation
    }

    fn socket_loop(&self, generation: u64, stop: &AtomicBool, rx: &Receiver<Value>) {
        let mut backoff_ms: u64 = 1_000;
        let mut refusals = 0;
        loop {
            if !self.current(generation, stop) {
                return;
            }
            let (code, server) = {
                let state = lock(&self.shared.state);
                match (state.code.clone(), state.server.clone()) {
                    (Some(c), Some(s)) => (c, s),
                    _ => return,
                }
            };
            let Some(token) = lock(&self.shared.token).clone() else {
                return;
            };
            self.update(|s| s.connection = Connection::Connecting);
            let url = format!("{}/ws/parties/{code}", ws_base(&server));
            match socket::connect(&url, &token) {
                Ok(ws) => {
                    backoff_ms = 1_000;
                    refusals = 0;
                    self.update(|s| {
                        s.connection = Connection::Live;
                        s.error = None;
                    });
                    if self.session(ws, generation, stop, rx) == Outcome::Finished {
                        return;
                    }
                }
                Err(ConnectError::Status(status @ (401 | 404))) => {
                    warn!("the room refused the connection ({status})");
                    refusals += 1;
                    // A refusal may be a room that no longer exists (the server restarted, or
                    // the room ended while this device was away). Asked directly, the server
                    // says which.
                    if refusals >= 2 && self.room_is_gone(&server, &code, &token) {
                        let before = self.state();
                        let me = self.clone();
                        thread::spawn(move || me.revive(&server, &code, &before));
                        return;
                    }
                }
                Err(ConnectError::Status(status)) => warn!("room connection refused: {status}"),
                Err(ConnectError::Other(e)) => warn!("room connection dropped: {e}"),
            }
            if !self.current(generation, stop) || !lock(&self.shared.state).in_room() {
                return;
            }
            // The offset is not carried across a gap: it has not been measured since.
            self.shared.clock.reset();
            self.update(|s| {
                s.connection = Connection::Connecting;
                s.clock_synced = false;
            });
            // Jittered, so every device that lost the same server doesn't retry at once.
            let wait = backoff_ms / 2 + jitter(backoff_ms + 1);
            let until = Instant::now() + Duration::from_millis(wait);
            while Instant::now() < until {
                if !self.current(generation, stop) {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
            backoff_ms = (backoff_ms * 2).min(MAX_BACKOFF_MS);
        }
    }

    fn session(
        &self,
        mut ws: WebSocket<Stream>,
        generation: u64,
        stop: &AtomicBool,
        rx: &Receiver<Value>,
    ) -> Outcome {
        let started = Instant::now();
        let mut pings_sent = 0u32;
        let mut next_ping = started;
        let mut next_report = started + REPORT_EVERY;
        // Frames queued while the socket was down are stale; the publisher resends.
        while rx.try_recv().is_ok() {}
        loop {
            if !self.current(generation, stop) {
                let _ = ws.close(None);
                let _ = ws.flush();
                return Outcome::Finished;
            }
            loop {
                match rx.try_recv() {
                    Ok(frame) => {
                        if let Err(e) = ws.send(Message::text(frame.to_string())) {
                            debug!("frame not sent: {e}");
                            return Outcome::Dropped;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return Outcome::Finished,
                }
            }
            let now = Instant::now();
            if now >= next_ping {
                let ping = json!({ "type": "ping", "clientMs": self.shared.clock.now_ms() });
                if ws.send(Message::text(ping.to_string())).is_err() {
                    return Outcome::Dropped;
                }
                // A burst on arrival for an accurate first offset, then a slow trickle.
                pings_sent += 1;
                next_ping = now
                    + if pings_sent < PING_BURST {
                        PING_BURST_GAP
                    } else {
                        PING_EVERY
                    };
            }
            if now >= next_report {
                next_report = now + REPORT_EVERY;
                // It decides nothing; it keeps the place alive and makes drift visible.
                if let Some(position) = self.position_ms() {
                    let playing = lock(&self.shared.state).playback.is_playing;
                    let report =
                        json!({ "type": "report", "positionMs": position, "isPlaying": playing });
                    if ws.send(Message::text(report.to_string())).is_err() {
                        return Outcome::Dropped;
                    }
                }
            }
            match ws.read() {
                Ok(Message::Text(text)) => {
                    let received = self.shared.clock.now_ms();
                    let frame = ServerFrame::parse(text.as_str());
                    if let Some(outcome) = self.on_frame(&mut ws, frame, received) {
                        return outcome;
                    }
                }
                Ok(Message::Close(_)) => return Outcome::Dropped,
                Ok(_) => {}
                Err(e) if socket::timed_out(&e) => {}
                Err(e) => {
                    debug!("room socket dropped: {e}");
                    return Outcome::Dropped;
                }
            }
        }
    }

    fn on_frame(
        &self,
        ws: &mut WebSocket<Stream>,
        frame: ServerFrame,
        received: i64,
    ) -> Option<Outcome> {
        if let ServerFrame::Pong {
            client_ms,
            server_ms,
        } = frame
        {
            self.shared.clock.record(client_ms, server_ms, received);
            let (synced, round_trip) = (
                self.shared.clock.synced(),
                self.shared.clock.round_trip_ms(),
            );
            let changed = {
                let mut state = lock(&self.shared.state);
                let changed = state.clock_synced != synced;
                state.clock_synced = synced;
                state.round_trip_ms = round_trip;
                changed
            };
            if changed {
                self.emit_state();
            }
            return None;
        }
        let effects = lock(&self.shared.state).apply(&frame);
        if let ServerFrame::Queue { queue } = &frame {
            let mut awaiting = lock(&self.shared.awaiting_add);
            if !awaiting.is_empty() && queue.items.iter().any(|t| awaiting.contains(&t.video_id)) {
                awaiting.clear();
                drop(awaiting);
                self.emit(Event::Notice(Notice::AddedToRoom));
            }
        }
        if let ServerFrame::Error { error, .. } = &frame
            && matches!(error.as_deref(), Some("queue_full" | "host_only"))
        {
            lock(&self.shared.awaiting_add).clear();
        }
        self.emit_state();
        for effect in effects {
            match effect {
                Effect::SyncQueue => {
                    let _ = ws.send(Message::text(json!({ "type": "syncQueue" }).to_string()));
                }
                Effect::Notice(n) => self.emit(Event::Notice(n)),
                Effect::Ended(reason) => {
                    let _ = ws.close(None);
                    let _guard = lock(&self.shared.membership);
                    self.ended_by(reason);
                    return Some(Outcome::Finished);
                }
                Effect::Left => {
                    let _guard = lock(&self.shared.membership);
                    self.drop_membership();
                    return Some(Outcome::Finished);
                }
            }
        }
        None
    }

    fn room_is_gone(&self, server: &str, code: &str, token: &str) -> bool {
        let auth = format!("Bearer {token}");
        match self.shared.http.raw(
            "GET",
            &format!("{server}/api/parties/{code}"),
            &[("Authorization", &auth)],
            None,
        ) {
            Ok(reply) => matches!(reply.status, 401 | 404),
            Err(_) => false,
        }
    }

    /// Brings a room the server forgot back: the host makes it again under its code, with its
    /// name and settings, and republishes what it plays; a listener joins it once it is there.
    fn revive(&self, server: &str, code: &str, before: &RoomState) {
        let deadline = Instant::now() + REVIVE_WINDOW;
        loop {
            let result = {
                let _guard = lock(&self.shared.membership);
                // Left or moved to another room meanwhile: nothing to bring back.
                if lock(&self.shared.state).code.as_deref() != Some(code) {
                    return;
                }
                let (url, request) = if before.is_host() {
                    let mut request = self.request();
                    request.name = Some(before.name.clone());
                    request.discoverable = Some(before.discoverable);
                    request.guests_can_queue = Some(before.guests_can_queue);
                    request.max_members = Some(before.max_members.clamp(MIN_SIZE, MAX_SIZE));
                    request.code = Some(code.to_string());
                    (format!("{server}/api/parties"), request)
                } else {
                    (format!("{server}/api/parties/{code}/join"), self.request())
                };
                self.post::<RoomMembership>(&url, &request, None)
                    .map(|m| self.enter(server, m))
            };
            let failure = match result {
                Ok(_) => {
                    self.emit(Event::Notice(Notice::RoomBack));
                    return;
                }
                Err(e) => e,
            };
            let worth_retrying = match &failure {
                Error::Refused { code, .. } => RETRY_REVIVE.contains(&code.as_str()),
                _ => true,
            };
            if !worth_retrying || Instant::now() > deadline {
                info!("room not brought back: {failure}");
                let _guard = lock(&self.shared.membership);
                if lock(&self.shared.state).code.as_deref() == Some(code) {
                    self.ended_by(EndReason::Gone);
                }
                return;
            }
            thread::sleep(REVIVE_RETRY);
        }
    }

    // ----------------------------------------------------------------------------- plumbing --

    fn send_frame(&self, frame: Value) {
        if let Some(session) = lock(&self.shared.session).as_ref() {
            let _ = session.tx.send(frame);
        }
    }

    fn update(&self, change: impl FnOnce(&mut RoomState)) {
        change(&mut lock(&self.shared.state));
        self.emit_state();
    }

    fn emit_state(&self) {
        let state = self.state();
        self.emit(Event::State(Box::new(state)));
    }

    fn emit(&self, event: Event) {
        (self.shared.sink)(event);
    }

    fn post<T: DeserializeOwned>(
        &self,
        url: &str,
        body: &impl Serialize,
        bearer: Option<&str>,
    ) -> Result<T> {
        let body = serde_json::to_vec(body).map_err(|e| Error::Other(e.to_string()))?;
        let auth = bearer.map(|t| format!("Bearer {t}"));
        let mut headers = vec![("Content-Type", "application/json")];
        if let Some(auth) = &auth {
            headers.push(("Authorization", auth));
        }
        let reply = self.shared.http.raw("POST", url, &headers, Some(&body))?;
        read_reply(reply.status, &reply.body)
    }

    fn get<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        let reply = self.shared.http.raw("GET", url, &[], None)?;
        read_reply(reply.status, &reply.body)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// The socket dropped; connect again.
    Dropped,
    /// This session is over: left, ended, or replaced.
    Finished,
}

fn read_reply<T: DeserializeOwned>(status: u16, body: &[u8]) -> Result<T> {
    if !(200..300).contains(&status) {
        let error: ApiError = serde_json::from_slice(body).unwrap_or_default();
        return Err(Error::Refused {
            code: if error.error.is_empty() {
                format!("http_{status}")
            } else {
                error.error
            },
            message: if error.message.trim().is_empty() {
                format!("The Together server said {status}.")
            } else {
                error.message
            },
            status,
        });
    }
    serde_json::from_slice(body).map_err(|e| Error::Parse(e.to_string()))
}

fn clean_server(server: &str) -> Result<String> {
    crate::invite::sanitize_server(server).ok_or_else(|| Error::Refused {
        code: "no_server".into(),
        message: "Set a Together server first.".into(),
        status: 0,
    })
}

fn ws_base(server: &str) -> String {
    if let Some(rest) = server.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = server.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        server.to_string()
    }
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn now_wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn jitter(below: u64) -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as u64);
    let mixed = nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (nanos >> 7);
    mixed % below.max(1)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A new random device id for a fresh install.
pub fn new_device_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_carry_the_servers_reason() {
        let err = read_reply::<Value>(
            409,
            br#"{"error":"party_full","message":"This room is full."}"#,
        )
        .unwrap_err();
        match err {
            Error::Refused {
                code,
                message,
                status,
            } => {
                assert_eq!(code, "party_full");
                assert_eq!(message, "This room is full.");
                assert_eq!(status, 409);
            }
            other => panic!("{other:?}"),
        }
        let err = read_reply::<Value>(503, b"<html>").unwrap_err();
        assert!(matches!(err, Error::Refused { code, .. } if code == "http_503"));
    }

    #[test]
    fn socket_addresses_follow_the_server() {
        assert_eq!(ws_base("https://a.example"), "wss://a.example");
        assert_eq!(ws_base("http://127.0.0.1:8000"), "ws://127.0.0.1:8000");
        assert_eq!(encode("m 1/x"), "m%201%2Fx");
        assert!(jitter(10) < 10);
    }
}
