//! Theme packs the listener installed: a folder with `manifest.json` and `tokens.json`,
//! kept under `<data>/packs/<id>/`. This side only moves files; the web side checks them
//! (lib/pack.ts) before anything is applied, and checks again when they are listed.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};
use tracing::info;

use crate::commands::{CommandError, CommandResult};
use crate::state::AppState;

/// A pack's two files can be no bigger than this each.
const MAX_FILE: u64 = 256 * 1024;

#[derive(Serialize)]
pub struct RawPack {
    manifest: Value,
    tokens: Value,
}

fn dir(app: &AppHandle) -> PathBuf {
    app.state::<AppState>().paths.data_dir.join("packs")
}

fn json_file(path: &Path) -> CommandResult<Value> {
    let meta = fs::metadata(path)
        .map_err(|e| CommandError::Message(format!("{}: {e}", path.display())))?;
    if meta.len() > MAX_FILE {
        return Err(CommandError::Message(format!(
            "{} is too big for a theme pack",
            path.display()
        )));
    }
    let text = fs::read_to_string(path).map_err(|e| CommandError::Message(e.to_string()))?;
    serde_json::from_str(&text)
        .map_err(|e| CommandError::Message(format!("{}: {e}", path.display())))
}

fn read_pack(folder: &Path) -> CommandResult<RawPack> {
    Ok(RawPack {
        manifest: json_file(&folder.join("manifest.json"))?,
        tokens: json_file(&folder.join("tokens.json"))?,
    })
}

/// An id is a folder name, so it must be a plain kebab-case word and nothing else.
fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Every pack installed here. One that cannot be read is skipped.
#[tauri::command]
pub fn packs_list(app: AppHandle) -> Vec<RawPack> {
    let Ok(entries) = fs::read_dir(dir(&app)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| read_pack(&e.path()).ok())
        .collect()
}

/// Asks for a pack folder and reads it. Nothing is installed until `packs_save`.
/// `None` if the user cancelled.
#[tauri::command]
pub async fn packs_pick(app: AppHandle) -> CommandResult<Option<RawPack>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Choose a theme pack folder")
                .blocking_pick_folder()
        })
        .await
        .ok()
        .flatten()
    };
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    Ok(Some(read_pack(&path)?))
}

/// Saves a pack the web side has checked.
#[tauri::command]
pub fn packs_save(app: AppHandle, id: String, manifest: Value, tokens: Value) -> CommandResult<()> {
    if !safe_id(&id) {
        return Err(CommandError::Message("that is not a valid pack id".into()));
    }
    let folder = dir(&app).join(&id);
    fs::create_dir_all(&folder).map_err(|e| CommandError::Message(e.to_string()))?;
    for (name, value) in [("manifest.json", &manifest), ("tokens.json", &tokens)] {
        let text = serde_json::to_string_pretty(value)
            .map_err(|e| CommandError::Message(e.to_string()))?;
        fs::write(folder.join(name), text).map_err(|e| CommandError::Message(e.to_string()))?;
    }
    info!(id, "theme pack installed");
    Ok(())
}

#[tauri::command]
pub fn packs_remove(app: AppHandle, id: String) -> CommandResult<()> {
    if !safe_id(&id) {
        return Err(CommandError::Message("that is not a valid pack id".into()));
    }
    let folder = dir(&app).join(&id);
    if folder.is_dir() {
        fs::remove_dir_all(folder).map_err(|e| CommandError::Message(e.to_string()))?;
        info!(id, "theme pack removed");
    }
    Ok(())
}

/// Where the store's catalog lives: a file in Melo's own repository, rebuilt from the pack
/// folders in `themes/` (app/scripts/build-registry.mjs). A theme reaches the store by a
/// pull request that changes it.
const REGISTRY_URL: &str =
    "https://raw.githubusercontent.com/aarush-io/melo-desktop/main/themes/registry.json";

/// The catalog can be no bigger than this.
const MAX_REGISTRY: u64 = 2 * 1024 * 1024;

#[derive(Serialize)]
pub struct Catalog {
    /// The catalog file as published; the web side checks every pack in it.
    registry: Value,
    /// True when the network failed and this is the copy from the last time it worked.
    cached: bool,
}

/// The store's catalog. A copy is kept after every good download, so the store still opens
/// offline. Nothing in it is trusted here: the web side validates each pack before showing it.
#[tauri::command]
pub async fn store_fetch(app: AppHandle) -> CommandResult<Catalog> {
    let cache = app
        .state::<AppState>()
        .paths
        .data_dir
        .join("store-cache.json");
    let path = cache.clone();
    let fetched = tauri::async_runtime::spawn_blocking(move || {
        let bytes = melo_net::Http::new()
            .get_bytes(REGISTRY_URL, MAX_REGISTRY)
            .map_err(|e| e.to_string())?;
        let value: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if !value.get("packs").is_some_and(Value::is_array) {
            return Err("the catalog has no packs".to_string());
        }
        let _ = fs::write(&path, &bytes);
        Ok::<Value, String>(value)
    })
    .await
    .map_err(|e| CommandError::Message(e.to_string()))?;
    match fetched {
        Ok(registry) => Ok(Catalog {
            registry,
            cached: false,
        }),
        Err(reason) => {
            let kept = fs::read(&cache)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            match kept {
                Some(registry) => Ok(Catalog {
                    registry,
                    cached: true,
                }),
                None => Err(CommandError::Message(reason)),
            }
        }
    }
}
