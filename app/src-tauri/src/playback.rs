//! The player, wired to the UI and the OS media controls.

use melo_engine::EqSettings;
use melo_models::{PlaybackStatus, PlayerState, Settings, Track};
use melo_player::{Player, PlayerEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::media_controls;

/// The app's one player. Managed by Tauri.
pub struct Playback {
    pub player: Player,
}

/// The song last written to the play log, so a song is logged once each time it starts
/// rather than on every state change while it plays.
static LAST_LOGGED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// The name a song goes by in the play log, the same whichever list it was played from.
pub fn play_key(track: &Track) -> String {
    if let Some(addon) = &track.addon {
        format!("addon:{}/{}", addon.addon_id, addon.track_id)
    } else if let Some(uri) = &track.spotify_uri {
        uri.clone()
    } else if let Some(id) = &track.video_id {
        format!("youtube:{id}")
    } else {
        format!("file:{}", track.path)
    }
}

/// Marks a song as logged, for one that carries on from the last time Melo ran.
pub fn already_logged(key: String) {
    if let Ok(mut last) = LAST_LOGGED.lock() {
        *last = Some(key);
    }
}

/// Logs the song playing when it is a different one from the last logged.
fn log_play(app: &AppHandle, state: &PlayerState) {
    let Some(track) = state.track.as_ref() else {
        return;
    };
    if state.status != PlaybackStatus::Playing {
        return;
    }
    let key = play_key(track);
    {
        let Ok(mut last) = LAST_LOGGED.lock() else {
            return;
        };
        if last.as_deref() == Some(key.as_str()) {
            return;
        }
        *last = Some(key.clone());
    }
    let Ok(item) = serde_json::to_value(track) else {
        return;
    };
    let Some(app_state) = app.try_state::<crate::state::AppState>() else {
        return;
    };
    let logged = app_state
        .db
        .lock()
        .map_err(|_| "the database is unavailable".to_string())
        .and_then(|db| db.record_play(&key, &item).map_err(|e| e.to_string()));
    match logged {
        Ok(()) => {
            let _ = app.emit("plays://changed", ());
        }
        Err(e) => tracing::warn!("could not log the play of {key}: {e}"),
    }
}

impl Playback {
    /// Starts the player on the default output device, with the saved volume, shuffle and
    /// repeat.
    pub fn start(app: AppHandle, settings: &Settings) -> Self {
        let player = Player::new(move |event| on_event(&app, event));
        player.set_volume(f32::from(settings.volume.min(100)) / 100.0);
        player.set_shuffle(settings.shuffle);
        player.set_repeat(settings.repeat);
        apply_sound(&player, settings);
        Self { player }
    }
}

/// Hands the sound settings to the player: loudness, crossfade and the equalizer.
pub fn apply_sound(player: &Player, settings: &Settings) {
    player.set_normalize(settings.normalize_volume);
    player.set_crossfade(u32::from(settings.crossfade_secs) * 1000);
    player.set_bit_perfect(settings.bit_perfect);
    let tenths = |t: i16| f32::from(t) / 10.0;
    player.set_equalizer(settings.eq_enabled.then(|| EqSettings {
        preamp_db: tenths(settings.eq_preamp),
        gains_db: settings.eq_bands.map(tenths),
    }));
}

fn similar_changed(app: &AppHandle) {
    if let Some(similar) = app.try_state::<crate::similar::SimilarSongs>() {
        similar.player_changed();
    }
}

fn on_event(app: &AppHandle, event: PlayerEvent) {
    match event {
        PlayerEvent::State(state) => {
            media_controls::update(app, &state);
            log_play(app, &state);
            if let Some(kept) = app.try_state::<crate::queue_state::QueueState>() {
                kept.player_changed(&state);
            }
            crate::tray::update(app, state.status == PlaybackStatus::Playing);
            if let Some(discord) = app.try_state::<crate::discord::Discord>() {
                discord.update(&state);
            }
            let _ = app.emit("player://state", &*state);
            crate::together::player_changed(app);
            similar_changed(app);
        }
        PlayerEvent::Queue(queue) => {
            let _ = app.emit("player://queue", queue);
            if let Some(kept) = app.try_state::<crate::queue_state::QueueState>() {
                kept.queue_changed();
            }
            crate::together::player_changed(app);
            similar_changed(app);
        }
        PlayerEvent::Position { position_ms } => {
            let _ = app.emit("player://position", position_ms);
        }
    }
}
