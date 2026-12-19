//! What a device sends to its room.

use serde_json::{Value, json};

use crate::models::RoomTrack;

/// The smallest and largest room, and the size a new room gets: the server's own bounds.
pub const MIN_SIZE: u32 = 2;
pub const MAX_SIZE: u32 = 10;
pub const DEFAULT_SIZE: u32 = 5;
/// The current song and the 25 after it, the server's own limit.
pub const MAX_QUEUE: usize = 26;

/// A control frame. The host's controls carry the server instant their position was true at
/// (`anchor_ms`), so the room is pinned to the host's speakers.
#[derive(Debug, Clone, PartialEq)]
pub enum Control {
    Play {
        position_ms: i64,
        anchor_ms: Option<i64>,
    },
    Pause {
        position_ms: i64,
    },
    Seek {
        position_ms: i64,
        anchor_ms: Option<i64>,
    },
    SetTrack {
        track: RoomTrack,
        position_ms: i64,
        is_playing: bool,
        queue_index: Option<i32>,
        anchor_ms: Option<i64>,
    },
    SetQueue {
        queue: Vec<RoomTrack>,
        index: i32,
    },
    QueueAdd {
        tracks: Vec<RoomTrack>,
        play_next: bool,
    },
    QueueRemove {
        video_id: String,
    },
    QueueMove {
        from_index: i32,
        to_index: i32,
        video_id: String,
    },
    Kick {
        member_id: String,
    },
    SetGuestsCanQueue(bool),
    SetMaxMembers(u32),
    /// Makes another member the host; this device follows from then on.
    SetHost {
        member_id: String,
    },
    /// Ends the room for everyone. The host only.
    End,
}

impl Control {
    /// The frame as the server reads it.
    pub fn to_frame(&self) -> Value {
        let (action, mut body) = match self {
            Control::Play {
                position_ms,
                anchor_ms,
            } => ("play", anchored(*position_ms, *anchor_ms)),
            Control::Pause { position_ms } => ("pause", json!({ "positionMs": position_ms })),
            Control::Seek {
                position_ms,
                anchor_ms,
            } => ("seek", anchored(*position_ms, *anchor_ms)),
            Control::SetTrack {
                track,
                position_ms,
                is_playing,
                queue_index,
                anchor_ms,
            } => {
                let mut body = anchored(*position_ms, *anchor_ms);
                body["track"] = json!(track);
                body["isPlaying"] = json!(is_playing);
                if let Some(i) = queue_index {
                    body["queueIndex"] = json!(i);
                }
                ("setTrack", body)
            }
            Control::SetQueue { queue, index } => {
                ("setQueue", json!({ "queue": queue, "queueIndex": index }))
            }
            Control::QueueAdd { tracks, play_next } => (
                "queueAdd",
                json!({ "tracks": tracks, "playNext": play_next }),
            ),
            Control::QueueRemove { video_id } => ("queueRemove", json!({ "videoId": video_id })),
            Control::QueueMove {
                from_index,
                to_index,
                video_id,
            } => (
                "queueMove",
                json!({ "fromIndex": from_index, "toIndex": to_index, "videoId": video_id }),
            ),
            Control::Kick { member_id } => ("kick", json!({ "memberId": member_id })),
            Control::SetGuestsCanQueue(enabled) => {
                ("setGuestsCanQueue", json!({ "enabled": enabled }))
            }
            Control::SetMaxMembers(n) => (
                "setMaxMembers",
                json!({ "maxMembers": (*n).clamp(MIN_SIZE, MAX_SIZE) }),
            ),
            Control::SetHost { member_id } => ("setHost", json!({ "memberId": member_id })),
            Control::End => ("end", json!({})),
        };
        body["type"] = json!("control");
        body["action"] = json!(action);
        body
    }
}

fn anchored(position_ms: i64, anchor_ms: Option<i64>) -> Value {
    let mut body = json!({ "positionMs": position_ms.max(0) });
    if let Some(anchor) = anchor_ms {
        body["anchorMs"] = json!(anchor);
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_become_the_servers_frames() {
        let frame = Control::Seek {
            position_ms: 1500,
            anchor_ms: Some(99),
        }
        .to_frame();
        assert_eq!(
            frame,
            json!({"type":"control","action":"seek","positionMs":1500,"anchorMs":99})
        );
        let frame = Control::SetTrack {
            track: RoomTrack {
                video_id: "ytm:track:x".into(),
                ..Default::default()
            },
            position_ms: 0,
            is_playing: true,
            queue_index: Some(0),
            anchor_ms: None,
        }
        .to_frame();
        assert_eq!(frame["action"], "setTrack");
        assert_eq!(frame["track"]["videoId"], "ytm:track:x");
        assert_eq!(frame["queueIndex"], 0);
        assert!(frame.get("anchorMs").is_none());
        assert_eq!(Control::SetMaxMembers(40).to_frame()["maxMembers"], 10);
        assert_eq!(
            Control::End.to_frame(),
            json!({"type":"control","action":"end"})
        );
    }
}
