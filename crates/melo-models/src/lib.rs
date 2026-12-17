//! Shared types for Melo Desktop.
//!
//! This crate holds plain data with no platform, storage or UI code, so every
//! other crate (and the Tauri shell) can depend on it freely.

pub mod library;
pub mod player;
pub mod settings;
pub mod youtube;

pub use library::{Album, Folder, ScanProgress, Track};
pub use player::{PlaybackStatus, PlayerState, QueueView, Repeat};
pub use settings::{Settings, StreamQuality, Theme};
pub use youtube::{
    YouTubeAccount, YouTubeBrowse, YouTubeCard, YouTubeCardKind, YouTubeHeader, YouTubeItem,
    YouTubeLink, YouTubeMore, YouTubePage, YouTubePageKind, YouTubeSearchFilter, YouTubeSession,
    YouTubeShelf, YouTubeShelfStyle, YouTubeSong,
};
