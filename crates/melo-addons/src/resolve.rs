//! Finding a queued song in the listener's add-ons ("Direct Source Stream").

use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::client::{Client, Fetch, Tier};
use crate::matcher::{self, Target};
use crate::models::{Format, Stream, Track, Transport};
use crate::{Addon, Error};

/// Rows read per search: enough to hold the right recording among its covers.
const MATCH_CANDIDATES: usize = 15;
/// Rows opened per add-on before giving up on it for a song.
const STREAM_ATTEMPTS: usize = 3;
/// Rows this close to the song's length are the same recording; quality picks among them.
const SAME_RUNTIME_SECS: u32 = 2;
/// A lossless request still takes a row within this much of the song's length.
const SAME_RECORDING_SECS: u32 = 3;
/// The least a whole file can hold per second, below which it's a preview or cut short.
const LOSSLESS_FLOOR_KBPS: u64 = 200;
const LOSSY_FLOOR_KBPS: u64 = 64;

/// Reads a file's size from its address, to refuse previews.
pub type SizeOf = Arc<dyn Fn(&str) -> Option<u64> + Send + Sync>;

/// A playable answer.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub addon_id: String,
    pub addon_name: String,
    pub track_id: String,
    pub stream: Stream,
    /// The length of the row the address came from.
    pub duration_secs: Option<u32>,
    pub format: Format,
}

/// An add-on and its client.
pub struct Source<F: Fetch> {
    pub addon: Addon,
    pub client: Arc<Client<F>>,
}

impl<F: Fetch> Clone for Source<F> {
    fn clone(&self) -> Self {
        Self {
            addon: self.addon.clone(),
            client: self.client.clone(),
        }
    }
}

/// What the resolver needs beyond the add-ons themselves.
pub struct Ask<'a> {
    pub target: &'a Target,
    /// How far a copy's length may differ from the song's, in seconds (1 to 15).
    pub tolerance_secs: u32,
    pub tier: Tier,
    /// Only a plain file, as a download keeps.
    pub file_only: bool,
}

/// The add-on copy of the song, or `None` when no add-on holds that very recording or
/// none answers by `deadline`. Add-ons are asked side by side; the first acceptable answer
/// wins, with answers that arrive together ordered by quality, then by the listener's order.
/// `size` reads a file's length, to refuse previews.
pub fn find<F: Fetch + 'static>(
    sources: &[Source<F>],
    ask: &Ask<'_>,
    deadline: Duration,
    size: SizeOf,
) -> Option<Resolved> {
    if ask.target.title.trim().is_empty() || sources.is_empty() {
        return None;
    }
    let (tx, rx) = mpsc::channel::<(usize, Option<Resolved>)>();
    for (rank, source) in sources.iter().enumerate() {
        let source = source.clone();
        let target = ask.target.clone();
        let (tolerance, tier) = (ask.tolerance_secs, ask.tier);
        let tx = tx.clone();
        let size = size.clone();
        let spawned = std::thread::Builder::new()
            .name("melo-addon".into())
            .spawn(move || {
                let found = match_and_stream(&source, &target, tolerance, tier, size.as_ref());
                let _ = tx.send((rank, found));
            });
        // A thread that couldn't start drops its sender; the wait below ends without it.
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "could not ask an add-on");
        }
    }
    drop(tx);
    let until = Instant::now() + deadline;
    let mut best: Option<(usize, Resolved)> = None;
    let mut pending = sources.len();
    while pending > 0 {
        let left = until.checked_duration_since(Instant::now())?;
        let Ok((rank, found)) = rx.recv_timeout(left) else {
            break;
        };
        pending -= 1;
        let mut batch = vec![(rank, found)];
        while let Ok(more) = rx.try_recv() {
            pending -= 1;
            batch.push(more);
        }
        for (rank, found) in batch {
            let Some(found) = found else { continue };
            let wins = match &best {
                None => true,
                Some((held_rank, held)) => {
                    found.format.beats(&held.format)
                        || (!held.format.beats(&found.format) && rank < *held_rank)
                }
            };
            if wins {
                best = Some((rank, found));
            }
        }
        // A download is kept, so it waits for a lossless copy while others may hold one.
        if best
            .as_ref()
            .is_some_and(|(_, b)| !ask.file_only || b.format.lossless == Some(true))
        {
            break;
        }
    }
    best.map(|(_, r)| r)
}

fn match_and_stream<F: Fetch>(
    source: &Source<F>,
    target: &Target,
    tolerance: u32,
    tier: Tier,
    size: &(dyn Fn(&str) -> Option<u64> + Send + Sync),
) -> Option<Resolved> {
    for query in matcher::queries(target) {
        let rows = match source
            .client
            .search(&query, tier, &target.title, &target.artist)
        {
            Ok(rows) => rows,
            Err(_) => return None,
        };
        let rows: Vec<Track> = rows.into_iter().take(MATCH_CANDIDATES).collect();
        let mut matches: Vec<&Track> = matcher::ranked(&rows, target);
        if !target.artist.trim().is_empty() {
            matches.retain(|r| matcher::shares_artist(&target.artist, &r.artist));
        }
        if target.duration_secs.is_some() {
            matches.retain(|r| matcher::within_secs(r, target, tolerance));
        }
        if matches.is_empty() {
            continue;
        }
        let same_length = tolerance.max(SAME_RECORDING_SECS);
        let mut settle: Option<Resolved> = None;
        for row in preferred(&matches, target, same_length)
            .into_iter()
            .take(STREAM_ATTEMPTS)
        {
            let Some(found) = open(source, row, Some(target), tolerance, tier, size) else {
                continue;
            };
            if found.format.lossless != Some(false) {
                return Some(found);
            }
            if settle
                .as_ref()
                .is_none_or(|s| found.format.beats(&s.format))
            {
                settle = Some(found);
            }
        }
        return settle;
    }
    None
}

/// Hi-res ahead of CD quality ahead of lossy, among rows that are the same recording as
/// far as anything shows: the song's own album, then a length within a couple of seconds.
fn preferred<'a>(matches: &[&'a Track], target: &Target, same_length: u32) -> Vec<&'a Track> {
    let near: Vec<&Track> = matches
        .iter()
        .copied()
        .filter(|r| matcher::within_secs(r, target, same_length))
        .collect();
    let pool: Vec<&Track> = if near.is_empty() {
        matches.to_vec()
    } else {
        near
    }
    .into_iter()
    .filter(|r| !r.is_atmos())
    .collect();
    let of_album: Vec<&Track> = pool
        .iter()
        .copied()
        .filter(|r| matcher::same_album(target.album.as_deref(), Some(&r.album)))
        .collect();
    let pool = if of_album.is_empty() { pool } else { of_album };
    let same_runtime: Vec<&Track> = pool
        .iter()
        .copied()
        .filter(|r| matcher::within_secs(r, target, SAME_RUNTIME_SECS))
        .collect();
    let mut out = if same_runtime.is_empty() {
        pool
    } else {
        same_runtime
    };
    out.sort_by_key(|r| {
        std::cmp::Reverse(if r.is_hi_res() {
            2
        } else {
            u8::from(r.is_lossless())
        })
    });
    out
}

/// Opens one row, refusing protected streams, files too small to hold the song, and
/// anything but a plain file.
pub fn open<F: Fetch>(
    source: &Source<F>,
    row: &Track,
    target: Option<&Target>,
    tolerance: u32,
    tier: Tier,
    size: &(dyn Fn(&str) -> Option<u64> + Send + Sync),
) -> Option<Resolved> {
    let stream = match source.client.stream(&row.id, tier) {
        Ok(s) if !s.url.trim().is_empty() && s.error.as_deref().is_none_or(str::is_empty) => s,
        Ok(_) | Err(Error::NotFound) | Err(Error::Unavailable(_)) => {
            let url = row.stream_url.clone().filter(|u| !u.trim().is_empty())?;
            Stream {
                url,
                format: row.format.clone(),
                audio_quality: row.audio_quality.clone(),
                ..Stream::default()
            }
        }
        Err(_) => return None,
    };
    let addon = &source.addon.name;
    if stream.is_encrypted() {
        tracing::warn!(%addon, "add-on offered protected audio; refused");
        return None;
    }
    if !(stream.url.starts_with("https://") || stream.url.starts_with("http://")) {
        return None;
    }
    let transport = stream.transport();
    // Melo plays plain files; HLS and DASH are left to the next source.
    if transport != Transport::File {
        tracing::info!(%addon, ?transport, "add-on offered a playlist, which Melo can't play yet");
        return None;
    }
    let format = stream.format_info();
    let expected = target.and_then(|t| t.duration_secs).or(row.duration_secs());
    if let Some(expected) = expected
        && let Some(bytes) = size(&stream.url)
    {
        let floor = if format.lossless == Some(true) {
            LOSSLESS_FLOOR_KBPS
        } else {
            LOSSY_FLOOR_KBPS
        };
        let secs = u64::from(expected.saturating_sub(tolerance));
        if bytes < secs * floor * 1000 / 8 {
            tracing::warn!(%addon, bytes, expected, "add-on served too little audio (a preview?)");
            return None;
        }
    }
    Some(Resolved {
        addon_id: source.addon.id.clone(),
        addon_name: source.addon.name.clone(),
        track_id: row.id.clone(),
        duration_secs: row.duration_secs(),
        format,
        stream,
    })
}
