//! Whether an add-on's row is the very recording a queued song names.
//!
//! Strict on purpose: the row plays from the first note in place of the listener's song.
//! The titles' core words must agree, with the same version marks (a live take or a remix
//! is another recording); the credited artists must overlap; and the lengths must agree.

use std::collections::BTreeSet;

use crate::models::Track;

/// What is known of the queued song.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    pub title: String,
    pub artist: String,
    pub duration_secs: Option<u32>,
    pub album: Option<String>,
}

const VERSION_WORDS: &[&str] = &[
    "remix",
    "remixes",
    "rmx",
    "refix",
    "flip",
    "bootleg",
    "mashup",
    "medley",
    "live",
    "concert",
    "unplugged",
    "acoustic",
    "instrumental",
    "karaoke",
    "vocals",
    "vocal",
    "acapella",
    "acappella",
    "backing",
    "stems",
    "stem",
    "cover",
    "demo",
    "reprise",
    "remake",
    "rework",
    "extended",
    "edit",
    "version",
    "mix",
    "dub",
    "vip",
    "session",
    "sessions",
    "sped",
    "slowed",
    "reverb",
    "nightcore",
    "lofi",
    "orchestral",
    "symphonic",
    "part",
    "pt",
    "chapter",
];
/// Notes that name the usual recording, not another one.
const NEUTRAL_SEGMENTS: &[&str] = &[
    "albumversion",
    "originalversion",
    "originalmix",
    "singleversion",
    "radioversion",
    "radioedit",
    "stereoversion",
    "monoversion",
    "studioversion",
    "fullversion",
    "standardversion",
    "explicitversion",
    "deluxeversion",
    "originaltrack",
];
const NO_VOCAL_TAKES: &[&str] = &[
    "instrumental",
    "karaoke",
    "acapella",
    "acappella",
    "backing",
    "stems",
    "stem",
];
const TRAILING_TAKES: &[&str] = &[
    "instrumental",
    "karaoke",
    "acapella",
    "acappella",
    "remix",
    "rmx",
    "nightcore",
];
const TRAILING_NOISE: &[&str] = &[
    "song",
    "songs",
    "video",
    "audio",
    "lyrics",
    "lyric",
    "lyrical",
    "official",
    "full",
    "hd",
    "hq",
    "4k",
    "mp3",
    "ost",
    "soundtrack",
];
const NOISE_WORDS: &[&str] = &[
    "official",
    "video",
    "audio",
    "lyrics",
    "lyric",
    "visualizer",
    "song",
    "full",
    "music",
    "the",
    "and",
    "from",
    "remaster",
    "remastered",
    "explicit",
    "clean",
    "bonus",
    "track",
    "deluxe",
    "original",
    "album",
    "single",
    "hd",
    "hq",
];
const LANGUAGE_MARKS: &[&str] = &[
    "english",
    "korean",
    "japanese",
    "chinese",
    "mandarin",
    "cantonese",
    "hindi",
    "tamil",
    "telugu",
    "punjabi",
    "bengali",
    "marathi",
    "malayalam",
    "kannada",
    "gujarati",
    "spanish",
    "french",
    "german",
    "italian",
    "portuguese",
    "arabic",
    "turkish",
    "russian",
    "thai",
    "vietnamese",
    "indonesian",
];
const ALBUM_NOISE_WORDS: &[&str] = &[
    "album",
    "deluxe",
    "edition",
    "expanded",
    "remaster",
    "remastered",
    "version",
    "explicit",
    "clean",
    "bonus",
    "anniversary",
];

/// Rows further apart in length than this are another recording.
pub const DURATION_LIMIT_SECS: u32 = 30;
const DURATION_TIGHT_SECS: u32 = 3;

/// Lower case, `&` as "and", Latin accents dropped, CJK brackets made round.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            '&' => out.push_str(" and "),
            '「' | '『' | '【' | '〈' | '《' | '〔' | '［' | '｛' => out.push('('),
            '」' | '』' | '】' | '〉' | '》' | '〕' | '］' | '｝' => out.push(')'),
            _ => out.push(fold(c)),
        }
    }
    out
}

/// A Latin letter without its accent.
fn fold(c: char) -> char {
    const FROM: &str = "àáâãäåāăąçćčďèéêëēėęěìíîïīįıñńňòóôõöøōőùúûüūůűųýÿźżžśšşřţťğłß";
    const TO: &str = "aaaaaaaaacccdeeeeeeeeiiiiiiinnnoooooooouuuuuuuuyyzzzsssrttglß";
    FROM.chars()
        .position(|f| f == c)
        .and_then(|i| TO.chars().nth(i))
        .unwrap_or(c)
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TitleParts {
    pub words: Vec<String>,
    pub core: String,
    pub versions: BTreeSet<String>,
}

fn classify(segment: &str, versions: &mut BTreeSet<String>) {
    let ws = words(segment);
    if ws.is_empty() || NEUTRAL_SEGMENTS.contains(&ws.concat().as_str()) {
        return;
    }
    for w in ws {
        if VERSION_WORDS.contains(&w.as_str()) {
            versions.insert(w);
        }
    }
}

fn is_artist_name(text: &str, artist: &str) -> bool {
    if artist.trim().is_empty() {
        return false;
    }
    let credited: BTreeSet<String> = words(&normalize(artist)).into_iter().collect();
    let ws = words(text);
    !ws.is_empty() && ws.iter().all(|w| credited.contains(w))
}

/// Cuts "feat. …", "ft. …", "featuring …" and "with …" off the end.
fn without_featuring(text: &str) -> &str {
    let mut cut = text.len();
    for marker in ["feat", "ft", "featuring", "with"] {
        let mut from = 0;
        while let Some(i) = text[from..].find(marker) {
            let at = from + i;
            let before = text[..at].chars().next_back();
            let after = text[at + marker.len()..].chars().next();
            let starts = before.is_none_or(|c| !c.is_alphanumeric());
            let ends = after.is_none_or(|c| !c.is_alphanumeric());
            if starts && ends && at > 0 {
                cut = cut.min(at);
                break;
            }
            from = at + marker.len();
        }
    }
    &text[..cut]
}

pub(crate) fn parse_title(raw: &str, artist: &str) -> TitleParts {
    let mut versions = BTreeSet::new();
    let text = normalize(raw);
    // Bracketed notes: "(Live)", "[Remastered 2011]".
    let mut plain = String::with_capacity(text.len());
    let mut note = String::new();
    let mut depth = 0u32;
    for c in text.chars() {
        match c {
            '(' | '[' => {
                depth += 1;
                if depth == 1 {
                    note.clear();
                }
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    classify(&note, &mut versions);
                    plain.push(' ');
                }
            }
            _ if depth > 0 => note.push(c),
            _ => plain.push(c),
        }
    }
    if depth > 0 {
        classify(&note, &mut versions);
    }
    // " - Live at Wembley", or "Artist - Title".
    let mut text = plain;
    for dash in [" - ", " – ", " — ", " | "] {
        if let Some((head, tail)) = text.split_once(dash) {
            let (keep, note) = if is_artist_name(head, artist) {
                (tail.to_owned(), head.to_owned())
            } else {
                (head.to_owned(), tail.to_owned())
            };
            classify(&note, &mut versions);
            text = keep;
        }
    }
    let text = without_featuring(&text);
    let mut ws: Vec<String> = words(text).into_iter().filter(|w| w != "and").collect();
    while ws.len() > 1 {
        let last = ws.last().map(String::as_str).unwrap_or_default();
        if TRAILING_NOISE.contains(&last) {
            ws.pop();
        } else if TRAILING_TAKES.contains(&last) {
            versions.insert(last.to_owned());
            ws.pop();
        } else {
            break;
        }
    }
    TitleParts {
        core: ws.concat(),
        words: ws,
        versions,
    }
}

/// The title as searched for: its core words and version marks.
pub fn searchable_title(title: &str, artist: &str) -> String {
    let parts = parse_title(title, artist);
    parts
        .words
        .iter()
        .cloned()
        .chain(parts.versions.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Each credited artist's words: "A, B & C feat. D" gives four names.
pub(crate) fn artist_names(value: &str) -> Vec<Vec<String>> {
    let text = normalize(value);
    let mut names: Vec<Vec<String>> = Vec::new();
    let mut add = |name: &str| {
        let ws: Vec<String> = words(name)
            .into_iter()
            .filter(|w| w.chars().count() > 1)
            .collect();
        if !ws.is_empty() && !names.contains(&ws) {
            names.push(ws);
        }
    };
    // The whole credit counts too, for names that hold "and", such as "Simon & Garfunkel".
    add(&text);
    let mut rest = text
        .replace(" and ", ",")
        .replace(" x ", ",")
        .replace(" with ", ",");
    for marker in ["feat.", "feat ", "ft.", "ft ", "featuring "] {
        rest = rest.replace(marker, ",");
    }
    for part in rest.split([',', '/', ';', '+', '、']) {
        add(part);
    }
    names
}

fn runs_into(outer: &[String], inner: &[String]) -> bool {
    !inner.is_empty()
        && inner.len() <= outer.len()
        && outer.windows(inner.len()).any(|w| w == inner)
}

/// Whether the two credits name at least one artist in common.
pub fn shares_artist(wanted: &str, got: &str) -> bool {
    let want = artist_names(wanted);
    let have = artist_names(got);
    want.iter()
        .any(|w| have.iter().any(|h| runs_into(w, h) || runs_into(h, w)))
}

/// The lead artist, for searching.
pub fn primary_artist(artist: &str) -> String {
    artist_names(artist)
        .get(1)
        .or(artist_names(artist).first())
        .map(|w| w.join(" "))
        .unwrap_or_default()
}

/// Searches to try in turn: the title with the lead artist, then the title alone.
pub fn queries(target: &Target) -> Vec<String> {
    let title = searchable_title(&target.title, &target.artist);
    if title.is_empty() {
        return Vec::new();
    }
    let artist = primary_artist(&target.artist);
    let mut out = if artist.is_empty() {
        vec![title.clone()]
    } else {
        vec![format!("{title} {artist}"), title.clone()]
    };
    out.dedup();
    out
}

pub fn within_secs(row: &Track, target: &Target, secs: u32) -> bool {
    match (target.duration_secs, row.duration_secs()) {
        (Some(a), Some(b)) => a.abs_diff(b) <= secs,
        _ => false,
    }
}

fn language_marks(title: &str, album: Option<&str>) -> BTreeSet<String> {
    words(&normalize(&format!("{title} {}", album.unwrap_or(""))))
        .into_iter()
        .filter(|w| LANGUAGE_MARKS.contains(&w.as_str()))
        .collect()
}

fn album_key(album: Option<&str>) -> Option<String> {
    let parts = parse_title(album?, "");
    let key: String = parts
        .words
        .iter()
        .filter(|w| !ALBUM_NOISE_WORDS.contains(&w.as_str()))
        .cloned()
        .collect();
    (!key.is_empty()).then_some(key)
}

pub fn same_album(wanted: Option<&str>, got: Option<&str>) -> bool {
    album_key(wanted).is_some_and(|w| Some(w) == album_key(got))
}

/// How sure Melo is that `row` is the target's recording, or `None` when it isn't.
pub fn score(row: &Track, target: &Target) -> Option<i32> {
    let wanted = parse_title(&target.title, &target.artist);
    let got = parse_title(&row.title, &row.artist);
    if wanted.core.is_empty() || got.core.is_empty() {
        return None;
    }
    let title_match = wanted.core == got.core
        || (wanted.core.chars().count() > 3
            && got.core.chars().count() > 3
            && (wanted.core.contains(&got.core) || got.core.contains(&wanted.core)));
    if !title_match {
        return None;
    }
    // An instrumental album makes its rows instrumental takes.
    let album_versions = if row.album.trim().is_empty() {
        BTreeSet::new()
    } else {
        parse_title(&row.album, "").versions
    };
    let mut versions = got.versions.clone();
    versions.extend(
        album_versions
            .iter()
            .filter(|v| NO_VOCAL_TAKES.contains(&v.as_str()) || wanted.versions.contains(*v))
            .cloned(),
    );
    if wanted.versions != versions {
        return None;
    }
    if language_marks(&target.title, target.album.as_deref())
        != language_marks(&row.title, Some(&row.album))
    {
        return None;
    }
    let artist = if target.artist.trim().is_empty() || row.artist.trim().is_empty() {
        0
    } else if !shares_artist(&target.artist, &row.artist) {
        return None;
    } else if artist_names(&target.artist) == artist_names(&row.artist) {
        25
    } else {
        10
    };
    let duration = match (target.duration_secs, row.duration_secs()) {
        (Some(a), Some(b)) if a.abs_diff(b) > DURATION_LIMIT_SECS => return None,
        (Some(a), Some(b)) if a.abs_diff(b) <= DURATION_TIGHT_SECS => 40,
        (Some(_), Some(_)) => 15,
        _ => 0,
    };
    let album = if same_album(target.album.as_deref(), Some(&row.album)) {
        35
    } else {
        0
    };
    let noisy = got
        .words
        .iter()
        .filter(|w| NOISE_WORDS.contains(&w.as_str()))
        .count() as i32;
    Some(100 + artist + duration + album - noisy)
}

/// Rows that match at all, best first.
pub fn ranked<'a>(rows: &'a [Track], target: &Target) -> Vec<&'a Track> {
    let mut scored: Vec<(&Track, i32)> = rows
        .iter()
        .filter_map(|r| score(r, target).map(|s| (r, s)))
        .collect();
    scored.sort_by_key(|s| std::cmp::Reverse(s.1));
    scored.into_iter().map(|(r, _)| r).collect()
}
