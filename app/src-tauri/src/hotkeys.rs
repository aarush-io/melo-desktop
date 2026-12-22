//! Keys that control Melo while another app is in front.

use std::collections::BTreeMap;
use std::sync::Mutex;

use melo_models::Settings;
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tracing::{info, warn};

use crate::playback::Playback;
use crate::together::{Op, allow};

/// How far one press moves the volume.
const VOLUME_STEP: f32 = 0.05;

/// The keys in use, and why any could not be taken.
#[derive(Default)]
pub struct Hotkeys {
    bound: Mutex<Vec<(Shortcut, &'static str)>>,
    /// Action name to the reason its keys don't work.
    problems: Mutex<BTreeMap<String, String>>,
}

impl Hotkeys {
    pub fn problems(&self) -> BTreeMap<String, String> {
        self.problems.lock().map(|p| p.clone()).unwrap_or_default()
    }
}

pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let action = app.try_state::<Hotkeys>().and_then(|h| {
                let bound = h.bound.lock().ok()?;
                bound.iter().find(|(s, _)| s == shortcut).map(|(_, a)| *a)
            });
            if let Some(action) = action {
                run(app, action);
            }
        })
        .build()
}

/// Takes the keys `settings` asks for, letting go of the ones it no longer does.
pub fn apply<R: Runtime>(app: &AppHandle<R>, settings: &Settings) {
    let Some(state) = app.try_state::<Hotkeys>() else {
        return;
    };
    let shortcuts = app.global_shortcut();
    if let Err(e) = shortcuts.unregister_all() {
        warn!(error = %e, "could not let go of the hotkeys");
    }
    let mut bound = Vec::new();
    let mut problems = BTreeMap::new();
    if settings.global_hotkeys {
        for (action, keys) in settings.hotkeys.actions() {
            if keys.trim().is_empty() {
                continue;
            }
            let result = keys
                .parse::<Shortcut>()
                .map_err(|e| format!("Melo doesn't know the keys {keys}: {e}"))
                .and_then(|shortcut| {
                    if bound.iter().any(|(s, _)| *s == shortcut) {
                        return Err("Another action already uses these keys".to_owned());
                    }
                    shortcuts
                        .register(shortcut)
                        .map(|()| shortcut)
                        .map_err(|_| "Another app is using these keys".to_owned())
                });
            match result {
                Ok(shortcut) => bound.push((shortcut, action)),
                Err(problem) => {
                    warn!(action, %problem, "hotkey not taken");
                    problems.insert(action.to_owned(), problem);
                }
            }
        }
        info!(count = bound.len(), "hotkeys ready");
    }
    if let Ok(mut b) = state.bound.lock() {
        *b = bound;
    }
    if let Ok(mut p) = state.problems.lock() {
        *p = problems;
    }
    let _ = app.emit("hotkeys://changed", ());
}

fn run(app: &AppHandle, action: &str) {
    if action == "mini_player" {
        crate::mini::toggle(app);
        return;
    }
    if action == "desktop_lyrics" {
        crate::desktop_lyrics::hotkey(app);
        return;
    }
    let Some(playback) = app.try_state::<Playback>() else {
        return;
    };
    let player = &playback.player;
    match action {
        "play_pause" if allow(app, Op::Toggle) => player.toggle(),
        "next" if allow(app, Op::Skip) => player.next(),
        "previous" if allow(app, Op::Skip) => player.previous(),
        "volume_up" | "volume_down" => {
            let step = if action == "volume_up" {
                VOLUME_STEP
            } else {
                -VOLUME_STEP
            };
            let volume = (player.state().volume + step).clamp(0.0, 1.0);
            player.set_volume(volume);
            if let Some(state) = app.try_state::<crate::state::AppState>()
                && let Ok(mut db) = state.db.lock()
                && let Ok(mut settings) = db.settings()
            {
                settings.volume = (volume * 100.0).round() as u8;
                let _ = db.save_settings(&settings);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_keys_are_all_understood_and_different() {
        let defaults = melo_models::Hotkeys::default();
        let mut seen = Vec::new();
        for (action, keys) in defaults.actions() {
            let shortcut: Shortcut = keys.parse().unwrap_or_else(|e| panic!("{action}: {e}"));
            assert!(
                !seen.contains(&shortcut),
                "{action} repeats another action's keys"
            );
            seen.push(shortcut);
        }
    }
}
