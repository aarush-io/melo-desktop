//! Tidies YouTube titles and artists before a lyrics lookup, so "Song (Official Video)" by
//! "Artist - Topic" finds "Song" by "Artist".

/// Words in brackets that are about the video, not the song.
const NOISE: &[&str] = &[
    "official",
    "video",
    "audio",
    "lyric",
    "lyrics",
    "visualizer",
    "visualiser",
    "music video",
    "mv",
    "hd",
    "4k",
    "remastered",
    "explicit",
];

/// The song's title without bracketed notes about the video, such as "(Official Video)".
pub fn clean_title(title: &str) -> String {
    let mut out = String::new();
    let mut rest = title;
    while let Some(start) = rest.find(['(', '[']) {
        let close = if rest[start..].starts_with('(') {
            ')'
        } else {
            ']'
        };
        let Some(len) = rest[start..].find(close) else {
            break;
        };
        let inner = rest[start + 1..start + len].to_lowercase();
        out.push_str(&rest[..start]);
        if !NOISE.iter().any(|n| inner.contains(n)) {
            out.push_str(&rest[start..=start + len]);
        }
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    // "Artist - Song" titles on music videos: keep the song part.
    let out = out.split(" | ").next().unwrap_or(&out).to_string();
    collapse(&out)
}

/// The first credited artist, without YouTube's " - Topic" suffix.
pub fn clean_artist(artist: &str) -> String {
    let a = artist.trim().trim_end_matches(" - Topic");
    let first = a
        .split([',', '&'])
        .next()
        .unwrap_or(a)
        .split(" feat")
        .next()
        .unwrap_or(a)
        .split(" ft.")
        .next()
        .unwrap_or(a);
    collapse(first)
}

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_notes_about_the_video() {
        assert_eq!(clean_title("Song (Official Video)"), "Song");
        assert_eq!(
            clean_title("Song [Lyric Video] (feat. X)"),
            "Song (feat. X)"
        );
        assert_eq!(clean_title("Song (Remix)"), "Song (Remix)");
        assert_eq!(clean_title("Song | Live at Home"), "Song");
    }

    #[test]
    fn keeps_the_first_artist() {
        assert_eq!(clean_artist("Artist - Topic"), "Artist");
        assert_eq!(clean_artist("A, B & C"), "A");
        assert_eq!(clean_artist("A feat. B"), "A");
    }
}
