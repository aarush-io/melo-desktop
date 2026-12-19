//! Reads what the library needs from one audio file's tags.

use std::path::Path;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, PictureType};
use lofty::tag::{Accessor, ItemKey, Tag};

/// File types Melo can both read tags from and play.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "opus", "m4a", "mp4", "aac", "wav", "aif", "aiff", "caf",
];

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileTags {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u16>,
    pub duration_ms: u64,
    pub rg_track_gain: Option<f64>,
    pub rg_track_peak: Option<f64>,
    /// The cover's bytes and a file extension for them.
    pub picture: Option<(Vec<u8>, &'static str)>,
}

pub const UNKNOWN_ARTIST: &str = "Unknown artist";

pub fn read(path: &Path) -> Result<FileTags, lofty::error::FileParseError> {
    let file = lofty::read_from_path(path)?;
    let duration_ms = file.properties().duration().as_millis() as u64;
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let fallback_title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let Some(tag) = tag else {
        return Ok(FileTags {
            title: fallback_title,
            artist: UNKNOWN_ARTIST.into(),
            duration_ms,
            ..FileTags::default()
        });
    };
    Ok(FileTags {
        title: clean(tag.title().map(|t| t.into_owned())).unwrap_or(fallback_title),
        artist: clean(tag.artist().map(|t| t.into_owned()))
            .unwrap_or_else(|| UNKNOWN_ARTIST.into()),
        album: clean(tag.album().map(|t| t.into_owned())),
        album_artist: clean(tag.get_string(ItemKey::AlbumArtist).map(str::to_owned)),
        track_no: tag.track(),
        disc_no: tag.disk(),
        year: tag.date().map(|d| d.year).filter(|y| *y > 0),
        duration_ms,
        rg_track_gain: tag
            .get_string(ItemKey::ReplayGainTrackGain)
            .and_then(parse_number),
        rg_track_peak: tag
            .get_string(ItemKey::ReplayGainTrackPeak)
            .and_then(parse_number),
        picture: cover(tag),
    })
}

fn clean(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().trim_matches('\0').to_owned())
        .filter(|v| !v.is_empty())
}

/// Reads "-6.54 dB" or "0.98" as a number.
fn parse_number(value: &str) -> Option<f64> {
    let value = value.trim();
    let value = value
        .strip_suffix("dB")
        .or_else(|| value.strip_suffix("db"))
        .unwrap_or(value);
    value.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

/// The front cover if tagged as one, else the first picture.
fn cover(tag: &Tag) -> Option<(Vec<u8>, &'static str)> {
    let pictures = tag.pictures();
    let picture = pictures
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first())?;
    let ext = match picture.mime_type() {
        Some(MimeType::Png) => "png",
        Some(MimeType::Gif) => "gif",
        Some(MimeType::Bmp) => "bmp",
        _ => "jpg",
    };
    (!picture.data().is_empty()).then(|| (picture.data().to_vec(), ext))
}

/// A cover image sitting next to the file, as many rips have.
pub fn folder_cover(dir: &Path) -> Option<std::path::PathBuf> {
    const NAMES: &[&str] = &["cover", "folder", "front", "album"];
    let entries = std::fs::read_dir(dir).ok()?;
    let mut best: Option<(usize, std::path::PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let (Some(stem), Some(ext)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.extension().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        if !matches!(ext.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png") {
            continue;
        }
        let stem = stem.to_ascii_lowercase();
        if let Some(rank) = NAMES.iter().position(|n| *n == stem)
            && best.as_ref().is_none_or(|(r, _)| rank < *r)
        {
            best = Some((rank, path));
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaygain_values_parse() {
        assert_eq!(parse_number("-6.54 dB"), Some(-6.54));
        assert_eq!(parse_number("+1.20 dB"), Some(1.2));
        assert_eq!(parse_number("0.988525"), Some(0.988525));
        assert_eq!(parse_number("loud"), None);
    }

    #[test]
    fn audio_files_are_recognised_by_extension() {
        assert!(is_audio_file(Path::new("a/B.FLAC")));
        assert!(is_audio_file(Path::new("song.mp3")));
        assert!(!is_audio_file(Path::new("cover.jpg")));
        assert!(!is_audio_file(Path::new("noext")));
    }
}

/// Lyrics kept with a local song: an `.lrc` file of the same name beside it, else the
/// lyrics tag inside the file. The text may be LRC with timings or plain words.
pub fn read_lyrics(path: &Path) -> Option<String> {
    let lrc = path.with_extension("lrc");
    if let Ok(text) = std::fs::read_to_string(&lrc)
        && !text.trim().is_empty()
    {
        return Some(text);
    }
    let file = lofty::read_from_path(path).ok()?;
    file.tags()
        .iter()
        .find_map(|t| t.get_string(ItemKey::Lyrics).map(str::to_owned))
        .filter(|s| !s.trim().is_empty())
}

#[cfg(test)]
mod lyrics_tests {
    use super::*;

    #[test]
    fn an_lrc_file_beside_the_song_wins() {
        let dir = tempfile::tempdir().unwrap();
        let song = dir.path().join("song.flac");
        std::fs::write(&song, b"not really flac").unwrap();
        assert_eq!(read_lyrics(&song), None);
        std::fs::write(dir.path().join("song.lrc"), "[00:01.00]Hi").unwrap();
        assert_eq!(read_lyrics(&song).as_deref(), Some("[00:01.00]Hi"));
    }
}

/// What a downloaded song is, to write into its file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewTags<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: Option<&'a str>,
    /// The cover's bytes.
    pub cover: Option<&'a [u8]>,
    /// The words, as LRC when there are timings.
    pub lyrics: Option<&'a str>,
}

/// Writes tags into a file of a kind that can hold them (MP4, Ogg, FLAC, MP3). Opus in WebM
/// can't, and gets an error, which callers treat as "kept beside the file instead".
pub fn write(path: &Path, tags: &NewTags<'_>) -> Result<(), String> {
    use lofty::config::WriteOptions;
    use lofty::picture::Picture;
    use lofty::tag::TagExt;

    let mut file = lofty::read_from_path(path).map_err(|e| e.to_string())?;
    let kind = file.primary_tag_type();
    if file.primary_tag().is_none() {
        file.insert_tag(Tag::new(kind));
    }
    let Some(tag) = file.primary_tag_mut() else {
        return Ok(());
    };
    tag.set_title(tags.title.to_string());
    tag.set_artist(tags.artist.to_string());
    if let Some(album) = tags.album.filter(|a| !a.trim().is_empty()) {
        tag.set_album(album.to_string());
    }
    if let Some(lyrics) = tags.lyrics.filter(|l| !l.trim().is_empty()) {
        tag.insert_text(ItemKey::Lyrics, lyrics.to_string());
    }
    if let Some(bytes) = tags.cover.filter(|b| !b.is_empty()) {
        let mime = match bytes.get(..4) {
            Some([0x89, b'P', b'N', b'G']) => MimeType::Png,
            _ => MimeType::Jpeg,
        };
        tag.remove_picture_type(PictureType::CoverFront);
        tag.push_picture(
            Picture::unchecked(bytes.to_vec())
                .pic_type(PictureType::CoverFront)
                .mime_type(mime)
                .build(),
        );
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod write_tests {
    use super::*;

    #[test]
    fn a_youtube_m4a_takes_tags_and_keeps_its_length() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../melo-engine/fixtures/tone-440hz-dash.m4a");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("song.m4a");
        std::fs::copy(&fixture, &path).unwrap();
        let before = read(&path).unwrap().duration_ms;
        let png = [0x89, b'P', b'N', b'G', 0, 0, 0, 0];
        write(
            &path,
            &NewTags {
                title: "Kesariya",
                artist: "Arijit Singh",
                album: Some("Brahmastra"),
                cover: Some(&png),
                lyrics: Some("[00:01.00]Hello"),
            },
        )
        .unwrap();
        let after = read(&path).unwrap();
        assert_eq!(after.title, "Kesariya");
        assert_eq!(after.artist, "Arijit Singh");
        assert_eq!(after.album.as_deref(), Some("Brahmastra"));
        assert_eq!(after.duration_ms, before);
        assert!(after.picture.is_some());
        assert_eq!(read_lyrics(&path).as_deref(), Some("[00:01.00]Hello"));
    }
}
