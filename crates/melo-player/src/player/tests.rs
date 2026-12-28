//! Player tests run a real engine against WAV files, with a thread standing in for the device.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;

const RATE: u32 = 48_000;
/// Each test track lasts this many frames (a quarter of a second).
const FRAMES: u64 = 12_000;

fn write_track(dir: &Path, id: i64) -> Track {
    write_long_track(dir, id, FRAMES)
}

fn write_long_track(dir: &Path, id: i64, frames: u64) -> Track {
    let path = dir.join(format!("{id}.wav"));
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(&path, spec).unwrap();
    for i in 0..frames {
        let s = ((i as f32) * 0.05).sin() * 0.25;
        w.write_sample(s).unwrap();
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    track(id, &path)
}

fn track(id: i64, path: &Path) -> Track {
    Track {
        id,
        path: path.display().to_string(),
        title: format!("Track {id}"),
        artist: "Tester".into(),
        album: None,
        album_id: None,
        album_artist: None,
        track_no: None,
        disc_no: None,
        year: None,
        duration_ms: FRAMES * 1_000 / u64::from(RATE),
        art: None,
        gain_db: None,
        ..Default::default()
    }
}

struct Rig {
    player: Player,
    events: Arc<Mutex<Vec<PlayerEvent>>>,
    frames: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    device: Option<std::thread::JoinHandle<()>>,
}

impl Rig {
    fn new() -> Self {
        let events: Arc<Mutex<Vec<PlayerEvent>>> = Arc::default();
        let sink = events.clone();
        let (player, mut renderer) =
            Player::new_manual(RATE, move |e| sink.lock().unwrap().push(e));
        let frames = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let device = {
            let frames = frames.clone();
            let stop = stop.clone();
            std::thread::spawn(move || {
                const BLOCK: u64 = 256;
                let mut block = vec![0.0f32; BLOCK as usize * 2];
                let start = Instant::now();
                let mut blocks = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    let n = renderer.render_waiting(&mut block, 2, Duration::from_millis(5));
                    frames.fetch_add(n as u64, Ordering::Relaxed);
                    // Keep to real time, as a device does; the engine reports what it hears
                    // by looking every 50 ms. Pace by the clock rather than a fixed sleep,
                    // which some systems stretch to several times its length.
                    blocks += 1;
                    let due =
                        start + Duration::from_micros(blocks * BLOCK * 1_000_000 / u64::from(RATE));
                    if let Some(wait) = due.checked_duration_since(Instant::now()) {
                        std::thread::sleep(wait);
                    }
                }
            })
        };
        Self {
            player,
            events,
            frames,
            stop,
            device: Some(device),
        }
    }

    /// Waits until the player's state matches, or fails after a few seconds.
    fn wait_until(&self, what: &str, test: impl Fn(&PlayerState) -> bool) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if test(&self.player.state()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("timed out waiting until {what}: {:?}", self.player.state());
    }

    /// Frames the device has played. The count is added after each block, so give the device
    /// a moment to finish the one it is on.
    fn frames_played(&self) -> u64 {
        std::thread::sleep(Duration::from_millis(30));
        self.frames.load(Ordering::Relaxed)
    }

    /// The tracks the player said it started, in order.
    fn started(&self) -> Vec<i64> {
        let mut out: Vec<i64> = Vec::new();
        let mut last_key = None;
        for event in self.events.lock().unwrap().iter() {
            if let PlayerEvent::State(s) = event
                && s.status == PlaybackStatus::Playing
                && let Some(t) = &s.track
            {
                let key = (t.id, s.queue_index, s.position_ms == 0);
                if last_key.map(|(id, i, _)| (id, i)) != Some((key.0, key.1)) {
                    out.push(t.id);
                }
                last_key = Some(key);
            }
        }
        out
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(d) = self.device.take() {
            let _ = d.join();
        }
    }
}

fn album(dir: &Path, ids: impl IntoIterator<Item = i64>) -> Vec<Track> {
    ids.into_iter().map(|id| write_track(dir, id)).collect()
}

#[test]
fn an_album_plays_through_without_gaps_and_stops() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.play_tracks(album(dir.path(), 1..=3), 0);
    rig.wait_until("the album has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    assert_eq!(rig.started(), [1, 2, 3]);
    assert_eq!(rig.frames_played(), FRAMES * 3);
    let heard: Vec<_> = rig.player.history().iter().map(|t| t.id).collect();
    assert_eq!(heard, [3, 2, 1]);
    assert_eq!(rig.player.state().queue_index, Some(2));
}

#[test]
fn a_track_that_cannot_be_opened_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let mut tracks = album(dir.path(), [1, 3]);
    tracks.insert(1, track(2, &dir.path().join("missing.flac")));
    rig.player.play_tracks(tracks, 0);
    rig.wait_until("the queue has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    assert_eq!(rig.started(), [1, 3]);
    assert_eq!(rig.frames_played(), FRAMES * 2);
    assert!(rig.player.state().error.unwrap().contains("Track 2"));
}

#[test]
fn a_missing_first_track_moves_straight_on() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let mut tracks = album(dir.path(), [2]);
    tracks.insert(0, track(1, &dir.path().join("missing.mp3")));
    rig.player.play_tracks(tracks, 0);
    rig.wait_until("track 2 has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    assert_eq!(rig.frames_played(), FRAMES);
    let heard: Vec<_> = rig.player.history().iter().map(|t| t.id).collect();
    assert_eq!(heard, [2]);
}

#[test]
fn repeat_one_plays_the_track_again() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.set_repeat(Repeat::One);
    rig.player.play_tracks(album(dir.path(), 1..=2), 0);
    let start = Instant::now();
    while rig.frames.load(Ordering::Relaxed) < FRAMES * 3 {
        assert!(start.elapsed() < Duration::from_secs(5), "playback stalled");
        std::thread::sleep(Duration::from_millis(10));
    }
    let state = rig.player.state();
    assert_eq!(state.track.unwrap().id, 1);
    assert_eq!(state.status, PlaybackStatus::Playing);
    rig.player.stop();
    assert!(rig.player.history().iter().all(|t| t.id == 1));
}

#[test]
fn repeat_all_goes_back_to_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.set_repeat(Repeat::All);
    rig.player.play_tracks(album(dir.path(), 1..=2), 0);
    rig.wait_until("the queue has come round again", |_| {
        rig.frames.load(Ordering::Relaxed) >= FRAMES * 5
    });
    rig.player.stop();
    let heard: Vec<_> = rig.player.history().iter().rev().map(|t| t.id).collect();
    assert_eq!(&heard[..4], [1, 2, 1, 2]);
}

#[test]
fn next_previous_and_pause() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.play_tracks(album(dir.path(), 1..=3), 0);
    rig.player.pause();
    assert_eq!(rig.player.state().status, PlaybackStatus::Paused);
    rig.player.next();
    let state = rig.player.state();
    assert_eq!(state.track.unwrap().id, 2);
    assert_eq!(
        state.status,
        PlaybackStatus::Paused,
        "next keeps a paused player paused"
    );
    rig.player.previous();
    assert_eq!(rig.player.state().track.unwrap().id, 1);
    rig.player.jump(2);
    assert_eq!(rig.player.state().status, PlaybackStatus::Playing);
    rig.wait_until("the last track has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    let heard: Vec<_> = rig.player.history().iter().map(|t| t.id).collect();
    assert_eq!(heard[0], 3);
}

#[test]
fn removing_the_current_track_plays_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.play_tracks(album(dir.path(), 1..=3), 0);
    rig.player.pause();
    rig.player.remove(0);
    let state = rig.player.state();
    assert_eq!(state.track.unwrap().id, 2);
    assert_eq!(state.queue_len, 2);
    assert_eq!(rig.player.queue().tracks.len(), 2);
}

#[test]
fn tracks_queued_after_the_last_one_still_play() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let tracks = album(dir.path(), 1..=2);
    rig.player.play_tracks(vec![tracks[0].clone()], 0);
    rig.player.enqueue(vec![tracks[1].clone()]);
    rig.wait_until("both have played", |s| s.status == PlaybackStatus::Stopped);
    assert_eq!(rig.frames_played(), FRAMES * 2);
    let heard: Vec<_> = rig.player.history().iter().map(|t| t.id).collect();
    assert_eq!(heard, [2, 1]);
}

/// Stands in for YouTube: a track with a video id and no file is written a moment after it
/// is asked for, except id 2, which fails.
struct FakeFetcher {
    dir: std::path::PathBuf,
    asked: Mutex<Vec<i64>>,
}

impl Preparer for FakeFetcher {
    fn ready(&self, track: &Track) -> bool {
        !track.path.is_empty()
    }

    fn prepare(&self, track: Track, done: Box<dyn FnOnce(Prepared) + Send>) {
        self.asked.lock().unwrap().push(track.id);
        let dir = self.dir.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            if track.id == 2 {
                done(Err("not available".into()));
            } else {
                let ready = write_track(&dir, track.id);
                done(Ok(Track {
                    title: track.title,
                    ..ready
                }));
            }
        });
    }
}

fn lazy(id: i64) -> Track {
    Track {
        id,
        path: String::new(),
        title: format!("Song {id}"),
        video_id: Some(format!("video{id:06}")),
        ..Default::default()
    }
}

#[test]
fn tracks_are_fetched_before_they_play_and_failures_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let fetcher = Arc::new(FakeFetcher {
        dir: dir.path().to_path_buf(),
        asked: Mutex::default(),
    });
    rig.player.set_preparer(fetcher.clone());
    rig.player.play_tracks(vec![lazy(1), lazy(2), lazy(3)], 0);
    let state = rig.player.state();
    assert!(state.loading, "the first song is being fetched");
    assert_eq!(state.status, PlaybackStatus::Playing);
    rig.wait_until("the queue has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    assert_eq!(rig.started(), [1, 3]);
    assert_eq!(rig.frames_played(), FRAMES * 2);
    assert!(!rig.player.state().loading);
    let queue = rig.player.queue();
    assert!(
        !queue.tracks[0].path.is_empty(),
        "the fetched file replaces the stand-in"
    );
    assert_eq!(queue.tracks[0].title, "Song 1");
    let mut asked = fetcher.asked.lock().unwrap().clone();
    asked.sort_unstable();
    assert_eq!(asked, [1, 2, 3], "each song is fetched once");
}

#[test]
fn pausing_while_a_track_is_fetched_keeps_it_paused() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.set_preparer(Arc::new(FakeFetcher {
        dir: dir.path().to_path_buf(),
        asked: Mutex::default(),
    }));
    rig.player.play_tracks(vec![lazy(1)], 0);
    rig.player.pause();
    rig.wait_until("the song has been fetched", |s| !s.loading);
    let state = rig.player.state();
    assert_eq!(state.status, PlaybackStatus::Paused);
    assert_eq!(rig.frames_played(), 0);
    rig.player.play();
    rig.wait_until("the song has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    assert_eq!(rig.frames_played(), FRAMES);
}

#[test]
fn a_sleep_timer_pauses_the_music() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.set_repeat(Repeat::All);
    rig.player.play_tracks(album(dir.path(), 1..=2), 0);
    rig.player
        .set_sleep_timer(Some(SleepRequest::After(Duration::from_millis(600))));
    assert!(matches!(
        rig.player.state().sleep_timer,
        Some(SleepTimer::At { .. })
    ));
    rig.wait_until("the timer has paused the music", |s| {
        s.status == PlaybackStatus::Paused
    });
    assert_eq!(rig.player.state().sleep_timer, None);
}

#[test]
fn stop_after_this_track_stops_on_the_next() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.set_sleep_timer(Some(SleepRequest::EndOfTrack));
    rig.player.play_tracks(album(dir.path(), 1..=3), 0);
    rig.wait_until("the first track has played", |s| {
        s.status == PlaybackStatus::Stopped && s.queue_index == Some(1)
    });
    assert_eq!(rig.started(), [1]);
    assert_eq!(rig.frames_played(), FRAMES);
    assert_eq!(rig.player.state().sleep_timer, None);
}

#[test]
fn cancelling_stop_after_this_track_plays_on() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.set_sleep_timer(Some(SleepRequest::EndOfTrack));
    rig.player.play_tracks(album(dir.path(), 1..=2), 0);
    rig.player.set_sleep_timer(None);
    rig.wait_until("the album has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    assert_eq!(rig.started(), [1, 2]);
}

#[test]
fn seeking_past_the_end_moves_on_and_the_player_keeps_working() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.play_tracks(album(dir.path(), 1..=3), 0);
    rig.wait_until("track 1 plays", |s| {
        s.track.as_ref().is_some_and(|t| t.id == 1)
    });
    rig.player.seek(60_000);
    assert!(
        rig.player.state().position_ms <= FRAMES * 1_000 / u64::from(RATE),
        "the place is kept within the song"
    );
    rig.wait_until("track 2 plays", |s| {
        s.track.as_ref().is_some_and(|t| t.id == 2) && s.status == PlaybackStatus::Playing
    });
    rig.player.pause();
    assert_eq!(rig.player.state().status, PlaybackStatus::Paused);
    rig.player.jump(2);
    rig.wait_until("the last track has played", |s| {
        s.status == PlaybackStatus::Stopped
    });
    let heard: Vec<_> = rig.player.history().iter().map(|t| t.id).collect();
    assert_eq!(heard[0], 3);
}

#[test]
fn a_saved_queue_comes_back_paused_at_its_place_and_plays_from_there() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let saved = SavedQueue {
        tracks: album(dir.path(), 1..=3),
        original: vec![0, 1, 2],
        shuffle: false,
        index: Some(1),
        position_ms: 200,
    };
    assert!(rig.player.restore(saved.clone()));
    std::thread::sleep(Duration::from_millis(100));
    let state = rig.player.state();
    assert_eq!(state.status, PlaybackStatus::Paused);
    assert_eq!(state.position_ms, 200);
    assert!(!state.loading, "nothing is opened until play");
    assert_eq!(rig.player.save(), saved, "saving again changes nothing");

    let start = Instant::now();
    rig.player.play();
    rig.wait_until("the next track plays", |s| s.queue_index == Some(2));
    assert!(
        start.elapsed() < Duration::from_millis(240),
        "it played on from its place, not from the start: {:?}",
        start.elapsed()
    );
    assert!(!rig.player.restore(saved), "a queue in use is left alone");
}

#[test]
fn an_online_song_is_saved_without_its_cached_file() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let online = Track {
        video_id: Some("abc".into()),
        ..write_track(dir.path(), 1)
    };
    let own = write_track(dir.path(), 2);
    rig.player
        .load_tracks(vec![online, own.clone()], 0, 0, false);
    let saved = rig.player.save();
    assert_eq!(saved.tracks[0].path, "");
    assert_eq!(saved.tracks[1].path, own.path);
}

#[test]
fn removing_the_song_melo_opened_on_starts_the_next_at_its_beginning() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.restore(SavedQueue {
        tracks: album(dir.path(), 1..=2),
        original: vec![0, 1],
        index: Some(0),
        position_ms: 200,
        ..Default::default()
    });
    rig.player.remove(0);
    let state = rig.player.state();
    assert_eq!(state.position_ms, 0);
    assert_eq!(state.status, PlaybackStatus::Paused);
    rig.player.remove(0);
    assert_eq!(rig.player.state().status, PlaybackStatus::Stopped);
}

#[test]
fn a_file_that_is_gone_is_skipped_and_marked_until_it_is_back() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let tracks = album(dir.path(), 1..=2);
    let (gone, kept) = (tracks[0].path.clone(), dir.path().join("kept"));
    std::fs::rename(&gone, &kept).unwrap();
    rig.player.play_tracks(tracks, 0);
    rig.wait_until("the second plays", |s| {
        s.queue_index == Some(1) && s.error.is_some()
    });
    assert_eq!(
        rig.player.state().error.as_deref(),
        Some("Track 1 is no longer on this computer. Playing the next song.")
    );
    assert_eq!(rig.player.queue().missing, [0]);
    std::fs::rename(&kept, &gone).unwrap();
    rig.player.jump(0);
    rig.wait_until("the first plays", |_| rig.player.queue().missing.is_empty());
}

#[test]
fn nothing_left_to_play_is_said_so() {
    let rig = Rig::new();
    rig.player
        .play_tracks(vec![track(1, Path::new("/nowhere/1.wav"))], 0);
    rig.wait_until("it stops", |s| {
        s.status == PlaybackStatus::Stopped && s.error.is_some()
    });
    assert_eq!(
        rig.player.state().error.as_deref(),
        Some("Track 1 is no longer on this computer. There is nothing left to play.")
    );
}

/// Has no network until told otherwise.
struct Unplugged {
    fetcher: FakeFetcher,
    online: AtomicBool,
}

impl Preparer for Unplugged {
    fn ready(&self, track: &Track) -> bool {
        self.fetcher.ready(track)
    }

    fn prepare(&self, track: Track, done: Box<dyn FnOnce(Prepared) + Send>) {
        if self.online.load(Ordering::Relaxed) {
            self.fetcher.prepare(track, done);
        } else {
            std::thread::spawn(move || done(Err(PrepareError::NoNetwork)));
        }
    }
}

#[test]
fn without_a_network_the_song_stays_paused_at_its_place() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    let preparer = Arc::new(Unplugged {
        fetcher: FakeFetcher {
            dir: dir.path().to_path_buf(),
            asked: Mutex::default(),
        },
        online: AtomicBool::new(false),
    });
    rig.player.set_preparer(preparer.clone());
    rig.player.restore(SavedQueue {
        tracks: vec![lazy(1), lazy(3)],
        original: vec![0, 1],
        index: Some(0),
        position_ms: 100,
        ..Default::default()
    });
    rig.player.play();
    rig.wait_until("it pauses again", |s| {
        s.status == PlaybackStatus::Paused && s.error.is_some()
    });
    let state = rig.player.state();
    assert_eq!((state.queue_index, state.position_ms), (Some(0), 100));
    assert!(!state.loading);

    preparer.online.store(true, Ordering::Relaxed);
    rig.player.play();
    rig.wait_until("both play once the network is back", |s| {
        s.queue_index == Some(1) && s.status == PlaybackStatus::Playing
    });
}

#[test]
fn similar_songs_carry_on_after_the_queue_and_become_part_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    // Written before any of them plays, so none is read half written.
    let songs = album(dir.path(), [1, 2, 3]);
    rig.player.play_tracks(songs[..1].to_vec(), 0);
    // The one already queued is left out.
    assert_eq!(rig.player.add_similar(songs), 2);
    let queue = rig.player.queue();
    assert_eq!((queue.tracks.len(), queue.own), (3, 1));
    assert_eq!(rig.player.song_ids(), vec![1]);
    rig.wait_until("the similar song plays", |s| s.queue_index == Some(1));
    assert_eq!(rig.player.queue().own, 2);
    assert_eq!(rig.player.ending().chosen.unwrap().1.id, 1);
    rig.wait_until("it stops", |s| s.status == PlaybackStatus::Stopped);
    assert_eq!(rig.started(), vec![1, 2, 3]);
    // The queue the screen was last sent is the one that is there.
    let events = rig.events.lock().unwrap();
    let shown = events.iter().rev().find_map(|e| match e {
        PlayerEvent::Queue(q) => Some(q.own),
        _ => None,
    });
    assert_eq!(shown, Some(3));
}

#[test]
fn taking_similar_songs_out_late_still_stops_after_the_last_song() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    // Short enough for the engine to have run on into the second, long enough for that not to
    // be heard yet on a busy computer.
    let first = write_long_track(dir.path(), 1, 8 * FRAMES);
    rig.player.play_tracks(vec![first], 0);
    rig.player.add_similar(album(dir.path(), [2]));
    let start = Instant::now();
    let ran_on = || {
        let p = rig.player.lock();
        p.decoding != p.loaded
    };
    while !ran_on() {
        assert!(start.elapsed() < Duration::from_secs(5), "never ran on");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(rig.player.queue().index, Some(0));
    rig.player.drop_similar();
    rig.wait_until("it stops", |s| s.status == PlaybackStatus::Stopped);
    assert_eq!(rig.started(), vec![1]);
    assert_eq!(rig.player.queue().tracks.len(), 1);
}

#[test]
fn repeat_leaves_no_place_for_similar_songs() {
    let dir = tempfile::tempdir().unwrap();
    let rig = Rig::new();
    rig.player.play_tracks(album(dir.path(), [1]), 0);
    rig.player.add_similar(album(dir.path(), [2]));
    rig.player.set_repeat(Repeat::All);
    assert_eq!(rig.player.queue().tracks.len(), 1);
    assert_eq!(rig.player.add_similar(album(dir.path(), [3])), 0);
}
