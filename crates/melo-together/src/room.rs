//! A room as this device holds it, and how frames from the server change it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{RoomMember, RoomPlayback, RoomQueue, RoomSnapshot};

/// How this device is connected to its room.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    #[default]
    Offline,
    Connecting,
    Live,
}

/// Why this device is no longer in a room, said once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// The host ended the room.
    Ended,
    /// The host removed this device.
    Removed,
    /// The room is gone: the server forgot it and it could not be brought back.
    Gone,
}

/// Everything this device knows about its room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomState {
    pub code: Option<String>,
    pub server: Option<String>,
    pub name: String,
    pub discoverable: bool,
    pub you: Option<RoomMember>,
    pub members: Vec<RoomMember>,
    pub max_members: u32,
    pub host_only_control: bool,
    pub guests_can_queue: bool,
    pub playback: RoomPlayback,
    /// Held apart from `playback` because it arrives apart.
    pub queue: RoomQueue,
    pub connection: Connection,
    /// False until the first round trip; the playhead is a guess until then.
    pub clock_synced: bool,
    pub round_trip_ms: i64,
    pub error: Option<String>,
}

impl Default for RoomState {
    fn default() -> Self {
        Self {
            code: None,
            server: None,
            name: String::new(),
            discoverable: false,
            you: None,
            members: Vec::new(),
            max_members: 5,
            host_only_control: true,
            guests_can_queue: true,
            playback: RoomPlayback::default(),
            queue: RoomQueue::default(),
            connection: Connection::Offline,
            clock_synced: false,
            round_trip_ms: 0,
            error: None,
        }
    }
}

impl RoomState {
    pub fn in_room(&self) -> bool {
        self.code.is_some()
    }

    pub fn is_host(&self) -> bool {
        self.you.as_ref().is_some_and(|y| y.is_host)
    }

    /// A listener in a room: the host drives this device's player.
    pub fn following(&self) -> bool {
        self.in_room() && !self.is_host()
    }

    pub fn host(&self) -> Option<&RoomMember> {
        self.members.iter().find(|m| m.is_host)
    }

    pub fn can_queue(&self) -> bool {
        self.is_host() || self.guests_can_queue
    }

    /// Takes on a whole snapshot, from a create, a join or a welcome.
    pub fn adopt(&mut self, party: RoomSnapshot) {
        self.code = Some(party.code)
            .filter(|c| !c.is_empty())
            .or(self.code.take());
        self.name = party.name;
        self.discoverable = party.discoverable;
        self.members = party.members;
        self.max_members = party.max_members;
        self.host_only_control = party.host_only_control;
        self.guests_can_queue = party.guests_can_queue;
        self.playback = party.playback;
        self.queue = party.queue;
    }

    /// Applies one frame from the server and says what follows from it.
    pub fn apply(&mut self, frame: &ServerFrame) -> Vec<Effect> {
        let mut effects = Vec::new();
        match frame {
            ServerFrame::Welcome { you, party } => {
                self.adopt((**party).clone());
                if let Some(you) = you {
                    self.you = Some(you.clone());
                }
                self.connection = Connection::Live;
                self.error = None;
            }
            ServerFrame::State { playback } => {
                // Older than what is applied: it says nothing.
                if playback.seq < self.playback.seq {
                    return effects;
                }
                self.playback = playback.clone();
                // Only the queue's version rides on the state; a mismatch means a queue frame
                // was missed.
                if playback.queue_seq != self.queue.seq {
                    effects.push(Effect::SyncQueue);
                }
            }
            ServerFrame::Queue { queue } => {
                if queue.seq < self.queue.seq {
                    return effects;
                }
                self.queue = queue.clone();
            }
            ServerFrame::Members {
                members,
                max_members,
                host_only_control,
                guests_can_queue,
            } => {
                effects.extend(self.member_changes(members));
                let mut members = members.clone();
                members.sort_by_key(|m| m.joined_at_ms);
                if let Some(mine) = &self.you
                    && let Some(me) = members.iter().find(|m| m.member_id == mine.member_id)
                {
                    self.you = Some(me.clone());
                }
                self.members = members;
                if let Some(n) = max_members {
                    self.max_members = *n;
                }
                if let Some(v) = host_only_control {
                    self.host_only_control = *v;
                }
                if let Some(v) = guests_can_queue {
                    self.guests_can_queue = *v;
                }
            }
            ServerFrame::Error { error, message } => {
                self.error = message.clone().or_else(|| error.clone());
                match error.as_deref() {
                    Some("queue_full") => effects.push(Effect::Notice(Notice::QueueFull)),
                    Some("host_only") => effects.push(Effect::Notice(Notice::HostControls)),
                    Some("bad_token" | "no_such_party") => {
                        effects.push(Effect::Ended(EndReason::Gone))
                    }
                    _ => {}
                }
            }
            ServerFrame::Bye { reason } => effects.push(match reason.as_deref() {
                Some("kicked") => Effect::Ended(EndReason::Removed),
                Some("left") => Effect::Left,
                _ => Effect::Ended(EndReason::Ended),
            }),
            ServerFrame::Activity {
                action,
                by,
                by_id,
                track_title,
                track_count,
            } => {
                let mine = self.you.as_ref().map(|y| y.member_id.as_str());
                if by_id.is_some()
                    && by_id.as_deref() != mine
                    && action.as_deref() == Some("queueAdd")
                    && let Some(title) = track_title.as_deref().filter(|t| !t.trim().is_empty())
                {
                    effects.push(Effect::Notice(Notice::Added {
                        by: by.clone().unwrap_or_default(),
                        title: title.to_string(),
                        more: track_count.unwrap_or(1).saturating_sub(1),
                    }));
                }
            }
            ServerFrame::Pong { .. } | ServerFrame::Other => {}
        }
        effects
    }

    /// Who came, who went and who holds the room now, leaving out this device itself.
    fn member_changes(&self, members: &[RoomMember]) -> Vec<Effect> {
        let mut out = Vec::new();
        let Some(mine) = self.you.as_ref().map(|y| y.member_id.as_str()) else {
            return out;
        };
        if self.members.is_empty() {
            return out;
        }
        let had = |id: &str| self.members.iter().any(|m| m.member_id == id);
        let has = |id: &str| members.iter().any(|m| m.member_id == id);
        for m in members {
            if !had(&m.member_id) && m.member_id != mine {
                out.push(Effect::Notice(Notice::Joined(m.display_name.clone())));
            }
        }
        for m in &self.members {
            if !has(&m.member_id) && m.member_id != mine {
                out.push(Effect::Notice(Notice::Left(m.display_name.clone())));
            }
        }
        if let Some(host) = members.iter().find(|m| m.is_host)
            && Some(host.member_id.as_str()) != self.host().map(|h| h.member_id.as_str())
        {
            out.push(Effect::Notice(if host.member_id == mine {
                Notice::YouAreHost
            } else {
                Notice::NewHost(host.display_name.clone())
            }));
        }
        out
    }
}

/// A line for the person using this device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum Notice {
    Joined(String),
    Left(String),
    YouAreHost,
    NewHost(String),
    Added {
        by: String,
        title: String,
        more: u32,
    },
    /// The songs this device sent arrived in the room's queue.
    AddedToRoom,
    QueueFull,
    /// Only the host can do that.
    HostControls,
    /// That song is a file on this device, so nobody else can play it.
    NotShareable,
    /// The room is back after the server restarted.
    RoomBack,
}

/// What a frame asks of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// The queue frame for this state was missed: ask for it again.
    SyncQueue,
    Notice(Notice),
    /// This device is out of the room.
    Ended(EndReason),
    /// The server confirmed this device left.
    Left,
}

/// A frame from the server.
#[derive(Debug, Clone, PartialEq)]
pub enum ServerFrame {
    Welcome {
        you: Option<RoomMember>,
        party: Box<RoomSnapshot>,
    },
    Pong {
        client_ms: i64,
        server_ms: i64,
    },
    State {
        playback: RoomPlayback,
    },
    Queue {
        queue: RoomQueue,
    },
    Members {
        members: Vec<RoomMember>,
        max_members: Option<u32>,
        host_only_control: Option<bool>,
        guests_can_queue: Option<bool>,
    },
    Error {
        error: Option<String>,
        message: Option<String>,
    },
    Bye {
        reason: Option<String>,
    },
    Activity {
        action: Option<String>,
        by: Option<String>,
        by_id: Option<String>,
        track_title: Option<String>,
        track_count: Option<u32>,
    },
    /// A frame this version doesn't know, or one that didn't parse.
    Other,
}

impl ServerFrame {
    /// Reads a text frame. Unknown or broken frames come back as [`ServerFrame::Other`], so a
    /// newer server never breaks an older client.
    pub fn parse(text: &str) -> Self {
        let Ok(Value::Object(frame)) = serde_json::from_str::<Value>(text) else {
            return Self::Other;
        };
        let field = |key: &str| frame.get(key).cloned();
        let text_of = |key: &str| frame.get(key).and_then(Value::as_str).map(str::to_string);
        let parse = |key: &str| -> Option<Value> { field(key).filter(|v| !v.is_null()) };
        let int = |key: &str| frame.get(key).and_then(Value::as_i64);
        match frame.get("type").and_then(Value::as_str) {
            Some("welcome") => {
                let Some(party) = parse("party").and_then(|v| serde_json::from_value(v).ok())
                else {
                    return Self::Other;
                };
                Self::Welcome {
                    you: parse("you").and_then(|v| serde_json::from_value(v).ok()),
                    party: Box::new(party),
                }
            }
            Some("pong") => match (int("clientMs"), int("serverMs")) {
                (Some(client_ms), Some(server_ms)) => Self::Pong {
                    client_ms,
                    server_ms,
                },
                _ => Self::Other,
            },
            Some("state") => parse("playback")
                .and_then(|v| serde_json::from_value(v).ok())
                .map_or(Self::Other, |playback| Self::State { playback }),
            Some("queue") => parse("queue")
                .and_then(|v| serde_json::from_value(v).ok())
                .map_or(Self::Other, |queue| Self::Queue { queue }),
            Some("members") => {
                match parse("members").and_then(|v| serde_json::from_value(v).ok()) {
                    Some(members) => Self::Members {
                        members,
                        max_members: int("maxMembers").map(|n| n.clamp(0, 100) as u32),
                        host_only_control: frame.get("hostOnlyControl").and_then(Value::as_bool),
                        guests_can_queue: frame.get("guestsCanQueue").and_then(Value::as_bool),
                    },
                    None => Self::Other,
                }
            }
            Some("error") => Self::Error {
                error: text_of("error"),
                message: text_of("message").filter(|m| !m.is_empty()),
            },
            Some("bye") => Self::Bye {
                reason: text_of("reason"),
            },
            Some("activity") => Self::Activity {
                action: text_of("action"),
                by: text_of("by"),
                by_id: text_of("byId"),
                track_title: text_of("trackTitle"),
                track_count: int("trackCount").map(|n| n.clamp(0, 1000) as u32),
            },
            _ => Self::Other,
        }
    }
}

/// Where `id` stands in the room's running order. A queue keeps its history and can hold the
/// playing track twice, so the server's own index is trusted first when it names this track;
/// failing that, the copy nearest it wins, ahead of it before behind it.
pub fn queue_index_of(
    queue: &RoomQueue,
    playback: &RoomPlayback,
    id: Option<&str>,
) -> Option<usize> {
    let id = id?;
    let items = &queue.items;
    let hint = if playback.queue_seq == queue.seq {
        playback.queue_index
    } else {
        queue.index
    };
    if hint >= 0
        && let Some(item) = items.get(hint as usize)
        && item.video_id == id
    {
        return Some(hint as usize);
    }
    let hint = i64::from(hint);
    items
        .iter()
        .enumerate()
        .filter(|(_, t)| t.video_id == id)
        .min_by_key(|(i, _)| {
            let i = *i as i64;
            if i >= hint {
                i - hint
            } else {
                (hint - i) * 2 + 1
            }
        })
        .map(|(i, _)| i)
}

/// Where the room should be in its track at `server_now_ms`: the anchored position plus the
/// time since, kept inside the song.
pub fn position_at(playback: &RoomPlayback, server_now_ms: Option<i64>) -> Option<i64> {
    let track = playback.track.as_ref()?;
    if !playback.is_playing {
        return Some(playback.position_ms);
    }
    let Some(now) = server_now_ms else {
        return Some(playback.effective_position_ms);
    };
    let position = playback.position_ms + (now - playback.anchor_ms).max(0);
    Some(match track.duration_ms {
        Some(d) if d > 0 => position.min(d as i64),
        _ => position,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RoomTrack;

    fn track(id: &str) -> RoomTrack {
        RoomTrack {
            video_id: id.into(),
            duration_ms: Some(180_000),
            ..Default::default()
        }
    }

    fn member(id: &str, name: &str, host: bool, joined: i64) -> RoomMember {
        RoomMember {
            member_id: id.into(),
            display_name: name.into(),
            is_host: host,
            joined_at_ms: joined,
            ..Default::default()
        }
    }

    #[test]
    fn the_playhead_runs_on_from_the_anchor() {
        let playback = RoomPlayback {
            track: Some(track("a")),
            is_playing: true,
            position_ms: 10_000,
            anchor_ms: 1_000_000,
            effective_position_ms: 9_000,
            ..Default::default()
        };
        assert_eq!(position_at(&playback, Some(1_002_500)), Some(12_500));
        // A frame stamped ahead of this clock never moves the playhead back.
        assert_eq!(position_at(&playback, Some(999_000)), Some(10_000));
        // Past the song's end it waits at the end.
        assert_eq!(position_at(&playback, Some(2_000_000)), Some(180_000));
        // No clock yet: the server's own reading.
        assert_eq!(position_at(&playback, None), Some(9_000));
        let paused = RoomPlayback {
            is_playing: false,
            ..playback
        };
        assert_eq!(position_at(&paused, Some(1_500_000)), Some(10_000));
        assert_eq!(position_at(&RoomPlayback::default(), Some(1)), None);
    }

    #[test]
    fn the_queue_index_prefers_the_servers_hint_then_the_nearest_copy_ahead() {
        let queue = RoomQueue {
            seq: 3,
            index: 2,
            items: ["a", "b", "c", "b", "d", "b"].map(track).to_vec(),
        };
        let playback = RoomPlayback {
            queue_seq: 3,
            queue_index: 3,
            ..Default::default()
        };
        assert_eq!(queue_index_of(&queue, &playback, Some("b")), Some(3));
        // The hint names another song: the copy one ahead wins over the copy one behind.
        let playback = RoomPlayback {
            queue_index: 4,
            ..playback
        };
        assert_eq!(queue_index_of(&queue, &playback, Some("b")), Some(5));
        // A stale state: the queue's own index is the hint.
        let stale = RoomPlayback {
            queue_seq: 2,
            queue_index: 0,
            ..Default::default()
        };
        assert_eq!(queue_index_of(&queue, &stale, Some("b")), Some(3));
        assert_eq!(queue_index_of(&queue, &stale, Some("z")), None);
        assert_eq!(queue_index_of(&queue, &stale, None), None);
    }

    #[test]
    fn old_states_are_dropped_and_a_missed_queue_is_asked_for() {
        let mut room = RoomState {
            code: Some("ABC123".into()),
            ..Default::default()
        };
        let state = |seq, queue_seq| ServerFrame::State {
            playback: RoomPlayback {
                seq,
                queue_seq,
                track: Some(track("a")),
                ..Default::default()
            },
        };
        assert_eq!(room.apply(&state(5, 0)), vec![]);
        assert_eq!(room.playback.seq, 5);
        assert!(room.apply(&state(4, 0)).is_empty());
        assert_eq!(room.playback.seq, 5);
        assert_eq!(room.apply(&state(6, 2)), vec![Effect::SyncQueue]);
        room.apply(&ServerFrame::Queue {
            queue: RoomQueue {
                seq: 2,
                index: 0,
                items: vec![track("a")],
            },
        });
        assert!(
            room.apply(&ServerFrame::Queue {
                queue: RoomQueue::default()
            })
            .is_empty()
        );
        assert_eq!(room.queue.seq, 2);
    }

    #[test]
    fn member_changes_are_announced_except_this_devices_own() {
        let mut room = RoomState {
            code: Some("ABC123".into()),
            you: Some(member("me", "Me", false, 2)),
            members: vec![member("h", "Host", true, 1), member("me", "Me", false, 2)],
            ..Default::default()
        };
        let effects = room.apply(&ServerFrame::Members {
            members: vec![member("me", "Me", true, 2), member("x", "Riya", false, 3)],
            max_members: Some(8),
            host_only_control: None,
            guests_can_queue: Some(false),
        });
        assert_eq!(
            effects,
            vec![
                Effect::Notice(Notice::Joined("Riya".into())),
                Effect::Notice(Notice::Left("Host".into())),
                Effect::Notice(Notice::YouAreHost),
            ]
        );
        assert!(room.is_host());
        assert_eq!(room.max_members, 8);
        assert!(!room.guests_can_queue);
    }

    #[test]
    fn frames_read_from_text() {
        assert_eq!(
            ServerFrame::parse(r#"{"type":"pong","clientMs":5,"serverMs":9}"#),
            ServerFrame::Pong {
                client_ms: 5,
                server_ms: 9
            }
        );
        assert_eq!(ServerFrame::parse("not json"), ServerFrame::Other);
        assert_eq!(
            ServerFrame::parse(r#"{"type":"future"}"#),
            ServerFrame::Other
        );
        let bye = ServerFrame::parse(r#"{"type":"bye","reason":"kicked"}"#);
        let mut room = RoomState::default();
        assert_eq!(room.apply(&bye), vec![Effect::Ended(EndReason::Removed)]);
        let welcome = ServerFrame::parse(
            r#"{"type":"welcome","you":{"memberId":"m","isHost":true},
                "party":{"code":"QWERTY","members":[{"memberId":"m","isHost":true}]},"serverMs":1}"#,
        );
        room.apply(&welcome);
        assert_eq!(room.code.as_deref(), Some("QWERTY"));
        assert!(room.is_host());
        assert_eq!(room.connection, Connection::Live);
    }

    #[test]
    fn someone_elses_addition_is_announced() {
        let mut room = RoomState {
            you: Some(member("me", "Me", true, 1)),
            ..Default::default()
        };
        let frame = ServerFrame::parse(
            r#"{"type":"activity","action":"queueAdd","by":"Riya","byId":"r","trackTitle":"Kesariya","trackCount":3}"#,
        );
        assert_eq!(
            room.apply(&frame),
            vec![Effect::Notice(Notice::Added {
                by: "Riya".into(),
                title: "Kesariya".into(),
                more: 2
            })]
        );
        let mine = ServerFrame::parse(
            r#"{"type":"activity","action":"queueAdd","by":"Me","byId":"me","trackTitle":"X"}"#,
        );
        assert!(room.apply(&mine).is_empty());
    }
}
