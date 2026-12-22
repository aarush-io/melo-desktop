//! Song lyrics, synced to the music when the source has timings.

use serde::{Deserialize, Serialize};

/// Where a song's lyrics came from, shown under them as credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsSource {
    Lrclib,
    YouTubeMusic,
    /// An `.lrc` file next to a local song, or lyrics in its tags.
    File,
    /// NetEase Cloud Music.
    #[serde(rename = "netease")]
    NetEase,
}

/// One word of a line, for word-by-word highlighting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricWord {
    pub start_ms: u64,
    pub text: String,
}

/// One line of synced lyrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricLine {
    /// When the line starts, from the start of the song.
    pub start_ms: u64,
    pub text: String,
    /// Word timings, when the source has them. Empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<LyricWord>,
}

/// A song's lyrics: timed lines, plain text, or both.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lyrics {
    pub source: LyricsSource,
    /// Lines in time order, when the source has timings.
    #[serde(default)]
    pub synced: Vec<LyricLine>,
    /// The words without timings.
    #[serde(default)]
    pub plain: Option<String>,
    /// The song has no words.
    #[serde(default)]
    pub instrumental: bool,
    /// Credit line from the source, such as "Source: Musixmatch".
    #[serde(default)]
    pub credit: Option<String>,
}

/// One set of lyrics found for a song, offered when the automatic choice is wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricsCandidate {
    /// Stable within one search, for the list.
    pub id: String,
    /// The song these lyrics were written down for, as the source names it.
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    /// 0 when the source doesn't say.
    pub duration_ms: u64,
    pub lyrics: Lyrics,
}

impl Lyrics {
    pub fn is_synced(&self) -> bool {
        !self.synced.is_empty()
    }

    /// The index of the line being sung at `position_ms`, if any has started.
    pub fn line_at(&self, position_ms: u64) -> Option<usize> {
        let after = self.synced.partition_point(|l| l.start_ms <= position_ms);
        after.checked_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_ms: u64, text: &str) -> LyricLine {
        LyricLine {
            start_ms,
            text: text.into(),
            words: Vec::new(),
        }
    }

    #[test]
    fn finds_the_line_being_sung() {
        let lyrics = Lyrics {
            source: LyricsSource::Lrclib,
            synced: vec![line(1_000, "a"), line(5_000, "b"), line(9_000, "c")],
            plain: None,
            instrumental: false,
            credit: None,
        };
        assert_eq!(lyrics.line_at(0), None);
        assert_eq!(lyrics.line_at(1_000), Some(0));
        assert_eq!(lyrics.line_at(8_999), Some(1));
        assert_eq!(lyrics.line_at(60_000), Some(2));
    }
}
