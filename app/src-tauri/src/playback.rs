//! The player, wired to the UI and the OS media controls.

use melo_engine::EqSettings;
use melo_models::{PlaybackStatus, Settings};
use melo_player::{Player, PlayerEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::media_controls;

/// The app's one player. Managed by Tauri.
pub struct Playback {
    pub player: Player,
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

fn on_event(app: &AppHandle, event: PlayerEvent) {
    match event {
        PlayerEvent::State(state) => {
            media_controls::update(app, &state);
            crate::tray::update(app, state.status == PlaybackStatus::Playing);
            if let Some(discord) = app.try_state::<crate::discord::Discord>() {
                discord.update(&state);
            }
            let _ = app.emit("player://state", &*state);
            crate::together::player_changed(app);
        }
        PlayerEvent::Queue(queue) => {
            let _ = app.emit("player://queue", queue);
            crate::together::player_changed(app);
        }
        PlayerEvent::Position { position_ms } => {
            let _ = app.emit("player://position", position_ms);
        }
    }
}
