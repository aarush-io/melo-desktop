//! Changes to the listener's YouTube Music account, such as likes. They are sent one at a
//! time, in the order they were made, off the UI thread.

use std::sync::Mutex;
use std::time::Duration;

use crossbeam_channel::{Sender, bounded, unbounded};
use melo_youtube::{Error, Likes, Wish};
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
    pub fn finish(&self, limit: Duration) {
        let (done, finished) = bounded(1);
        self.queue(move |_| {
            let _ = done.send(());
        });
        if finished.recv_timeout(limit).is_err() {
            warn!("gave up waiting for changes to the YouTube Music account");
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
