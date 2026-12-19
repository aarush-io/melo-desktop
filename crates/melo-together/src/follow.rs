//! Keeping this device's player and its room in step, as decisions the app carries out.
//!
//! **On the host** the player is the truth. Its changes (track, queue, play, pause, seek) are
//! published, each pinned to the server instant it happened at, and a slow check re-anchors the
//! room when the host's own playback stalled. Songs a listener adds arrive in the room's queue
//! and go into the host's player right after the song they follow ([`Publisher`]).
//!
//! **On a listener** the room is the truth ([`Follower`]). Pausing stays the listener's own: it
//! mutes this device, and playing again catches up with the room. A seek is audible, so drift
//! is corrected only past [`DRIFT_LIMIT_MS`] on a few readings in a row, then left to settle; a
//! correction also learns how long this device takes to start again after a seek and aims that
//! far ahead next time.
//!
//! Nothing here touches a player: each call takes a reading of the player ([`Deck`]) and the
//! room, and returns what to do. The numbers are the ones Melo for Android uses, so a phone and
//! a PC in one room converge the same way.

use std::collections::HashSet;

use crate::control::{Control, MAX_QUEUE};
use crate::models::RoomTrack;
use crate::room::{RoomState, queue_index_of};

/// How often the app should call [`Follower::reconcile`] or [`Publisher::host_check`].
pub const TICK_MS: u64 = 700;
/// Past this two devices in one room are heard as an echo; below it two decoders simply differ.
pub const DRIFT_LIMIT_MS: i64 = 250;
pub const DRIFT_STRIKES: u32 = 3;
pub const DRIFT_COOLDOWN_MS: i64 = 6_000;
pub const PAUSED_TOLERANCE_MS: i64 = 400;
pub const ALIGN_TOLERANCE_MS: i64 = 150;
pub const SETTLE_MS: i64 = 2_500;
pub const MAX_SEEK_LEAD_MS: i64 = 1_500;
pub const SETTLE_READINGS: usize = 3;
pub const MAX_LEAD_STEP_MS: i64 = 400;
/// How long the app waits after a player change before publishing, so a burst sends once.
pub const PUBLISH_DEBOUNCE_MS: u64 = 150;
pub const HOST_CHECK_MS: i64 = 2_000;
pub const HOST_DRIFT_LIMIT_MS: i64 = 400;

/// A reading of this device's player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Deck {
    /// The current song's room id, or `None` for nothing or a song nobody else can play.
    pub track_id: Option<String>,
    pub position_ms: i64,
    /// Whether the player means to play (playing, or fetching a song it will then play).
    pub playing: bool,
    /// Whether the audio is actually moving: playing, and not fetching or buffering.
    pub ready: bool,
    /// The room ids of the songs after the current one, in order.
    pub upcoming: Vec<String>,
}

/// What a listener's player should do.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Put the room's running order on the player, starting at `start`, `position_ms` in.
    Load {
        queue: Vec<RoomTrack>,
        start: usize,
        position_ms: i64,
        play: bool,
    },
    Seek(i64),
    /// Seek, then play.
    PlayFrom(i64),
    Pause,
    /// Replace the songs after the current one with these, leaving the current one alone.
    SetUpcoming(Vec<RoomTrack>),
}

/// A listener's side of the room.
#[derive(Debug, Default)]
pub struct Follower {
    loading_id: Option<String>,
    aligned_seq: Option<i64>,
    last_anchor: Option<(i64, i64, bool)>,
    drift_strikes: u32,
    cooldown_until_ms: i64,
    /// The listener paused this device; the room plays on without it until they play again.
    locally_paused: bool,
    seek_lead_ms: i64,
    corrected_at_ms: Option<i64>,
    settled: Vec<i64>,
}

impl Follower {
    pub fn new() -> Self {
        Self::default()
    }

    /// The listener pressed pause or play. Playing again is a catch-up with the room.
    pub fn set_locally_paused(&mut self, paused: bool) {
        self.locally_paused = paused;
        if !paused {
            self.aligned_seq = None;
        }
    }

    pub fn locally_paused(&self) -> bool {
        self.locally_paused
    }

    /// How far ahead a seek aims, learnt from how late this device starts.
    pub fn seek_lead_ms(&self) -> i64 {
        self.seek_lead_ms
    }

    /// Converges the player on the room. `want` is the room's position now, read on this
    /// device's clock ([`crate::room::position_at`]); `now_ms` is a monotonic reading.
    pub fn reconcile(
        &mut self,
        room: &RoomState,
        want: Option<i64>,
        deck: &Deck,
        now_ms: i64,
    ) -> Vec<Action> {
        let mut out = Vec::new();
        if !room.following() {
            return out;
        }
        let target = &room.playback;
        let Some(track) = &target.track else {
            if deck.playing {
                out.push(Action::Pause);
            }
            return out;
        };
        if deck.track_id.as_deref() != Some(track.video_id.as_str()) {
            out.extend(self.load(room, want, now_ms));
            return out;
        }
        self.loading_id = None;
        if let Some(upcoming) = upcoming_for(room, deck) {
            out.push(Action::SetUpcoming(upcoming));
        }
        if self.locally_paused {
            if deck.playing {
                out.push(Action::Pause);
            }
            return out;
        }
        if !target.is_playing {
            if deck.playing {
                out.push(Action::Pause);
            }
            if (deck.position_ms - target.position_ms).abs() > PAUSED_TOLERANCE_MS {
                out.push(Action::Seek(target.position_ms));
            }
            return out;
        }
        // A playing room cannot be joined in time on an unmeasured clock.
        if !room.clock_synced {
            return out;
        }
        let Some(want) = want else {
            return out;
        };
        if !deck.playing {
            out.push(Action::PlayFrom(want + self.seek_lead_ms));
            self.corrected_at_ms = Some(now_ms);
            self.settled.clear();
            self.aligned_seq = Some(target.seq);
            return out;
        }
        if !deck.ready {
            self.drift_strikes = 0;
            return out;
        }
        let drift = deck.position_ms - want;
        self.learn_lead(drift, now_ms);
        let anchor = (target.anchor_ms, target.position_ms, target.is_playing);
        if self.aligned_seq != Some(target.seq) {
            self.aligned_seq = Some(target.seq);
            let moved = self.last_anchor != Some(anchor);
            self.last_anchor = Some(anchor);
            // A control the host just made: everyone lands on it, not only those past the limit.
            if moved && drift.abs() > ALIGN_TOLERANCE_MS {
                out.push(self.correct(want, now_ms));
                return out;
            }
        }
        if drift.abs() <= DRIFT_LIMIT_MS {
            self.drift_strikes = 0;
            return out;
        }
        if now_ms < self.cooldown_until_ms {
            return out;
        }
        self.drift_strikes += 1;
        if self.drift_strikes < DRIFT_STRIKES {
            return out;
        }
        tracing::info!("correcting {drift} ms of drift");
        self.drift_strikes = 0;
        self.cooldown_until_ms = now_ms + DRIFT_COOLDOWN_MS;
        out.push(self.correct(want, now_ms));
        out
    }

    /// The settled readings after a correction say how late this device restarts. One reading
    /// is noisy and a cold start is far slower than a seek, so average a few and move part way.
    fn learn_lead(&mut self, drift: i64, now_ms: i64) {
        let Some(at) = self.corrected_at_ms else {
            return;
        };
        if now_ms - at <= SETTLE_MS {
            return;
        }
        self.settled.push(drift);
        if self.settled.len() < SETTLE_READINGS {
            return;
        }
        let late = self.settled.iter().sum::<i64>() / self.settled.len() as i64;
        self.settled.clear();
        self.corrected_at_ms = None;
        let step = (late / 2).clamp(-MAX_LEAD_STEP_MS, MAX_LEAD_STEP_MS);
        self.seek_lead_ms = (self.seek_lead_ms - step).clamp(0, MAX_SEEK_LEAD_MS);
    }

    fn correct(&mut self, want: i64, now_ms: i64) -> Action {
        self.corrected_at_ms = Some(now_ms);
        self.settled.clear();
        Action::Seek(want + self.seek_lead_ms)
    }

    fn load(&mut self, room: &RoomState, want: Option<i64>, now_ms: i64) -> Option<Action> {
        let playback = &room.playback;
        let track = playback.track.as_ref()?;
        if self.loading_id.as_deref() == Some(track.video_id.as_str()) {
            return None;
        }
        self.loading_id = Some(track.video_id.clone());
        let (queue, start) =
            match queue_index_of(&room.queue, playback, Some(track.video_id.as_str())) {
                Some(i) => (room.queue.items.clone(), i),
                None => (vec![track.clone()], 0),
            };
        let at = want.unwrap_or(playback.position_ms);
        let play = playback.is_playing && room.clock_synced && !self.locally_paused;
        self.aligned_seq = Some(playback.seq);
        self.last_anchor = Some((
            playback.anchor_ms,
            playback.position_ms,
            playback.is_playing,
        ));
        if play {
            self.corrected_at_ms = Some(now_ms);
            self.settled.clear();
        }
        Some(Action::Load {
            queue,
            start,
            position_ms: at
                + if playback.is_playing {
                    self.seek_lead_ms
                } else {
                    0
                },
            play,
        })
    }
}

/// The songs after the current one, when the player's differ from the room's.
fn upcoming_for(room: &RoomState, deck: &Deck) -> Option<Vec<RoomTrack>> {
    let id = room.playback.track.as_ref().map(|t| t.video_id.as_str());
    let at = queue_index_of(&room.queue, &room.playback, id)?;
    let want = &room.queue.items[at + 1..];
    let same = want.len() == deck.upcoming.len()
        && want
            .iter()
            .zip(&deck.upcoming)
            .all(|(t, id)| t.video_id == *id);
    (!same).then(|| want.to_vec())
}

/// A reading of the host's player, for publishing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostView {
    /// The current song, or `None` for nothing or a song nobody else can play.
    pub current: Option<RoomTrack>,
    /// The player's own id for the current song, so a song that plays twice in a row still
    /// counts as a new track.
    pub current_key: Option<i64>,
    /// The shareable songs from the current one on, at most [`MAX_QUEUE`].
    pub queue: Vec<RoomTrack>,
    pub position_ms: i64,
    pub playing: bool,
    /// Whether the audio is actually moving.
    pub ready: bool,
}

/// A host's side of the room: what was last sent, so nothing is sent twice.
#[derive(Debug)]
pub struct Publisher {
    sent_queue: Option<Vec<String>>,
    /// Every song the host's own player put in the room. A song in the room's queue that is
    /// not here came from a listener; one the host removed is here, so a stale queue frame
    /// cannot bring it back.
    known: HashSet<String>,
    sent_key: Option<i64>,
    sent_playing: Option<bool>,
    track_dirty: bool,
    seek_dirty: bool,
    last_check_ms: i64,
}

impl Default for Publisher {
    fn default() -> Self {
        Self {
            sent_queue: None,
            known: HashSet::new(),
            sent_key: None,
            sent_playing: None,
            track_dirty: true,
            seek_dirty: false,
            last_check_ms: i64::MIN / 2,
        }
    }
}

impl Publisher {
    pub fn new() -> Self {
        Self::default()
    }

    /// The host seeked within the current song.
    pub fn seeked(&mut self) {
        self.seek_dirty = true;
    }

    /// Whether anything was published yet in this room.
    pub fn started(&self) -> bool {
        self.sent_queue.is_some()
    }

    /// What the room needs to hear about the player's latest change. `anchor_ms` is the
    /// server's clock now, if it was measured.
    pub fn publish(
        &mut self,
        room: &RoomState,
        view: &HostView,
        room_position: Option<i64>,
        anchor_ms: Option<i64>,
    ) -> Vec<Control> {
        let mut out = Vec::new();
        let Some(current) = &view.current else {
            // Off the catalogue (a file on this computer): nobody else can play it, so the room
            // waits.
            if self.sent_playing != Some(false) {
                out.push(Control::Pause {
                    position_ms: room_position.unwrap_or(0),
                });
                self.sent_playing = Some(false);
            }
            return out;
        };
        let ids: Vec<String> = view
            .queue
            .iter()
            .take(MAX_QUEUE)
            .map(|t| t.video_id.clone())
            .collect();
        let start = room.queue.index.max(0) as usize;
        let room_ids: Vec<&str> = room
            .queue
            .items
            .iter()
            .skip(start)
            .map(|t| t.video_id.as_str())
            .collect();
        let same_as_room =
            ids.len() == room_ids.len() && ids.iter().zip(&room_ids).all(|(a, b)| a == b);
        if self.sent_queue.as_ref() != Some(&ids) && !same_as_room {
            out.push(Control::SetQueue {
                queue: view.queue.iter().take(MAX_QUEUE).cloned().collect(),
                index: 0,
            });
        }
        self.known.extend(ids.iter().cloned());
        self.sent_queue = Some(ids);
        let position = view.position_ms.max(0);
        if self.track_dirty || self.sent_key != view.current_key {
            out.push(Control::SetTrack {
                track: current.clone(),
                position_ms: position,
                is_playing: view.playing,
                queue_index: Some(0),
                anchor_ms,
            });
            self.sent_key = view.current_key;
            self.sent_playing = Some(view.playing);
            self.track_dirty = false;
            self.seek_dirty = false;
            return out;
        }
        if self.sent_playing != Some(view.playing) {
            out.push(if view.playing {
                Control::Play {
                    position_ms: position,
                    anchor_ms,
                }
            } else {
                Control::Pause {
                    position_ms: position,
                }
            });
            self.sent_playing = Some(view.playing);
            self.seek_dirty = false;
            return out;
        }
        if self.seek_dirty {
            out.push(Control::Seek {
                position_ms: position,
                anchor_ms,
            });
            self.seek_dirty = false;
        }
        out
    }

    /// Re-anchors the room when the host's own playback stalled (buffering, a slow start),
    /// since the room's clock ran on meanwhile and every listener would be ahead of the host.
    pub fn host_check(
        &mut self,
        room: &RoomState,
        view: &HostView,
        room_position: Option<i64>,
        anchor_ms: Option<i64>,
        now_ms: i64,
    ) -> Option<Control> {
        if now_ms - self.last_check_ms < HOST_CHECK_MS {
            return None;
        }
        self.last_check_ms = now_ms;
        if !room.clock_synced || !self.started() {
            return None;
        }
        if !view.playing || !view.ready || !room.playback.is_playing {
            return None;
        }
        let current = view.current.as_ref()?;
        if room.playback.track.as_ref().map(|t| &t.video_id) != Some(&current.video_id) {
            return None;
        }
        let want = room_position?;
        if (view.position_ms - want).abs() <= HOST_DRIFT_LIMIT_MS {
            return None;
        }
        tracing::info!("re-anchoring the room by {} ms", view.position_ms - want);
        Some(Control::Seek {
            position_ms: view.position_ms,
            anchor_ms,
        })
    }

    /// Songs a listener added to the room's queue, each with the room id of the song it
    /// follows, for the host's player to take in. Each is reported once.
    pub fn guest_additions(&mut self, room: &RoomState) -> Vec<(RoomTrack, Option<String>)> {
        if !self.started() {
            return Vec::new();
        }
        let start = room.queue.index.max(0) as usize;
        let items: Vec<&RoomTrack> = room.queue.items.iter().skip(start).collect();
        let mut out = Vec::new();
        for (i, track) in items.iter().enumerate() {
            if self.known.contains(&track.video_id) {
                continue;
            }
            let before = i
                .checked_sub(1)
                .and_then(|j| items.get(j))
                .map(|t| t.video_id.clone());
            out.push(((*track).clone(), before));
        }
        for (track, _) in &out {
            self.known.insert(track.video_id.clone());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{RoomMember, RoomPlayback, RoomQueue};

    fn track(id: &str) -> RoomTrack {
        RoomTrack {
            video_id: id.into(),
            duration_ms: Some(240_000),
            ..Default::default()
        }
    }

    fn listening_room(playing: bool, position: i64, seq: i64) -> RoomState {
        RoomState {
            code: Some("ABC123".into()),
            you: Some(RoomMember {
                member_id: "me".into(),
                ..Default::default()
            }),
            clock_synced: true,
            playback: RoomPlayback {
                seq,
                track: Some(track("a")),
                queue_seq: 1,
                queue_index: 0,
                is_playing: playing,
                position_ms: position,
                anchor_ms: 1000,
                ..Default::default()
            },
            queue: RoomQueue {
                seq: 1,
                index: 0,
                items: vec![track("a"), track("b")],
            },
            ..Default::default()
        }
    }

    fn deck(id: &str, position: i64, playing: bool) -> Deck {
        Deck {
            track_id: Some(id.into()),
            position_ms: position,
            playing,
            ready: playing,
            upcoming: vec!["b".into()],
        }
    }

    #[test]
    fn a_listener_loads_the_rooms_song_once() {
        let room = listening_room(true, 0, 1);
        let mut f = Follower::new();
        let empty = Deck::default();
        let actions = f.reconcile(&room, Some(30_000), &empty, 0);
        assert_eq!(
            actions,
            vec![Action::Load {
                queue: vec![track("a"), track("b")],
                start: 0,
                position_ms: 30_000,
                play: true
            }]
        );
        // Still fetching: nothing more is asked.
        assert!(f.reconcile(&room, Some(30_700), &empty, 700).is_empty());
    }

    #[test]
    fn small_drift_is_left_alone_and_lasting_drift_is_corrected_once() {
        let room = listening_room(true, 0, 1);
        let mut f = Follower::new();
        f.reconcile(&room, Some(10_000), &Deck::default(), 0);
        // Loaded and playing 200 ms behind: under the limit.
        assert!(
            f.reconcile(&room, Some(10_000), &deck("a", 9_800, true), 100)
                .is_empty()
        );
        // 400 ms off: two readings pass, the third corrects.
        assert!(
            f.reconcile(&room, Some(20_000), &deck("a", 19_600, true), 200)
                .is_empty()
        );
        assert!(
            f.reconcile(&room, Some(20_700), &deck("a", 20_300, true), 900)
                .is_empty()
        );
        assert_eq!(
            f.reconcile(&room, Some(21_400), &deck("a", 21_000, true), 1_600),
            vec![Action::Seek(21_400)]
        );
        // And then it cools down rather than chasing.
        for t in 0..5 {
            let now = 2_300 + t * 700;
            assert!(
                f.reconcile(&room, Some(30_000), &deck("a", 29_000, true), now)
                    .is_empty()
            );
        }
    }

    #[test]
    fn a_hosts_new_control_lands_everyone_on_it() {
        let mut f = Follower::new();
        let room = listening_room(true, 0, 1);
        f.reconcile(&room, Some(5_000), &Deck::default(), 0);
        // The host seeked: a new seq and anchor; 200 ms off is past the align tolerance.
        let mut moved = listening_room(true, 60_000, 2);
        moved.playback.anchor_ms = 9_000;
        assert_eq!(
            f.reconcile(&moved, Some(60_000), &deck("a", 60_200, true), 100),
            vec![Action::Seek(60_000)]
        );
    }

    #[test]
    fn a_paused_room_pauses_the_listener_where_it_stopped() {
        let room = listening_room(false, 42_000, 3);
        let mut f = Follower::new();
        assert_eq!(
            f.reconcile(&room, Some(42_000), &deck("a", 50_000, true), 0),
            vec![Action::Pause, Action::Seek(42_000)]
        );
        assert!(
            f.reconcile(&room, Some(42_000), &deck("a", 42_100, false), 700)
                .is_empty()
        );
    }

    #[test]
    fn pausing_is_the_listeners_own_and_playing_catches_up() {
        let room = listening_room(true, 0, 1);
        let mut f = Follower::new();
        f.set_locally_paused(true);
        assert_eq!(
            f.reconcile(&room, Some(8_000), &deck("a", 8_000, true), 0),
            vec![Action::Pause]
        );
        assert!(
            f.reconcile(&room, Some(9_000), &deck("a", 8_000, false), 700)
                .is_empty()
        );
        f.set_locally_paused(false);
        assert_eq!(
            f.reconcile(&room, Some(20_000), &deck("a", 8_000, false), 1_400),
            vec![Action::PlayFrom(20_000)]
        );
    }

    #[test]
    fn a_device_that_starts_late_learns_to_aim_ahead() {
        let room = listening_room(true, 0, 1);
        let mut f = Follower::new();
        f.reconcile(&room, Some(0), &Deck::default(), 0);
        // Three settled readings, each 600 ms behind: the lead moves half way, 300 ms.
        for (i, now) in [3_000, 3_700, 4_400].into_iter().enumerate() {
            let want = 10_000 + i as i64 * 700;
            f.reconcile(&room, Some(want), &deck("a", want - 600, true), now);
        }
        assert_eq!(f.seek_lead_ms(), 300);
    }

    #[test]
    fn the_listeners_upcoming_songs_follow_the_room() {
        let mut room = listening_room(true, 0, 1);
        room.queue.items.push(track("c"));
        let mut f = Follower::new();
        let actions = f.reconcile(&room, Some(1_000), &deck("a", 1_000, true), 0);
        assert_eq!(
            actions,
            vec![Action::SetUpcoming(vec![track("b"), track("c")])]
        );
    }

    #[test]
    fn nothing_is_followed_outside_a_room_or_as_host() {
        let mut room = listening_room(true, 0, 1);
        room.you.as_mut().unwrap().is_host = true;
        let mut f = Follower::new();
        assert!(f.reconcile(&room, Some(0), &Deck::default(), 0).is_empty());
        assert!(
            f.reconcile(&RoomState::default(), Some(0), &Deck::default(), 0)
                .is_empty()
        );
    }

    fn host_room() -> RoomState {
        let mut room = listening_room(true, 0, 1);
        room.you.as_mut().unwrap().is_host = true;
        room.queue = RoomQueue::default();
        room
    }

    fn view(current: &str, key: i64, playing: bool, position: i64) -> HostView {
        HostView {
            current: Some(track(current)),
            current_key: Some(key),
            queue: vec![track(current), track("next")],
            position_ms: position,
            playing,
            ready: playing,
        }
    }

    #[test]
    fn the_host_publishes_the_queue_and_track_then_only_changes() {
        let room = host_room();
        let mut p = Publisher::new();
        let first = p.publish(&room, &view("a", 1, true, 0), None, Some(500));
        assert_eq!(first.len(), 2);
        assert!(matches!(&first[0], Control::SetQueue { queue, index: 0 } if queue.len() == 2));
        assert!(matches!(
            &first[1],
            Control::SetTrack {
                is_playing: true,
                anchor_ms: Some(500),
                ..
            }
        ));
        // Nothing changed: nothing is sent.
        assert!(
            p.publish(&room, &view("a", 1, true, 900), None, Some(1400))
                .is_empty()
        );
        // Paused.
        assert_eq!(
            p.publish(&room, &view("a", 1, false, 1_000), None, Some(1500)),
            vec![Control::Pause { position_ms: 1_000 }]
        );
        // Seeked while paused.
        p.seeked();
        assert_eq!(
            p.publish(&room, &view("a", 1, false, 90_000), None, Some(1600)),
            vec![Control::Seek {
                position_ms: 90_000,
                anchor_ms: Some(1600)
            }]
        );
        // The same song again as a new queue entry is a new track.
        let again = p.publish(&room, &view("a", 2, true, 0), None, Some(1700));
        assert!(matches!(again.last(), Some(Control::SetTrack { .. })));
    }

    #[test]
    fn a_file_nobody_else_has_pauses_the_room() {
        let room = host_room();
        let mut p = Publisher::new();
        let local = HostView {
            playing: true,
            ..Default::default()
        };
        assert_eq!(
            p.publish(&room, &local, Some(7_000), None),
            vec![Control::Pause { position_ms: 7_000 }]
        );
        assert!(p.publish(&room, &local, Some(7_000), None).is_empty());
    }

    #[test]
    fn a_stalled_host_re_anchors_the_room() {
        let room = host_room();
        let mut p = Publisher::new();
        let v = view("a", 1, true, 10_000);
        p.publish(&room, &v, None, Some(0));
        assert_eq!(
            p.host_check(&room, &v, Some(10_900), Some(5), 0),
            Some(Control::Seek {
                position_ms: 10_000,
                anchor_ms: Some(5)
            })
        );
        // Checked at most every two seconds.
        assert_eq!(p.host_check(&room, &v, Some(10_900), Some(5), 1_000), None);
        assert_eq!(p.host_check(&room, &v, Some(10_100), Some(5), 2_000), None);
    }

    #[test]
    fn songs_a_listener_added_reach_the_host_once() {
        let mut room = host_room();
        let mut p = Publisher::new();
        p.publish(&room, &view("a", 1, true, 0), None, None);
        room.queue = RoomQueue {
            seq: 4,
            index: 0,
            items: vec![track("a"), track("guest"), track("next")],
        };
        assert_eq!(
            p.guest_additions(&room),
            vec![(track("guest"), Some("a".to_string()))]
        );
        assert!(p.guest_additions(&room).is_empty());
    }
}
