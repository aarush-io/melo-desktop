//! One order for lyrics found anywhere, so the list reads the same whichever sources
//! answered: the right length first, then the most timing, then the closest length.

use melo_models::{Lyrics, LyricsCandidate};

/// A result counts as the same recording when its length is this close.
pub const SAME_LENGTH_MS: u64 = 3_000;

/// How much timing a set of lyrics has: word by word, line by line, or none.
pub fn timing(lyrics: &Lyrics) -> u8 {
    if lyrics.synced.iter().any(|l| !l.words.is_empty()) {
        0
    } else if lyrics.is_synced() {
        1
    } else {
        2
    }
}

/// How far the result's length is from the song's, in ms; 0 when either is unknown.
pub fn length_off(candidate_ms: u64, song_ms: u64) -> u64 {
    if candidate_ms == 0 || song_ms == 0 {
        0
    } else {
        candidate_ms.abs_diff(song_ms)
    }
}

/// Sorts in place. Ties keep the order the sources gave, so a source listed first wins.
pub fn rank_candidates(list: &mut [LyricsCandidate], song_ms: u64) {
    list.sort_by_key(|c| {
        let off = length_off(c.duration_ms, song_ms);
        (off > SAME_LENGTH_MS, timing(&c.lyrics), off / 1_000)
    });
}

/// Leaves out copies of lyrics already in the list: the same words with the same timings
/// to the second. Run after ranking, so the best-placed copy stays.
pub fn drop_copies(list: &mut Vec<LyricsCandidate>) {
    let mut seen = std::collections::HashSet::new();
    list.retain(|c| seen.insert(fingerprint(&c.lyrics)));
}

fn fingerprint(lyrics: &Lyrics) -> String {
    let words = |text: &str| {
        text.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    if lyrics.is_synced() {
        lyrics
            .synced
            .iter()
            .map(|l| format!("{}:{}", l.start_ms / 1_000, words(&l.text)))
            .collect::<Vec<_>>()
            .join("|")
    } else if lyrics.instrumental {
        "instrumental".into()
    } else {
        format!(
            "plain:{}",
            words(lyrics.plain.as_deref().unwrap_or_default())
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use melo_models::{LyricLine, LyricWord, LyricsSource};

    fn found(id: &str, duration_ms: u64, timed: u8) -> LyricsCandidate {
        let words = |t: u64| {
            if timed == 0 {
                vec![LyricWord {
                    start_ms: t,
                    text: "la".into(),
                }]
            } else {
                Vec::new()
            }
        };
        let synced = if timed < 2 {
            vec![LyricLine {
                start_ms: 1_000,
                text: "la".into(),
                words: words(1_000),
            }]
        } else {
            Vec::new()
        };
        LyricsCandidate {
            id: id.into(),
            title: "S".into(),
            artist: "A".into(),
            album: None,
            duration_ms,
            lyrics: Lyrics {
                source: LyricsSource::Lrclib,
                synced,
                plain: Some("la".into()),
                instrumental: false,
                credit: None,
            },
        }
    }

    #[test]
    fn timed_beats_plain_of_the_same_length_whatever_the_source_order() {
        let mut list = vec![
            found("plain", 200_000, 2),
            found("lines", 201_000, 1),
            found("far-words", 260_000, 0),
            found("words", 199_000, 0),
        ];
        rank_candidates(&mut list, 200_000);
        let order: Vec<_> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(order, ["words", "lines", "plain", "far-words"]);
    }

    #[test]
    fn drops_copies_but_keeps_other_timings() {
        let mut list = vec![
            found("a", 200_000, 1),
            found("copy", 200_000, 1),
            found("plain", 200_000, 2),
        ];
        let mut retimed = found("retimed", 200_000, 1);
        retimed.lyrics.synced[0].start_ms = 4_000;
        list.push(retimed);
        drop_copies(&mut list);
        let ids: Vec<_> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["a", "plain", "retimed"]);
    }

    #[test]
    fn unknown_lengths_count_as_close() {
        let mut list = vec![found("plain", 0, 2), found("lines", 0, 1)];
        rank_candidates(&mut list, 200_000);
        assert_eq!(list[0].id, "lines");
    }
}
