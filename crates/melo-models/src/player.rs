//! Player state, as the UI and the OS media controls see it.

use serde::{Deserialize, Serialize};

use crate::library::Track;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    #[default]
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    Off,
    /// Start the queue again after the last track.
    All,
    /// Play the current track again and again.
    One,
}

/// A running sleep timer, as the UI shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SleepTimer {
    /// Music fades out and pauses at this time, in milliseconds since the Unix epoch.
    At { ends_at_ms: u64 },
    /// Music stops when the current track ends.
    EndOfTrack,
}

/// A snapshot of the player, sent to the UI whenever it changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub status: PlaybackStatus,
    pub track: Option<Track>,
    pub position_ms: u64,
    /// Slider value from 0 to 1.
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// Index of the current track in [`QueueView::tracks`].
    pub queue_index: Option<usize>,
    pub queue_len: usize,
    /// Set when the last thing that went wrong is worth showing.
    pub error: Option<String>,
    /// Goes up each time something goes wrong, so the same message twice still shows twice.
    #[serde(default)]
    pub error_id: u64,
    /// The current track is being fetched before it can play, as a YouTube song is.
    #[serde(default)]
    pub loading: bool,
    #[serde(default)]
    pub sleep_timer: Option<SleepTimer>,
}

/// The queue in play order, as the UI shows it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct QueueView {
    pub tracks: Vec<Track>,
    /// How many of `tracks` are the listener's own. The rest are similar songs Melo added.
    pub own: usize,
    pub index: Option<usize>,
    /// Places in `tracks` whose file is gone from this computer, which are skipped.
    #[serde(default)]
    pub missing: Vec<usize>,
}

/// The queue as it is kept between runs, so Melo opens where it was closed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SavedQueue {
    /// In play order, which is the shuffled one with shuffle on.
    pub tracks: Vec<Track>,
    /// Places in `tracks`, in the order the songs were added.
    pub original: Vec<usize>,
    pub shuffle: bool,
    pub index: Option<usize>,
    /// How far into the current song.
    pub position_ms: u64,
}

/// What similar songs are doing, or why there are none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimilarStatus {
    /// Switched off.
    #[default]
    Off,
    /// A Together room plays only what people add.
    Room,
    /// Offline mode is on.
    Offline,
    /// Repeat is on, so the queue has no end.
    Repeat,
    /// The sleep timer stops the music after this song.
    Sleep,
    /// The last song is a file, which nothing similar can be looked up for.
    File,
    /// The queue isn't near its end yet.
    Waiting,
    Looking,
    /// They are in the queue.
    Ready,
    /// The lookup failed, and is tried again.
    Failed,
    /// There were none.
    Nothing,
}

/// The similar songs part of the queue, as the UI shows it. The songs themselves are in
/// [`QueueView::tracks`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimilarView {
    pub status: SimilarStatus,
    /// The title of the song they are like.
    pub like: Option<String>,
}
