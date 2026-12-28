//! Changes to the listener's YouTube Music account: likes and playlists. They are sent one at a
//! time, in the order they were made, off the UI thread.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use crossbeam_channel::{Sender, bounded, unbounded};
use melo_models::YouTubeSong;
use melo_youtube::{Auth, Entry, Error, Likes, Wish, YouTube};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tracing::{info, warn};

use crate::youtube::YouTubeService;

type Job = Box<dyn FnOnce(&AppHandle) + Send>;

/// How long quitting or signing out waits for changes already on their way.
pub const LAST_CHANGES: Duration = Duration::from_secs(3);

/// Managed by Tauri.
pub struct AccountChanges {
    tx: Sender<Job>,
    likes: Mutex<Likes>,
    removals: Mutex<Removals>,
}

/// Songs taken out of playlists. One waits a few seconds before it is sent, so that undoing it
/// keeps the song's place; the screen says when the wait is over.
#[derive(Default)]
struct Removals {
    held: Option<Entry>,
    /// Rows Melo leaves out, by their own ids: held, on their way, or gone.
    gone: HashSet<String>,
}

impl Removals {
    /// Starts the wait for `entry`. Gives the one that waited before, which is due now.
    fn hold(&mut self, entry: Entry) -> Option<Entry> {
        self.gone.insert(entry.set_video_id.clone());
        self.held.replace(entry)
    }

    /// Ends the wait for `entry` without sending it. False when it has gone out already.
    fn keep(&mut self, entry: &Entry) -> bool {
        if self.held.as_ref() != Some(entry) {
            return false;
        }
        self.held = None;
        self.gone.remove(&entry.set_video_id);
        true
    }

    /// Ends the wait for `entry`, or for whichever waits, to send it.
    fn due(&mut self, entry: Option<&Entry>) -> Option<Entry> {
        if entry.is_some() && self.held.as_ref() != entry {
            return None;
        }
        self.held.take()
    }
}

/// Sent as `youtube://removal` when a held removal goes out, and once it is done or failed.
#[derive(Debug, Clone, Serialize)]
struct RemovalNews {
    entry: Entry,
    state: RemovalState,
    problem: Option<Problem>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum RemovalState {
    /// Too late to undo.
    Sent,
    Done,
    /// The song is still in the playlist.
    Failed,
}

/// Why a change didn't go through, for the screen to put into words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// No network, or YouTube Music didn't answer in time.
    NoAnswer,
    /// The session has ended: sign in again.
    SignedOut,
    /// YouTube Music said no.
    Refused,
}

impl From<&Error> for Problem {
    fn from(e: &Error) -> Self {
        match e {
            Error::Network(_) | Error::Io(_) | Error::Status(500..) => Self::NoAnswer,
            Error::Status(401 | 403) => Self::SignedOut,
            _ => Self::Refused,
        }
    }
}

/// Sent as `youtube://like` once a like went through or failed.
#[derive(Debug, Clone, Serialize)]
struct LikeAnswer {
    video_id: String,
    /// What was asked for.
    wanted: bool,
    /// Whether the song is liked now. `None` when nobody could say.
    liked: Option<bool>,
    problem: Option<Problem>,
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = unbounded::<Job>();
    app.manage(AccountChanges {
        tx,
        likes: Mutex::default(),
        removals: Mutex::default(),
    });
    let worker = app.clone();
    let spawned = std::thread::Builder::new()
        .name("melo-account".into())
        .spawn(move || {
            for job in rx {
                job(&worker);
            }
        });
    if let Err(e) = spawned {
        warn!(error = %e, "Melo can't change the YouTube Music account");
    }
}

impl AccountChanges {
    /// Runs `job` after every change made before it.
    pub fn queue(&self, job: impl FnOnce(&AppHandle) + Send + 'static) {
        let _ = self.tx.send(Box::new(job));
    }

    /// Waits until everything made so far has been sent, up to `limit`.
    pub fn finish(&self, app: &AppHandle, limit: Duration) {
        self.send_removal(app, None);
        let (done, finished) = bounded(1);
        self.queue(move |_| {
            let _ = done.send(());
        });
        if finished.recv_timeout(limit).is_err() {
            warn!("gave up waiting for changes to the YouTube Music account");
        }
    }

    /// Makes a change in its turn and gives its answer. Blocks. The change is for the account
    /// signed in now; if that is another one by its turn, it isn't made.
    pub fn change<T: Send + 'static>(
        &self,
        app: &AppHandle,
        what: &'static str,
        f: impl FnOnce(&YouTube, &Auth) -> melo_youtube::Result<T> + Send + 'static,
    ) -> Result<T, Problem> {
        let auth = signed_in(app).ok_or(Problem::SignedOut)?;
        let (reply, answer) = bounded(1);
        self.queue(move |app| {
            let _ = reply.send(run(app, &auth, what, f));
        });
        answer.recv().unwrap_or(Err(Problem::NoAnswer))
    }

    /// Leaves a row out of its playlist and waits to be told to send that.
    pub fn hold_removal(&self, app: &AppHandle, entry: Entry) {
        let before = self.removals.lock().ok().and_then(|mut r| r.hold(entry));
        if let Some(before) = before {
            self.remove(app, before);
        }
    }

    /// Puts a held row back. False when its removal is on its way already.
    pub fn keep(&self, entry: &Entry) -> bool {
        self.removals.lock().is_ok_and(|mut r| r.keep(entry))
    }

    /// Sends the held removal, if `entry` (or, with `None`, any) is still held.
    pub fn send_removal(&self, app: &AppHandle, entry: Option<&Entry>) {
        let due = self.removals.lock().ok().and_then(|mut r| r.due(entry));
        if let Some(due) = due {
            self.remove(app, due);
        }
    }

    /// Takes a row out of its playlist, with no wait. News comes as `youtube://removal`.
    pub fn remove(&self, app: &AppHandle, entry: Entry) {
        if let Ok(mut r) = self.removals.lock() {
            r.gone.insert(entry.set_video_id.clone());
        }
        news(app, &entry, RemovalState::Sent, None);
        let auth = signed_in(app);
        self.queue(move |app| {
            let e = entry.clone();
            let result = match &auth {
                Some(auth) => run(app, auth, "remove from playlist", move |yt, auth| {
                    yt.remove_from_playlist(auth, &e)
                }),
                None => Err(Problem::SignedOut),
            };
            match result {
                Ok(()) => news(app, &entry, RemovalState::Done, None),
                Err(problem) => {
                    if let Ok(mut r) = app.state::<AccountChanges>().removals.lock() {
                        r.gone.remove(&entry.set_video_id);
                    }
                    news(app, &entry, RemovalState::Failed, Some(problem));
                }
            }
        });
    }

    /// Leaves out the rows that were taken out here, whether or not YouTube Music knows yet.
    pub fn without_removed(&self, songs: &mut Vec<YouTubeSong>) {
        if let Ok(r) = self.removals.lock() {
            songs.retain(|s| {
                s.set_video_id
                    .as_ref()
                    .is_none_or(|id| !r.gone.contains(id))
            });
        }
    }

    /// Likes a song, or takes the like away. The answer comes as `youtube://like`.
    pub fn like(&self, app: &AppHandle, wish: Wish) {
        let Some(auth) = app.state::<YouTubeService>().yt.auth() else {
            answer(app, &wish, None, Some(Problem::SignedOut));
            return;
        };
        if let Ok(mut likes) = self.likes.lock() {
            likes.add(auth, wish);
        }
        self.queue(send_next_like);
    }
}

fn signed_in(app: &AppHandle) -> Option<Auth> {
    app.state::<YouTubeService>().yt.auth()
}

fn run<T>(
    app: &AppHandle,
    auth: &Auth,
    what: &str,
    f: impl FnOnce(&YouTube, &Auth) -> melo_youtube::Result<T>,
) -> Result<T, Problem> {
    let yt = app.state::<YouTubeService>().yt.clone();
    let now = yt
        .auth()
        .filter(|now| now.same_account(auth))
        .ok_or(Problem::SignedOut)?;
    f(&yt, &now)
        .inspect(|_| info!("YouTube Music: {what} done"))
        .map_err(|e| {
            warn!(error = %e, "YouTube Music: {what} failed");
            Problem::from(&e)
        })
}

fn news(app: &AppHandle, entry: &Entry, state: RemovalState, problem: Option<Problem>) {
    let _ = app.emit(
        "youtube://removal",
        RemovalNews {
            entry: entry.clone(),
            state,
            problem,
        },
    );
}

fn send_next_like(app: &AppHandle) {
    let changes = app.state::<AccountChanges>();
    let Some(auth) = app.state::<YouTubeService>().yt.auth() else {
        return;
    };
    let next = match changes.likes.lock() {
        Ok(mut likes) => likes.next(Some(&auth)),
        Err(_) => None,
    };
    // Nothing when the song was changed again before its turn: that went as one.
    let Some(wish) = next else {
        return;
    };
    let yt = app.state::<YouTubeService>().yt.clone();
    let (now, result) = yt.set_liked(&auth, &wish);
    let problem = match &result {
        Ok(()) => {
            info!(liked = wish.liked, "like saved to YouTube Music");
            None
        }
        Err(e) => {
            warn!(error = %e, liked = wish.liked, "could not save a like");
            Some(Problem::from(e))
        }
    };
    // Changed again meanwhile: the next answer is the one that counts.
    if changes.likes.lock().is_ok_and(|l| l.waits(&wish.video_id)) {
        return;
    }
    answer(app, &wish, now, problem);
}

fn answer(app: &AppHandle, wish: &Wish, liked: Option<bool>, problem: Option<Problem>) {
    let _ = app.emit(
        "youtube://like",
        LikeAnswer {
            video_id: wish.video_id.clone(),
            wanted: wish.liked,
            liked,
            problem,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(set: &str) -> Entry {
        Entry {
            playlist_id: "PL".into(),
            video_id: "v".into(),
            set_video_id: set.into(),
        }
    }

    #[test]
    fn a_removal_waits_and_can_be_undone_until_it_goes() {
        let mut r = Removals::default();
        assert_eq!(r.hold(entry("a")), None);
        assert!(r.gone.contains("a"));
        assert!(r.keep(&entry("a")));
        assert!(!r.gone.contains("a"));
        // A second one sends the first.
        r.hold(entry("a"));
        assert_eq!(r.hold(entry("b")), Some(entry("a")));
        assert!(!r.keep(&entry("a")), "too late");
        assert!(r.gone.contains("a"));
        // The wait of one that already went ends nothing.
        assert_eq!(r.due(Some(&entry("a"))), None);
        assert_eq!(r.due(None), Some(entry("b")));
        assert_eq!(r.due(None), None);
    }

    #[test]
    fn a_failure_says_what_to_do_about_it() {
        let of = |e: Error| Problem::from(&e);
        assert_eq!(of(Error::Network("x".into())), Problem::NoAnswer);
        assert_eq!(of(Error::Status(503)), Problem::NoAnswer);
        assert_eq!(of(Error::Status(401)), Problem::SignedOut);
        assert_eq!(of(Error::Status(400)), Problem::Refused);
        assert_eq!(of(Error::Parse("x".into())), Problem::Refused);
    }
}
