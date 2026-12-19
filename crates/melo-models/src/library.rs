//! Music library types: folders, albums and tracks.

use serde::{Deserialize, Serialize};

/// A folder the user added to the library.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: i64,
    pub path: String,
    pub track_count: i64,
}

/// One playable file, or a YouTube Music song that is fetched when it's about to play.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_id: Option<i64>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u16>,
    pub duration_ms: u64,
    /// File name of the cover in the art cache, if the file has one.
    pub art: Option<String>,
    /// Loudness correction to apply when normalization is on, in dB.
    pub gain_db: Option<f32>,
    /// Set for a YouTube Music song; its audio is saved at `path` once fetched.
    #[serde(default)]
    pub video_id: Option<String>,
    /// The cover's web address, shown until `art` is saved.
    #[serde(default)]
    pub art_url: Option<String>,
    /// Set for a Spotify song, which plays through its match on YouTube Music: `video_id` is
    /// filled in when the match is found.
    #[serde(default)]
    pub spotify_uri: Option<String>,
    /// Set for a song picked from an add-on's search; its file is saved at `path` once
    /// fetched.
    #[serde(default)]
    pub addon: Option<AddonRef>,
    /// What the audio is when it came from an add-on, such as "Lossless 24-bit 96.0 kHz".
    #[serde(default)]
    pub quality: Option<String>,
}

/// A song in one of the listener's add-ons.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddonRef {
    pub addon_id: String,
    pub track_id: String,
}

/// Tracks grouped by album title and album artist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Album {
    pub id: i64,
    pub title: String,
    pub artist: String,
    pub year: Option<u16>,
    pub art: Option<String>,
    pub track_count: i64,
    pub duration_ms: u64,
}

/// How a folder scan is going, sent while it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanProgress {
    pub folder: String,
    /// Files looked at so far.
    pub seen: u64,
    pub added: u64,
    pub updated: u64,
    pub removed: u64,
    /// Files that could not be read.
    pub failed: u64,
    pub done: bool,
}

/// Melo plays everything at about the level streaming services use.
pub const TARGET_LUFS: f64 = -14.0;
/// ReplayGain tags are written against −18 LUFS.
const REPLAYGAIN_REFERENCE_LUFS: f64 = -18.0;
/// Quiet tracks are lifted by at most this much.
const MAX_BOOST_DB: f64 = 9.0;

/// The gain, in dB, that brings a track to [`TARGET_LUFS`] without clipping.
///
/// A ReplayGain track tag wins over Melo's own measurement, since the tagger saw the whole
/// file. `peak` is the loudest sample, 1.0 being full scale. `None` means nothing is known yet.
pub fn normalization_gain_db(
    replaygain_db: Option<f64>,
    measured_lufs: Option<f64>,
    peak: Option<f64>,
) -> Option<f32> {
    let gain = match (replaygain_db, measured_lufs) {
        (Some(rg), _) if rg.is_finite() => rg + (TARGET_LUFS - REPLAYGAIN_REFERENCE_LUFS),
        (_, Some(lufs)) if lufs.is_finite() => TARGET_LUFS - lufs,
        _ => return None,
    };
    let mut gain = gain.min(MAX_BOOST_DB);
    if let Some(peak) = peak.filter(|p| *p > 0.0) {
        let headroom = -20.0 * peak.log10();
        gain = gain.min(headroom.max(0.0));
    }
    Some(gain as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaygain_is_moved_to_our_target() {
        assert_eq!(normalization_gain_db(Some(-6.0), None, None), Some(-2.0));
    }

    #[test]
    fn boost_stops_before_clipping() {
        let gain = normalization_gain_db(None, Some(-30.0), Some(0.5)).unwrap();
        assert!((gain - 6.0206).abs() < 0.01, "{gain}");
    }

    #[test]
    fn loud_tracks_come_down() {
        assert_eq!(
            normalization_gain_db(None, Some(-8.0), Some(1.0)),
            Some(-6.0)
        );
    }

    #[test]
    fn nothing_known_means_no_change() {
        assert_eq!(normalization_gain_db(None, None, None), None);
    }
}
