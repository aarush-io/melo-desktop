//! Matching a Spotify song to the same recording on YouTube Music, which Melo plays.
//!
//! Each candidate from a YouTube Music song search gets a score from its title, its artists
//! and its length. A different version of the song (a remix, a live take, a sped-up edit) is
//! turned down unless the Spotify song is that version too.

use std::collections::HashSet;

use melo_models::SpotifySong;

/// A song YouTube Music offered for a Spotify song.
#[derive(Debug, Clone, Copy)]
pub struct Candidate<'a> {
    pub title: &'a str,
    /// The credited artists, as one line.
    pub artist: &'a str,
    pub album: Option<&'a str>,
    /// 0 when unknown.
    pub duration_ms: u64,
}

/// Words that name a different version of a recording. "Edit" isn't one: a radio edit is
/// the same recording, cut short.
const VERSION_WORDS: &[&str] = &[
    "remix",
    "live",
    "acoustic",
    "instrumental",
    "karaoke",
    "cover",
    "sped",
    "slowed",
    "nightcore",
    "reverb",
    "8d",
    "demo",
    "mashup",
    "extended",
    "orchestral",
    "piano",
    "lofi",
];

/// Scores at or above this are a match.
const MATCH: f32 = 60.0;
/// Longer than this apart and it's a different recording.
const MAX_GAP_MS: u64 = 15_000;

/// What to search YouTube Music for.
pub fn query(song: &SpotifySong) -> String {
    let title = base_title(&song.title);
    match song.artists.first() {
        Some(artist) => format!("{title} {artist}"),
        None => title,
    }
}

/// The best candidate, if any is good enough.
pub fn best(song: &SpotifySong, candidates: &[Candidate<'_>]) -> Option<usize> {
    candidates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| score(song, c).map(|s| (i, s)))
        .filter(|(_, s)| *s >= MATCH)
        // The first of equal scores: search puts the likeliest first.
        .fold(None, |best: Option<(usize, f32)>, (i, s)| match best {
            Some((_, top)) if top >= s => best,
            _ => Some((i, s)),
        })
        .map(|(i, _)| i)
}

/// How well `candidate` matches `song`, out of about 100, or `None` when it's clearly a
/// different recording.
pub fn score(song: &SpotifySong, candidate: &Candidate<'_>) -> Option<f32> {
    // Length first: the surest sign of a different recording.
    let gap = (song.duration_ms > 0 && candidate.duration_ms > 0)
        .then(|| song.duration_ms.abs_diff(candidate.duration_ms));
    if gap.is_some_and(|g| g > MAX_GAP_MS) {
        return None;
    }

    let wanted = words(&base_title(&song.title));
    let offered = words(&base_title(candidate.title));
    let title = dice(&wanted, &offered);

    // Different versions: a word like "remix" in one title (or album) but not the other.
    let wanted_versions = versions(&format!(
        "{} {}",
        song.title,
        song.album.as_deref().unwrap_or("")
    ));
    let offered_versions = versions(&format!(
        "{} {}",
        candidate.title,
        candidate.album.unwrap_or("")
    ));
    if wanted_versions != offered_versions {
        return None;
    }

    let offered_artists = words(candidate.artist);
    let artist = song
        .artists
        .iter()
        .map(|a| words(a))
        .filter(|a| !a.is_empty())
        .map(|a| a.intersection(&offered_artists).count() as f32 / a.len() as f32)
        .fold(0.0f32, f32::max);
    // An artist credited in YouTube's title instead ("Song (feat. X)") still counts.
    let artist = if artist == 0.0 {
        let in_title = words(candidate.title);
        song.artists
            .iter()
            .map(|a| words(a))
            .filter(|a| !a.is_empty() && a.is_subset(&in_title))
            .map(|_| 0.8)
            .fold(0.0f32, f32::max)
    } else {
        artist
    };

    let length = match gap {
        Some(g) if g <= 2_000 => 1.0,
        Some(g) if g <= 5_000 => 0.7,
        Some(_) => 0.3,
        None => 0.5,
    };

    if title < 0.5 || artist == 0.0 {
        return None;
    }
    Some(title * 50.0 + artist * 30.0 + length * 20.0)
}

/// The title without featured artists or bracketed notes such as "(Remastered 2011)" or
/// " - Radio Edit". Version words in them are compared separately.
fn base_title(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut depth = 0u32;
    for c in title.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    // " - Remastered 2009", " - From the film ...".
    let out = match out.find(" - ") {
        Some(at) if at > 0 => &out[..at],
        _ => &out,
    };
    // "feat. X" outside brackets.
    let lower = out.to_lowercase();
    let cut = [" feat.", " feat ", " ft.", " ft ", " featuring "]
        .iter()
        .filter_map(|m| lower.find(m))
        .min();
    match cut {
        Some(at) => out[..at].trim().to_string(),
        None => out.trim().to_string(),
    }
}

/// Lower-case words, letters and digits only, with "&" read as "and".
fn words(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .replace('&', " and ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn versions(text: &str) -> HashSet<&'static str> {
    let found = words(text);
    VERSION_WORDS
        .iter()
        .copied()
        .filter(|v| found.contains(*v))
        .collect()
}

/// Dice's coefficient of two word sets: 1 when equal, 0 when nothing is shared.
fn dice(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    2.0 * a.intersection(b).count() as f32 / (a.len() + b.len()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artists: &[&str], ms: u64) -> SpotifySong {
        SpotifySong {
            uri: "spotify:track:x".into(),
            title: title.into(),
            artists: artists.iter().map(|a| a.to_string()).collect(),
            duration_ms: ms,
            ..SpotifySong::default()
        }
    }

    fn c<'a>(title: &'a str, artist: &'a str, ms: u64) -> Candidate<'a> {
        Candidate {
            title,
            artist,
            album: None,
            duration_ms: ms,
        }
    }

    #[test]
    fn titles_lose_their_notes() {
        assert_eq!(
            base_title("Here Comes the Sun - Remastered 2009"),
            "Here Comes the Sun"
        );
        assert_eq!(base_title("Sunflower (feat. Swae Lee)"), "Sunflower");
        assert_eq!(base_title("Stay feat. Justin Bieber"), "Stay");
        assert_eq!(base_title("Hello [Official Audio]"), "Hello");
    }

    #[test]
    fn the_same_song_matches_and_the_best_one_wins() {
        let s = song("Blinding Lights", &["The Weeknd"], 200_040);
        let candidates = [
            c("Blinding Lights (Slowed)", "The Weeknd", 230_000),
            c("Blinding Lights", "Some Cover Band", 200_000),
            c("Blinding Lights", "The Weeknd", 201_000),
        ];
        assert_eq!(best(&s, &candidates), Some(2));
    }

    #[test]
    fn other_versions_and_lengths_are_turned_down() {
        let s = song("Levitating", &["Dua Lipa"], 203_000);
        assert_eq!(
            score(&s, &c("Levitating (Remix)", "Dua Lipa", 205_000)),
            None
        );
        assert_eq!(
            score(&s, &c("Levitating (Live)", "Dua Lipa", 203_000)),
            None
        );
        assert_eq!(score(&s, &c("Levitating", "Dua Lipa", 260_000)), None);
        // But a remix matches its own remix.
        let remix = song(
            "Levitating (feat. DaBaby) - Remix",
            &["Dua Lipa", "DaBaby"],
            203_000,
        );
        assert!(
            score(
                &remix,
                &c("Levitating (Remix)", "Dua Lipa & DaBaby", 204_000)
            )
            .is_some()
        );
    }

    #[test]
    fn a_radio_edit_and_a_remaster_are_the_same_song() {
        let s = song("Mr. Brightside - Radio Edit", &["The Killers"], 222_000);
        assert!(score(&s, &c("Mr. Brightside", "The Killers", 222_500)).is_some());
        let s = song("Bohemian Rhapsody - Remastered 2011", &["Queen"], 354_000);
        assert!(score(&s, &c("Bohemian Rhapsody", "Queen", 355_000)).is_some());
    }

    #[test]
    fn a_featured_artist_in_the_title_counts() {
        let s = song("Sunflower", &["Post Malone", "Swae Lee"], 158_000);
        assert!(
            score(
                &s,
                &c(
                    "Sunflower (feat. Swae Lee)",
                    "Spider-Verse Soundtrack",
                    158_000
                )
            )
            .is_some()
        );
    }

    #[test]
    fn a_different_song_by_the_same_artist_is_not_a_match() {
        let s = song("Yellow", &["Coldplay"], 266_000);
        assert_eq!(best(&s, &[c("Clocks", "Coldplay", 266_000)]), None);
    }

    #[test]
    fn the_query_is_the_title_and_first_artist() {
        let s = song(
            "Sunflower (feat. Swae Lee)",
            &["Post Malone", "Swae Lee"],
            0,
        );
        assert_eq!(query(&s), "Sunflower Post Malone");
    }
}
