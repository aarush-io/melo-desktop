//! Shared types for Melo Desktop.
//!
//! This crate holds plain data with no platform, storage or UI code, so every
//! other crate (and the Tauri shell) can depend on it freely.

pub mod download;
pub mod library;
pub mod link;
pub mod lyrics;
pub mod player;
pub mod settings;
pub mod spotify;
pub mod youtube;

pub use download::{Download, DownloadState};
pub use library::{AddonRef, Album, Folder, ScanProgress, Track};
pub use link::MeloLink;
pub use lyrics::{LyricLine, LyricWord, Lyrics, LyricsCandidate, LyricsSource};
pub use player::{
    PlaybackStatus, PlayerState, QueueView, Repeat, SavedQueue, SimilarStatus, SimilarView,
    SleepTimer,
};
pub use settings::{Hotkeys, Settings, StreamQuality, Style, Theme, UpdateChannel};
pub use spotify::{SpotifyPlaylist, SpotifySearch, SpotifySession, SpotifySignIn, SpotifySong};
pub use youtube::{
    YouTubeAccount, YouTubeBrowse, YouTubeCard, YouTubeCardKind, YouTubeHeader, YouTubeItem,
    YouTubeLink, YouTubeMore, YouTubePage, YouTubePageKind, YouTubePlaylistChoice, YouTubePrivacy,
    YouTubeSearchFilter, YouTubeSession, YouTubeShelf, YouTubeShelfStyle, YouTubeSong,
};
