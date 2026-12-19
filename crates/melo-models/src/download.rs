//! Songs saved to play without the network.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadState {
    #[default]
    Queued,
    Done,
    Failed,
}

impl DownloadState {
    pub fn as_str(self) -> &'static str {
        match self {
            DownloadState::Queued => "queued",
            DownloadState::Done => "done",
            DownloadState::Failed => "failed",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "done" => DownloadState::Done,
            "failed" => DownloadState::Failed,
            _ => DownloadState::Queued,
        }
    }
}

/// One saved song.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Download {
    /// The song's Melo id: `ytm:track:<video id>` or `spotify:track:<id>`.
    pub id: String,
    pub video_id: Option<String>,
    pub spotify_uri: Option<String>,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: u64,
    pub art_url: Option<String>,
    /// File name of the cover in the art cache.
    pub art: Option<String>,
    /// The audio file, once saved.
    pub path: Option<String>,
    pub size_bytes: u64,
    /// The words, as LRC when they have timings.
    pub lyrics: Option<String>,
    /// Loudness correction for normalization, in dB.
    pub gain_db: Option<f32>,
    pub state: DownloadState,
    pub error: Option<String>,
    /// When it was asked for, in Unix seconds.
    pub added_at: i64,
}
