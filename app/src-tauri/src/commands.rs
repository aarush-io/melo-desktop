//! IPC commands the web UI can call. Keep the TypeScript mirrors in
//! `app/src/lib/types.ts` in step with these types.

use melo_models::Settings;
use serde::Serialize;
use tauri::State;
use tracing::{info, warn};

use crate::state::AppState;

/// An error the UI can show. Serialized as a plain message.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error(transparent)]
    Library(#[from] melo_library::Error),
    #[error("the database is unavailable after an earlier crash; restart Melo")]
    Poisoned,
}

impl Serialize for CommandError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

type CommandResult<T> = Result<T, CommandError>;

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> CommandResult<Settings> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.settings()?)
}

/// Saves the settings and returns them as stored.
#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> CommandResult<Settings> {
    let mut db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    db.save_settings(&settings)
        .inspect_err(|e| warn!(error = %e, "saving settings failed"))?;
    info!(theme = ?settings.theme, "settings saved");
    Ok(db.settings()?)
}

#[derive(Debug, Serialize)]
pub struct AppInfo {
    version: &'static str,
    data_dir: String,
    log_dir: String,
    schema_version: i64,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> CommandResult<AppInfo> {
    let schema_version = state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .schema_version()?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        data_dir: state.paths.data_dir.display().to_string(),
        log_dir: state.paths.log_dir.display().to_string(),
        schema_version,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use tauri::Manager;
    use tauri::ipc::{CallbackFn, InvokeBody};
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
    use tauri::webview::InvokeRequest;

    use crate::state::{AppState, Paths};

    fn app(dir: &std::path::Path) -> tauri::App<tauri::test::MockRuntime> {
        let app = mock_builder()
            .invoke_handler(tauri::generate_handler![
                super::get_settings,
                super::save_settings,
                super::app_info,
            ])
            .build(tauri::generate_context!(test = true))
            .unwrap();
        let paths = Paths {
            data_dir: dir.join("data"),
            log_dir: dir.join("logs"),
        };
        app.manage(AppState::open(paths, None).unwrap());
        app
    }

    fn call(
        webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
        cmd: &str,
        body: Value,
    ) -> Value {
        let request = InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: webview.url().unwrap(),
            body: InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        get_ipc_response(webview, request)
            .unwrap()
            .deserialize::<Value>()
            .unwrap()
    }

    #[test]
    fn settings_round_trip_over_ipc_in_the_ui_shape() {
        let dir = tempfile::tempdir().unwrap();
        let app = app(dir.path());
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();

        let defaults = call(&webview, "get_settings", json!({}));
        assert_eq!(defaults["theme"], "system");
        assert_eq!(defaults["stream_quality"], "high");

        let mut changed = defaults.clone();
        changed["theme"] = json!("black");
        changed["close_to_tray"] = json!(true);
        let saved = call(&webview, "save_settings", json!({ "settings": changed }));
        assert_eq!(saved, changed);
        assert_eq!(call(&webview, "get_settings", json!({})), changed);

        let info = call(&webview, "app_info", json!({}));
        assert!(info["schema_version"].as_i64().unwrap() >= 1);
        assert!(dir.path().join("data").join("melo.db").exists());
    }
}
