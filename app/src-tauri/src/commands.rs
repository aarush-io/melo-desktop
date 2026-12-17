//! IPC commands the web UI can call. Keep the TypeScript mirrors in
//! `app/src/lib/types.ts` in step with these types.

use melo_models::{
    Album, Folder, PlayerState, QueueView, Repeat, Settings, Track, YouTubeAccount, YouTubeBrowse,
    YouTubeMore, YouTubePage, YouTubeSearchFilter, YouTubeSession, YouTubeSong,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Runtime, State};
use tracing::{info, warn};

use crate::library::LibraryService;
use crate::playback::Playback;
use crate::state::AppState;
use crate::youtube::YouTubeService;

/// An error the UI can show. Serialized as a plain message.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error(transparent)]
    Library(#[from] melo_library::Error),
    #[error("the database is unavailable after an earlier crash; restart Melo")]
    Poisoned,
    #[error("that album or track is no longer in the library")]
    Gone,
    #[error(transparent)]
    YouTube(#[from] melo_youtube::Error),
    #[error("the request stopped unexpectedly")]
    Stopped,
    #[error("could not open the window: {0}")]
    Window(String),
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
pub fn save_settings<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    mut settings: Settings,
) -> CommandResult<Settings> {
    if let Some(playback) = app.try_state::<Playback>() {
        // The player bar saves these as they change; the settings screen's copy may be older.
        let now = playback.player.state();
        settings.volume = (now.volume * 100.0).round() as u8;
        settings.shuffle = now.shuffle;
        settings.repeat = now.repeat;
        playback.player.set_normalize(settings.normalize_volume);
    }
    let mut db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    db.save_settings(&settings)
        .inspect_err(|e| warn!(error = %e, "saving settings failed"))?;
    info!(theme = ?settings.theme, "settings saved");
    Ok(db.settings()?)
}

/// Changes one saved setting in place.
fn update_settings(state: &AppState, change: impl FnOnce(&mut Settings)) -> CommandResult<()> {
    let mut db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    let mut settings = db.settings()?;
    change(&mut settings);
    db.save_settings(&settings)?;
    Ok(())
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

// Library

#[tauri::command]
pub fn library_folders(state: State<'_, AppState>) -> CommandResult<Vec<Folder>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.folders()?)
}

/// Asks for a folder, adds it and starts scanning it. `None` if the user cancelled.
#[tauri::command]
pub async fn add_library_folder(app: AppHandle) -> CommandResult<Option<Folder>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Add a music folder")
                .blocking_pick_folder()
        })
        .await
        .ok()
        .flatten()
    };
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let state = app.state::<AppState>();
    let folder = state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .add_folder(&path)?;
    info!(path = %folder.path, "library folder added");
    app.state::<LibraryService>().scan_folder(folder.id);
    Ok(Some(folder))
}

#[tauri::command]
pub fn remove_library_folder(state: State<'_, AppState>, id: i64) -> CommandResult<()> {
    let mut db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    db.remove_folder(id)?;
    info!(folder = id, "library folder removed");
    Ok(())
}

#[tauri::command]
pub fn rescan_library(library: State<'_, LibraryService>) {
    library.scan_all();
}

#[tauri::command]
pub fn library_albums(state: State<'_, AppState>) -> CommandResult<Vec<Album>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.albums()?)
}

#[tauri::command]
pub fn album_tracks(state: State<'_, AppState>, album_id: i64) -> CommandResult<Vec<Track>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.album_tracks(album_id)?)
}

#[tauri::command]
pub fn library_tracks(state: State<'_, AppState>) -> CommandResult<Vec<Track>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.tracks()?)
}

fn tracks(state: &AppState, ids: &[i64]) -> CommandResult<Vec<Track>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    let tracks = db.tracks_by_ids(ids)?;
    if tracks.is_empty() && !ids.is_empty() {
        return Err(CommandError::Gone);
    }
    Ok(tracks)
}

// Player

#[tauri::command]
pub fn player_state(playback: State<'_, Playback>) -> PlayerState {
    playback.player.state()
}

#[tauri::command]
pub fn player_queue(playback: State<'_, Playback>) -> QueueView {
    playback.player.queue()
}

/// Replaces the queue with these tracks and plays the one at `start`.
#[tauri::command]
pub fn play_tracks(
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    ids: Vec<i64>,
    start: usize,
) -> CommandResult<()> {
    let start_id = ids.get(start).copied();
    let tracks = tracks(&state, &ids)?;
    // Some ids may be gone since the UI loaded them; start on the same track anyway.
    let start = start_id
        .and_then(|id| tracks.iter().position(|t| t.id == id))
        .unwrap_or(0);
    playback.player.play_tracks(tracks, start);
    Ok(())
}

#[tauri::command]
pub fn play_album(
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    album_id: i64,
    start: usize,
) -> CommandResult<()> {
    let tracks = state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .album_tracks(album_id)?;
    if tracks.is_empty() {
        return Err(CommandError::Gone);
    }
    playback.player.play_tracks(tracks, start);
    Ok(())
}

#[tauri::command]
pub fn enqueue(
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    ids: Vec<i64>,
) -> CommandResult<()> {
    playback.player.enqueue(tracks(&state, &ids)?);
    Ok(())
}

#[tauri::command]
pub fn play_next(
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    ids: Vec<i64>,
) -> CommandResult<()> {
    playback.player.play_next(tracks(&state, &ids)?);
    Ok(())
}

#[tauri::command]
pub fn remove_from_queue(playback: State<'_, Playback>, index: usize) {
    playback.player.remove(index);
}

#[tauri::command]
pub fn move_in_queue(playback: State<'_, Playback>, from: usize, to: usize) {
    playback.player.move_track(from, to);
}

#[tauri::command]
pub fn clear_queue(playback: State<'_, Playback>) {
    playback.player.clear_queue();
}

#[tauri::command]
pub fn jump_to(playback: State<'_, Playback>, index: usize) {
    playback.player.jump(index);
}

#[tauri::command]
pub fn toggle_play(playback: State<'_, Playback>) {
    playback.player.toggle();
}

#[tauri::command]
pub fn next_track(playback: State<'_, Playback>) {
    playback.player.next();
}

#[tauri::command]
pub fn previous_track(playback: State<'_, Playback>) {
    playback.player.previous();
}

#[tauri::command]
pub fn seek(playback: State<'_, Playback>, position_ms: u64) {
    playback.player.seek(position_ms);
}

/// Sets the volume, 0 to 1. With `save`, it is also kept for next time.
#[tauri::command]
pub fn set_volume(
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    volume: f32,
    save: bool,
) -> CommandResult<()> {
    let volume = volume.clamp(0.0, 1.0);
    playback.player.set_volume(volume);
    if save {
        update_settings(&state, |s| s.volume = (volume * 100.0).round() as u8)?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_shuffle(
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    on: bool,
) -> CommandResult<()> {
    playback.player.set_shuffle(on);
    update_settings(&state, |s| s.shuffle = on)
}

#[tauri::command]
pub fn set_repeat(
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    repeat: Repeat,
) -> CommandResult<()> {
    playback.player.set_repeat(repeat);
    update_settings(&state, |s| s.repeat = repeat)
}

// YouTube Music

/// Runs blocking YouTube work off the UI thread.
async fn youtube<T: Send + 'static>(
    app: AppHandle,
    what: &'static str,
    f: impl FnOnce(&YouTubeService) -> melo_youtube::Result<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<YouTubeService>()))
        .await
        .map_err(|_| CommandError::Stopped)?
        .inspect_err(|e| warn!(error = %e, "YouTube Music {what} failed"))
        .map_err(CommandError::from)
}

#[tauri::command]
pub async fn youtube_search(
    app: AppHandle,
    query: String,
    filter: Option<YouTubeSearchFilter>,
) -> CommandResult<YouTubeMore> {
    youtube(app, "search", move |s| {
        s.yt.search_filtered(&query, filter.unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub async fn youtube_suggestions(app: AppHandle, input: String) -> CommandResult<Vec<String>> {
    youtube(app, "suggestions", move |s| s.yt.suggestions(&input)).await
}

/// A page: home, a mood, an album, artist or playlist, or part of the library.
#[tauri::command]
pub async fn youtube_browse(app: AppHandle, page: YouTubeBrowse) -> CommandResult<YouTubePage> {
    youtube(app, "page", move |s| s.yt.browse(&page)).await
}

/// Where a continuation token came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubeMoreFrom {
    Search,
    Browse,
}

/// The rest of a long list or page.
#[tauri::command]
pub async fn youtube_more(
    app: AppHandle,
    from: YouTubeMoreFrom,
    token: String,
) -> CommandResult<YouTubeMore> {
    let from = match from {
        YouTubeMoreFrom::Search => melo_youtube::MoreFrom::Search,
        YouTubeMoreFrom::Browse => melo_youtube::MoreFrom::Browse,
    };
    youtube(app, "list", move |s| s.yt.more(from, &token)).await
}

/// What to do with YouTube songs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YouTubeAction {
    /// Replace the queue with them and play.
    Play,
    PlayNext,
    Enqueue,
}

fn hand_to_player(app: &AppHandle, tracks: Vec<Track>, start: usize, action: YouTubeAction) {
    if tracks.is_empty() {
        return;
    }
    let player = &app.state::<Playback>().player;
    let count = tracks.len();
    match action {
        YouTubeAction::Play => player.play_tracks(tracks, start.min(count - 1)),
        YouTubeAction::PlayNext => player.play_next(tracks),
        YouTubeAction::Enqueue => player.enqueue(tracks),
    }
    info!(count, ?action, "YouTube songs handed to the player");
}

/// Plays or queues YouTube songs. Each is fetched just before its turn, so this returns at
/// once.
#[tauri::command]
pub fn youtube_play(
    app: AppHandle,
    songs: Vec<YouTubeSong>,
    start: Option<usize>,
    action: YouTubeAction,
) -> CommandResult<()> {
    let tracks = songs
        .iter()
        .filter(|s| melo_youtube::is_video_id(&s.video_id))
        .map(crate::youtube::queued_track)
        .collect();
    hand_to_player(&app, tracks, start.unwrap_or(0), action);
    Ok(())
}

/// Most songs taken from one playlist or radio.
const PLAYLIST_LIMIT: usize = 500;

/// Plays or queues a whole album or playlist by its playlist id, as a play button gives it.
/// `shuffle` starts from a random song with shuffle on.
#[tauri::command]
pub async fn youtube_play_playlist(
    app: AppHandle,
    playlist_id: String,
    action: YouTubeAction,
    shuffle: Option<bool>,
) -> CommandResult<()> {
    let handle = app.clone();
    let songs = youtube(app, "playlist", move |s| {
        s.yt.playlist_songs(&playlist_id, PLAYLIST_LIMIT)
    })
    .await?;
    let tracks: Vec<Track> = songs.iter().map(crate::youtube::queued_track).collect();
    let mut start = 0;
    if shuffle == Some(true) && action == YouTubeAction::Play && !tracks.is_empty() {
        let player = &handle.state::<Playback>().player;
        player.set_shuffle(true);
        start = random_index(tracks.len());
    }
    hand_to_player(&handle, tracks, start, action);
    Ok(())
}

/// Starts a radio: the song, then songs like it, as YouTube Music picks them.
#[tauri::command]
pub async fn youtube_radio(app: AppHandle, song: YouTubeSong) -> CommandResult<()> {
    let handle = app.clone();
    let video_id = song.video_id.clone();
    let (mut songs, _) = youtube(app, "radio", move |s| {
        s.yt.queue(Some(&video_id), Some(&format!("RDAMVM{video_id}")))
    })
    .await?;
    if !songs.iter().any(|s| s.video_id == song.video_id) {
        songs.insert(0, song);
    }
    let tracks = songs.iter().map(crate::youtube::queued_track).collect();
    hand_to_player(&handle, tracks, 0, YouTubeAction::Play);
    Ok(())
}

fn random_index(len: usize) -> usize {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as usize);
    nanos % len
}

/// Who is signed in to YouTube Music, if anyone.
#[tauri::command]
pub async fn youtube_session(app: AppHandle) -> CommandResult<YouTubeSession> {
    youtube(app, "session", |s| Ok(crate::youtube_session::session(s))).await
}

/// Opens Google's sign-in page in its own window.
#[tauri::command]
pub fn youtube_sign_in(app: AppHandle) -> CommandResult<()> {
    crate::youtube_session::open_sign_in(&app).map_err(|e| CommandError::Window(e.to_string()))
}

#[tauri::command]
pub async fn youtube_sign_out(app: AppHandle) -> CommandResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::youtube_session::sign_out(&app))
        .await
        .map_err(|_| CommandError::Stopped)
}

/// The accounts the session can switch between, such as brand accounts.
#[tauri::command]
pub async fn youtube_accounts(app: AppHandle) -> CommandResult<Vec<YouTubeAccount>> {
    youtube(app, "accounts", |s| s.yt.accounts()).await
}

#[tauri::command]
pub async fn youtube_use_account(
    app: AppHandle,
    account: YouTubeAccount,
) -> CommandResult<YouTubeSession> {
    youtube(app, "account switch", move |s| {
        crate::youtube_session::use_account(s, &account);
        Ok(crate::youtube_session::session(s))
    })
    .await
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
            cache_dir: dir.join("cache"),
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
