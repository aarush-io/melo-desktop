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
/// the same recording, cut short. Film songs often come in a sad, female or unplugged
/// version, or a reprise, which are different recordings too.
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
    "reprise",
    "unplugged",
    "female",
    "sad",
    "ringtone",
    "teaser",
    "trailer",
    "shorts",
    "status",
];

/// Scores at or above this are a match.
const MATCH: f32 = 60.0;
/// A score this high needs no more searching.
pub const SURE: f32 = 85.0;
/// Longer than this apart and it's a different recording.
const MAX_GAP_MS: u64 = 15_000;
/// How many of the song's artists to search with, one at a time.
const QUERY_ARTISTS: usize = 3;

/// What to search YouTube Music for, best first. Each is tried until one finds a sure match.
///
/// Film songs on Spotify often credit the composer first, while YouTube Music credits the
/// singers, so each of the first few artists gets its own search, and then the title alone.
pub fn queries(song: &SpotifySong) -> Vec<String> {
    let title = base_title(&song.title);
    let mut out: Vec<String> = song
        .artists
        .iter()
        .take(QUERY_ARTISTS)
        .map(|artist| format!("{title} {artist}"))
        .collect();
    out.push(title);
    let mut seen = HashSet::new();
    out.retain(|q| seen.insert(q.to_lowercase()));
    out
}

/// The first query.
pub fn query(song: &SpotifySong) -> String {
    queries(song).swap_remove(0)
}

/// The candidates that match, best first. Equal scores keep search order, which puts the
/// likeliest first.
pub fn ranked(song: &SpotifySong, candidates: &[Candidate<'_>]) -> Vec<(usize, f32)> {
    let mut found: Vec<(usize, f32)> = candidates
        .iter()
        .enumerate()
        .filter_map(|(i, c)| score(song, c).map(|s| (i, s)))
        .filter(|(_, s)| *s >= MATCH)
        .collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found
}

/// The best candidate, if any is good enough.
pub fn best(song: &SpotifySong, candidates: &[Candidate<'_>]) -> Option<usize> {
    ranked(song, candidates).first().map(|(i, _)| *i)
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

    let title = title_likeness(&base_title(&song.title), &base_title(candidate.title));

    let offered_artists = words(candidate.artist);
    let artist = song
        .artists
        .iter()
        .map(|a| words(a))
        .filter(|a| !a.is_empty())
        .map(|a| shared(&a, &offered_artists))
        .fold(0.0f32, f32::max);
    // An artist credited in YouTube's title instead ("Song (feat. X)") still counts, but
    // only after "feat." or "with": a film's name in "(From …)" is not an artist.
    let artist = if artist < 0.5 {
        let featured = words(featured(candidate.title));
        let in_title = song
            .artists
            .iter()
            .map(|a| words(a))
            .filter(|a| !a.is_empty() && a.is_subset(&featured))
            .map(|_| 0.8)
            .fold(0.0f32, f32::max);
        artist.max(in_title)
    } else {
        artist
    };

    let length = match gap {
        Some(g) if g <= 2_000 => 1.0,
        Some(g) if g <= 5_000 => 0.7,
        Some(_) => 0.3,
        None => 0.5,
    };

    if title < 0.5 || artist < 0.5 {
        return None;
    }
    // Without a length to go by, the title has to say it plainly.
    if gap.is_none() && title < 0.8 {
        return None;
    }
    Some(title * 50.0 + artist * 30.0 + length * 20.0)
}

/// How alike two titles are, 0 to 1: by whole words, or letter by letter, since a Hindi or
/// Punjabi title can be spelt in Latin letters more than one way ("Saware", "Saawre").
fn title_likeness(a: &str, b: &str) -> f32 {
    let by_words = dice(&words(a), &words(b));
    let by_letters = bigram_dice(&letters(a), &letters(b));
    by_words.max(by_letters)
}

/// The share of `wanted`'s words found in `offered`, a word counting when it's spelt nearly
/// the same ("Arjit", "Arijit").
fn shared(wanted: &HashSet<String>, offered: &HashSet<String>) -> f32 {
    let found = wanted
        .iter()
        .filter(|w| {
            offered.contains(*w)
                || (w.chars().count() >= 4
                    && offered
                        .iter()
                        .any(|o| o.chars().count() >= 4 && bigram_dice(w, o) >= 0.7))
        })
        .count();
    found as f32 / wanted.len() as f32
}

/// The part of a title after "feat.", "ft." or "with", where YouTube puts guest artists.
fn featured(title: &str) -> &str {
    let lower = title.to_lowercase();
    let at = ["feat.", "feat ", "ft.", "ft ", "featuring ", "with "]
        .iter()
        .filter_map(|m| {
            lower
                .match_indices(m)
                .find(|(i, _)| *i == 0 || !lower.as_bytes()[i - 1].is_ascii_alphanumeric())
                .map(|(i, _)| i + m.len())
        })
        .min();
    // `lower` may differ in length from `title` for some letters; fall back to nothing.
    match at {
        Some(i) if lower.len() == title.len() => &title[i..],
        _ => "",
    }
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
    let out = match cut {
        Some(at) => out[..at].trim(),
        None => out.trim(),
    };
    // A title that is all notes ("(Intro)") keeps them.
    if out.is_empty() {
        title.trim().to_string()
    } else {
        out.to_string()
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

/// Lower-case letters and digits with nothing between them.
fn letters(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn versions(text: &str) -> HashSet<&'static str> {
    let lower = text.to_lowercase();
    let list: Vec<&str> = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let mut found: HashSet<&'static str> = VERSION_WORDS
        .iter()
        .copied()
        .filter(|v| list.contains(v))
        .collect();
    // A clip: "1 Min Music", "30 sec".
    let clip = list.windows(2).any(|w| {
        w[0].bytes().all(|b| b.is_ascii_digit())
            && matches!(
                w[1],
                "min" | "mins" | "minute" | "minutes" | "sec" | "secs" | "seconds"
            )
    });
    if clip {
        found.insert("clip");
    }
    found
}

/// Dice's coefficient of two word sets: 1 when equal, 0 when nothing is shared.
fn dice(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    2.0 * a.intersection(b).count() as f32 / (a.len() + b.len()) as f32
}

/// Dice's coefficient of the letter pairs in two strings.
fn bigram_dice(a: &str, b: &str) -> f32 {
    let pairs = |s: &str| {
        let chars: Vec<char> = s.chars().collect();
        chars.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()
    };
    let (a, mut b) = (pairs(a), pairs(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let total = a.len() + b.len();
    let mut common = 0;
    for p in &a {
        if let Some(at) = b.iter().position(|q| q == p) {
            b.swap_remove(at);
            common += 1;
        }
    }
    2.0 * common as f32 / total as f32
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
        assert_eq!(
            queries(&s),
            ["Sunflower Post Malone", "Sunflower Swae Lee", "Sunflower"]
        );
    }

    #[test]
    fn a_film_song_matches_when_youtube_credits_only_the_singer() {
        let s = song(
            "Apna Bana Le (From \"Bhediya\")",
            &["Sachin-Jigar", "Arijit Singh", "Amitabh Bhattacharya"],
            261_000,
        );
        assert!(
            score(
                &s,
                &c("Apna Bana Le (From \"Bhediya\")", "Arijit Singh", 262_000)
            )
            .is_some()
        );
    }

    #[test]
    fn spellings_of_a_hindi_title_match() {
        let s = song("Saware", &["Arijit Singh"], 300_000);
        assert!(score(&s, &c("Saawre", "Arijit Singh", 300_500)).is_some());
        let s = song("Jab Bhi Teri Yaad Ayegi", &["Arijit Singh"], 250_000);
        assert!(score(&s, &c("Jab Bhi Teri Yaad Aayegi", "Arjit Singh", 251_000)).is_some());
    }

    #[test]
    fn a_reprise_and_a_short_clip_are_other_versions() {
        let s = song("Ek Tarfa", &["Darshan Raval"], 260_000);
        assert_eq!(
            score(&s, &c("Ek Tarfa (Reprise)", "Darshan Raval", 258_000)),
            None
        );
        let s = song("Manmarziyaan", &["Keshav Tyohar"], 180_000);
        assert_eq!(
            score(&s, &c("Manmarziyaan (1 Min Music)", "Keshav Tyohar", 0)),
            None
        );
    }

    #[test]
    fn a_film_name_in_the_title_is_not_an_artist() {
        let s = song("Kho Gaye", &["Taaruk Raina", "Mismatched"], 200_000);
        assert_eq!(
            score(&s, &c("Kho Gaye (From \"Mismatched\")", "Release", 200_000)),
            None
        );
    }

    #[test]
    fn without_a_length_the_title_must_be_close() {
        let s = song("Yellow", &["Coldplay"], 266_000);
        assert!(score(&s, &c("Yellow", "Coldplay", 0)).is_some());
        assert_eq!(score(&s, &c("Yellow Submarine Song", "Coldplay", 0)), None);
    }
}
