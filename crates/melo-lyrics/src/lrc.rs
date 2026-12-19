//! Reads LRC lyrics: `[mm:ss.xx]` line times, several per line if a line repeats, an
//! `[offset:±ms]` tag, and the enhanced `<mm:ss.xx>` word times some sources add.

use melo_models::{LyricLine, LyricWord};

/// Parses LRC text into lines in time order. Lines without a time are skipped; an empty
/// result means the text had no timings.
pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut offset_ms: i64 = 0;
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some(tag) = rest.strip_prefix('[') {
            let Some(end) = tag.find(']') else { break };
            let inner = &tag[..end];
            if let Some(ms) = parse_time(inner) {
                times.push(ms);
            } else if let Some(value) = inner.strip_prefix("offset:") {
                // A positive offset makes lyrics come sooner.
                offset_ms = value.trim().parse().unwrap_or(0);
            }
            rest = tag[end + 1..].trim_start();
        }
        if times.is_empty() {
            continue;
        }
        let (text, words) = parse_words(rest);
        for &t in &times {
            let shift = |ms: u64| (ms as i64 - offset_ms).max(0) as u64;
            lines.push(LyricLine {
                start_ms: shift(t),
                text: text.clone(),
                words: words
                    .iter()
                    .map(|w| LyricWord {
                        start_ms: shift(w.start_ms),
                        text: w.text.clone(),
                    })
                    .collect(),
            });
        }
    }
    lines.sort_by_key(|l| l.start_ms);
    lines
}

/// `mm:ss`, `mm:ss.xx` or `mm:ss.xxx` (also with `:` before the fraction) in milliseconds.
fn parse_time(s: &str) -> Option<u64> {
    let (min, rest) = s.split_once(':')?;
    let min: u64 = min.trim().parse().ok()?;
    let (sec, frac) = match rest.find(['.', ':']) {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    let sec: u64 = sec.trim().parse().ok()?;
    if sec >= 60 {
        return None;
    }
    let frac_ms = match frac.len() {
        0 => 0,
        1 => frac.parse::<u64>().ok()? * 100,
        2 => frac.parse::<u64>().ok()? * 10,
        _ => frac.get(..3)?.parse::<u64>().ok()?,
    };
    Some(min * 60_000 + sec * 1000 + frac_ms)
}

/// Splits `<00:01.00>Hello <00:01.50>world` into plain text and word times.
fn parse_words(s: &str) -> (String, Vec<LyricWord>) {
    if !s.contains('<') {
        return (s.trim().to_string(), Vec::new());
    }
    let mut words: Vec<LyricWord> = Vec::new();
    let mut plain = String::new();
    let mut rest = s;
    let mut current: Option<u64> = None;
    loop {
        let next_tag = rest.find('<');
        let (before, after) = match next_tag {
            Some(i) => (&rest[..i], Some(&rest[i..])),
            None => (rest, None),
        };
        if !before.is_empty() {
            plain.push_str(before);
            if let Some(start_ms) = current.take() {
                words.push(LyricWord {
                    start_ms,
                    text: before.to_string(),
                });
            } else if let Some(last) = words.last_mut() {
                last.text.push_str(before);
            }
        }
        let Some(after) = after else { break };
        let Some(end) = after.find('>') else {
            plain.push_str(after);
            break;
        };
        match parse_time(&after[1..end]) {
            Some(ms) => current = Some(ms),
            None => plain.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    let plain = plain.trim().to_string();
    if words.is_empty() {
        return (plain, words);
    }
    (plain, words)
}

/// Writes lyrics as LRC when they have timings, else as plain words. `None` for a song with
/// no words.
pub fn to_lrc(lyrics: &melo_models::Lyrics) -> Option<String> {
    if lyrics.instrumental {
        return None;
    }
    if !lyrics.synced.is_empty() {
        let mut out = String::new();
        for line in &lyrics.synced {
            let ms = line.start_ms;
            out.push_str(&format!(
                "[{:02}:{:02}.{:02}]{}\n",
                ms / 60_000,
                ms / 1000 % 60,
                ms % 1000 / 10,
                line.text
            ));
        }
        return Some(out);
    }
    lyrics
        .plain
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_times_in_each_form() {
        assert_eq!(parse_time("01:02.34"), Some(62_340));
        assert_eq!(parse_time("01:02.345"), Some(62_345));
        assert_eq!(parse_time("01:02"), Some(62_000));
        assert_eq!(parse_time("1:02:5"), Some(62_500));
        assert_eq!(parse_time("ar:Someone"), None);
        assert_eq!(parse_time("00:75.00"), None);
    }

    #[test]
    fn parses_lines_in_time_order_with_repeats() {
        let lines = parse_lrc(
            "[ar:Artist]\n[ti:Song]\n[00:12.00]First\n[00:05.50][00:20.00]Chorus\n\n[00:30.00]\n",
        );
        let got: Vec<_> = lines
            .iter()
            .map(|l| (l.start_ms, l.text.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                (5_500, "Chorus"),
                (12_000, "First"),
                (20_000, "Chorus"),
                (30_000, "")
            ]
        );
    }

    #[test]
    fn applies_the_offset_tag() {
        let lines = parse_lrc("[offset:+500]\n[00:01.00]a\n[00:00.20]b");
        assert_eq!(lines[0].start_ms, 0);
        assert_eq!(lines[1].start_ms, 500);
    }

    #[test]
    fn reads_word_times() {
        let lines = parse_lrc("[00:01.00]<00:01.00>Hello <00:01.50>big <00:02.00>world");
        assert_eq!(lines[0].text, "Hello big world");
        let words: Vec<_> = lines[0]
            .words
            .iter()
            .map(|w| (w.start_ms, w.text.as_str()))
            .collect();
        assert_eq!(
            words,
            vec![(1_000, "Hello "), (1_500, "big "), (2_000, "world")]
        );
    }

    #[test]
    fn plain_text_has_no_lines() {
        assert!(parse_lrc("Just some words\nwith no times").is_empty());
    }

    #[test]
    fn timed_lyrics_write_back_as_lrc() {
        let lyrics = melo_models::Lyrics {
            source: melo_models::LyricsSource::Lrclib,
            synced: parse_lrc("[00:01.50]Hello\n[01:02.03]Again"),
            plain: None,
            instrumental: false,
            credit: None,
        };
        let text = to_lrc(&lyrics).unwrap();
        assert_eq!(text, "[00:01.50]Hello\n[01:02.03]Again\n");
        assert_eq!(parse_lrc(&text), lyrics.synced);
    }
}
