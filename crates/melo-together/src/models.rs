//! The Together server's wire format, one for one. The server speaks camelCase JSON.
//!
//! The contract is the server's own protocol notes:
//! <https://github.com/aarush-io/melo/blob/main/backend/README.md>.

use serde::{Deserialize, Serialize};

/// The prefix of a YouTube Music song's id in a room.
pub const YTM_TRACK_PREFIX: &str = "ytm:track:";
/// The prefix of a Spotify song's id in a room.
pub const SPOTIFY_TRACK_PREFIX: &str = "spotify:track:";

/// A song as a room knows it: which track, and enough to show it. How each device gets the
/// audio stays its own business.
///
/// `video_id` is the track's Melo id (`spotify:track:…` or `ytm:track:…`); the server treats it
/// as an opaque key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomTrack {
    pub video_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    pub from_autoplay: bool,
    /// Who put the song in the room's queue; set by the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_by: Option<String>,
}

impl RoomTrack {
    /// The song's picture: the one the room sent, else a YouTube Music song's own thumbnail.
    pub fn artwork(&self) -> Option<String> {
        if let Some(url) = self
            .thumbnail_url
            .as_deref()
            .filter(|u| !u.trim().is_empty())
        {
            return Some(url.to_string());
        }
        self.youtube_id()
            .map(|id| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"))
    }

    /// The YouTube video id, for a YouTube Music song.
    pub fn youtube_id(&self) -> Option<&str> {
        self.video_id
            .strip_prefix(YTM_TRACK_PREFIX)
            .filter(|id| !id.is_empty())
    }

    /// The Spotify URI, for a Spotify song.
    pub fn spotify_uri(&self) -> Option<&str> {
        self.video_id
            .starts_with(SPOTIFY_TRACK_PREFIX)
            .then_some(self.video_id.as_str())
    }
}

/// Whether another device can play a song with this id: a catalogue track, not a file.
pub fn shareable_id(id: &str) -> bool {
    id.starts_with(SPOTIFY_TRACK_PREFIX) || id.starts_with(YTM_TRACK_PREFIX)
}

/// One device in the room, as every other device sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomMember {
    pub member_id: String,
    pub user_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub is_host: bool,
    /// Whether it holds a socket right now; a member stays for a grace period without one.
    pub connected: bool,
    pub joined_at_ms: i64,
    pub last_seen_ms: i64,
}

/// Where the room is, as of a server timestamp. `position_ms` is the position at `anchor_ms`;
/// it becomes a current position only once the time since is added (see
/// [`crate::room::position_at`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomPlayback {
    /// Bumped on every change; a state whose seq is lower than the one applied is dropped.
    pub seq: i64,
    pub track: Option<RoomTrack>,
    /// Which version of the queue this state goes with.
    pub queue_seq: i64,
    pub queue_length: i32,
    pub queue_index: i32,
    pub is_playing: bool,
    pub position_ms: i64,
    pub anchor_ms: i64,
    /// The server's own reading of the position when it sent the frame.
    pub effective_position_ms: i64,
    pub updated_by: Option<String>,
    pub started_by: Option<String>,
    pub started_by_name: Option<String>,
    pub updated_at_ms: i64,
}

impl Default for RoomPlayback {
    fn default() -> Self {
        Self {
            seq: 0,
            track: None,
            queue_seq: 0,
            queue_length: 0,
            queue_index: -1,
            is_playing: false,
            position_ms: 0,
            anchor_ms: 0,
            effective_position_ms: 0,
            updated_by: None,
            started_by: None,
            started_by_name: None,
            updated_at_ms: 0,
        }
    }
}

/// The room's running order. `seq` tells a device its copy is stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomQueue {
    pub seq: i64,
    pub index: i32,
    pub items: Vec<RoomTrack>,
}

impl Default for RoomQueue {
    fn default() -> Self {
        Self {
            seq: 0,
            index: -1,
            items: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomSnapshot {
    pub code: String,
    pub name: String,
    pub discoverable: bool,
    pub created_at_ms: i64,
    pub max_members: u32,
    pub host_only_control: bool,
    pub guests_can_queue: bool,
    pub members: Vec<RoomMember>,
    pub playback: RoomPlayback,
    pub queue: RoomQueue,
    pub server_ms: i64,
}

impl Default for RoomSnapshot {
    fn default() -> Self {
        Self {
            code: String::new(),
            name: String::new(),
            discoverable: false,
            created_at_ms: 0,
            max_members: 5,
            host_only_control: true,
            guests_can_queue: true,
            members: Vec::new(),
            playback: RoomPlayback::default(),
            queue: RoomQueue::default(),
            server_ms: 0,
        }
    }
}

/// The answer to a create or a join: the code, and this device's key to the room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomMembership {
    pub code: String,
    pub token: String,
    pub you: RoomMember,
    pub party: RoomSnapshot,
}

/// Who is in a room, for someone deciding whether to join it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomPreview {
    pub code: String,
    pub host_name: String,
    pub member_count: u32,
    pub max_members: u32,
    pub is_full: bool,
    pub name: String,
    pub is_playing: bool,
    pub track_title: Option<String>,
    pub track_artist: Option<String>,
    pub thumbnail_url: Option<String>,
    pub members: Vec<PreviewMember>,
}

/// A member as a preview shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PreviewMember {
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub is_host: bool,
}

/// A discoverable room as the list shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RoomListing {
    pub code: String,
    pub name: String,
    pub host_name: String,
    pub member_count: u32,
    pub max_members: u32,
    pub is_playing: bool,
    pub track_title: Option<String>,
    pub track_artist: Option<String>,
    pub thumbnail_url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct RoomListingPage {
    pub rooms: Vec<RoomListing>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JoinRequest {
    pub user_id: String,
    pub device_id: String,
    pub display_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discoverable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guests_can_queue: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_members: Option<u32>,
    /// Asks for the room under this code: a host bringing its room back after a restart.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub(crate) struct ApiError {
    pub error: String,
    pub message: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_reads_from_the_servers_json() {
        let json = r#"{
            "code":"ABC123","name":"Friday","discoverable":true,"maxMembers":6,
            "hostOnlyControl":true,"guestsCanQueue":false,"serverMs":1700000000000,
            "members":[{"memberId":"m1","displayName":"Aarush","isHost":true,"connected":true}],
            "playback":{"seq":4,"track":{"videoId":"ytm:track:abc","title":"Song","durationMs":200000},
                "queueSeq":2,"queueIndex":0,"isPlaying":true,"positionMs":1000,"anchorMs":5},
            "queue":{"seq":2,"index":0,"items":[{"videoId":"ytm:track:abc"}]},
            "somethingNew":42
        }"#;
        let room: RoomSnapshot = serde_json::from_str(json).unwrap();
        assert_eq!(room.max_members, 6);
        assert!(!room.guests_can_queue);
        assert_eq!(room.members[0].display_name, "Aarush");
        let track = room.playback.track.unwrap();
        assert_eq!(track.duration_ms, Some(200_000));
        assert_eq!(track.youtube_id(), Some("abc"));
        assert_eq!(
            track.artwork().as_deref(),
            Some("https://i.ytimg.com/vi/abc/hqdefault.jpg")
        );
        assert_eq!(room.queue.items.len(), 1);
    }

    #[test]
    fn a_track_leaves_out_what_it_does_not_have() {
        let track = RoomTrack {
            video_id: "spotify:track:1".into(),
            title: "T".into(),
            ..Default::default()
        };
        let json = serde_json::to_value(&track).unwrap();
        assert_eq!(json["videoId"], "spotify:track:1");
        assert!(json.get("thumbnailUrl").is_none());
        assert!(json.get("durationMs").is_none());
        assert_eq!(track.spotify_uri(), Some("spotify:track:1"));
        assert!(shareable_id(&track.video_id));
        assert!(!shareable_id("file:/music/a.flac"));
    }
}
