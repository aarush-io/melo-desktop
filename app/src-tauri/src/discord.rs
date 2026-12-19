//! Shows what Melo is playing in Discord, through the Discord app's local connection.
//!
//! Uses the same Discord application as Melo for Android, so the card reads "Listening to
//! Melo". Nothing is sent when the setting is off or Discord isn't running.

use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender, unbounded};
use discord_rich_presence::activity::{
    Activity, ActivityType, Assets, StatusDisplayType, Timestamps,
};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use melo_models::{PlaybackStatus, PlayerState};
use tracing::{debug, info};

/// Melo's Discord application, shared with the Android app.
const APPLICATION_ID: &str = "1573613840254369944";
/// How often to try again when Discord isn't running.
const RETRY_EVERY: Duration = Duration::from_secs(15);

enum Msg {
    Enabled(bool),
    State(Box<PlayerState>),
}

/// Managed by Tauri.
pub struct Discord {
    tx: Mutex<Sender<Msg>>,
}

impl Discord {
    pub fn start(enabled: bool) -> Self {
        let (tx, rx) = unbounded();
        let _ = tx.send(Msg::Enabled(enabled));
        let spawned = std::thread::Builder::new()
            .name("melo-discord".into())
            .spawn(move || run(rx));
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "could not start Discord presence");
        }
        Self { tx: Mutex::new(tx) }
    }

    pub fn set_enabled(&self, on: bool) {
        self.send(Msg::Enabled(on));
    }

    pub fn update(&self, state: &PlayerState) {
        self.send(Msg::State(Box::new(state.clone())));
    }

    fn send(&self, msg: Msg) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(msg);
        }
    }
}

/// What the card shows, compared to skip repeats.
#[derive(Debug, Clone, PartialEq)]
struct Card {
    title: String,
    artist: String,
    album: Option<String>,
    image: Option<String>,
    /// Unix seconds when the song started and will end, given the position now.
    start: i64,
    end: Option<i64>,
}

fn card(state: &PlayerState) -> Option<Card> {
    if state.status != PlaybackStatus::Playing {
        return None;
    }
    let track = state.track.as_ref()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let start = now - (state.position_ms / 1000) as i64;
    Some(Card {
        title: track.title.clone(),
        artist: track.artist.clone(),
        album: track.album.clone().filter(|a| !a.is_empty()),
        image: track.art_url.clone().filter(|u| u.starts_with("https://")),
        start,
        end: (track.duration_ms > 0).then(|| start + (track.duration_ms / 1000) as i64),
    })
}

/// Discord needs at least two characters in each line.
fn pad(s: &str) -> String {
    let mut s: String = s.chars().take(120).collect();
    while s.chars().count() < 2 {
        s.push(' ');
    }
    s
}

fn run(rx: Receiver<Msg>) {
    let mut enabled = false;
    let mut client: Option<DiscordIpcClient> = None;
    let mut want: Option<Card> = None;
    let mut shown: Option<Option<Card>> = None;
    loop {
        match rx.recv_timeout(RETRY_EVERY) {
            Ok(Msg::Enabled(on)) => {
                enabled = on;
                if !on && let Some(mut c) = client.take() {
                    let _ = c.clear_activity();
                    let _ = c.close();
                    shown = None;
                    info!("Discord presence off");
                }
            }
            Ok(Msg::State(state)) => {
                let next = card(&state);
                // Position ticks move the start time by a second or so; only a seek or a new
                // song is worth an update.
                let same = match (&want, &next) {
                    (Some(a), Some(b)) => {
                        a.title == b.title && a.artist == b.artist && (a.start - b.start).abs() <= 2
                    }
                    (None, None) => true,
                    _ => false,
                };
                if !same {
                    want = next;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if !enabled {
            continue;
        }
        if client.is_none() {
            let mut c = DiscordIpcClient::new(APPLICATION_ID);
            match c.connect() {
                Ok(()) => {
                    info!("connected to Discord");
                    client = Some(c);
                    shown = None;
                }
                Err(e) => {
                    debug!(error = %e, "Discord isn't reachable");
                    continue;
                }
            }
        }
        if shown.as_ref() == Some(&want) {
            continue;
        }
        let Some(c) = client.as_mut() else { continue };
        let result = match &want {
            Some(card) => {
                let details = pad(&card.title);
                let state = pad(&card.artist);
                let mut assets = Assets::new();
                if let Some(image) = &card.image {
                    assets = assets.large_image(image.as_str());
                    if let Some(album) = &card.album {
                        assets = assets.large_text(pad(album));
                    }
                }
                let mut times = Timestamps::new().start(card.start);
                if let Some(end) = card.end {
                    times = times.end(end);
                }
                c.set_activity(
                    Activity::new()
                        .activity_type(ActivityType::Listening)
                        .status_display_type(StatusDisplayType::Details)
                        .details(details)
                        .state(state)
                        .assets(assets)
                        .timestamps(times),
                )
            }
            None => c.clear_activity(),
        };
        match result {
            Ok(()) => shown = Some(want.clone()),
            Err(e) => {
                debug!(error = %e, "lost the connection to Discord");
                let _ = c.close();
                client = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use melo_models::Track;

    #[test]
    fn a_paused_player_shows_nothing() {
        let mut state = PlayerState {
            status: PlaybackStatus::Paused,
            track: Some(Track {
                title: "Song".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(card(&state).is_none());
        state.status = PlaybackStatus::Playing;
        assert_eq!(card(&state).unwrap().title, "Song");
    }

    #[test]
    fn only_web_covers_are_sent() {
        let state = PlayerState {
            status: PlaybackStatus::Playing,
            track: Some(Track {
                title: "Song".into(),
                art_url: Some("http://insecure".into()),
                duration_ms: 60_000,
                ..Default::default()
            }),
            position_ms: 10_000,
            ..Default::default()
        };
        let c = card(&state).unwrap();
        assert!(c.image.is_none());
        assert_eq!(c.end.unwrap() - c.start, 60);
    }

    #[test]
    fn short_lines_are_padded() {
        assert_eq!(pad("A"), "A ");
    }
}
