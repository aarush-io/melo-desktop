//! IPC commands the web UI can call. Keep the TypeScript mirrors in
//! `app/src/lib/types.ts` in step with these types.

use melo_models::{
    Album, Folder, Lyrics, PlayerState, QueueView, Repeat, Settings, SpotifyPlaylist,
    SpotifySearch, SpotifySession, SpotifySignIn, SpotifySong, Track, UpdateChannel,
    YouTubeAccount, YouTubeBrowse, YouTubeMore, YouTubePage, YouTubePlaylistChoice, YouTubePrivacy,
    YouTubeSearchFilter, YouTubeSession, YouTubeSong,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tracing::{info, warn};

use crate::account::{AccountChanges, Problem};
use crate::library::LibraryService;
use crate::playback::Playback;
use crate::spotify::SpotifyService;
use crate::state::AppState;
use crate::together::{Op, allow};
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
    #[error("{0}")]
    Message(String),
}

impl Serialize for CommandError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub(crate) type CommandResult<T> = Result<T, CommandError>;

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
        crate::playback::apply_sound(&playback.player, &settings);
    }
    if let Some(discord) = app.try_state::<crate::discord::Discord>() {
        discord.set_enabled(settings.discord_presence);
    }
    if let Some(together) = app.try_state::<crate::together::TogetherService>() {
        together.set_name(&settings.together_name);
    }
    let mut db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    let before = db.settings().ok();
    db.save_settings(&settings)
        .inspect_err(|e| warn!(error = %e, "saving settings failed"))?;
    let keys_changed = before.as_ref().is_none_or(|b| {
        b.global_hotkeys != settings.global_hotkeys || b.hotkeys != settings.hotkeys
    });
    if keys_changed {
        crate::hotkeys::apply(&app, &settings);
    }
    if !settings.remember_queue {
        db.clear_saved_queue()?;
    } else if before.is_some_and(|b| !b.remember_queue)
        && let Some(kept) = app.try_state::<crate::queue_state::QueueState>()
    {
        kept.queue_changed();
    }
    info!(theme = ?settings.theme, "settings saved");
    let _ = app.emit("settings://changed", ());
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
    /// Whether this system can play bit-perfect.
    bit_perfect: bool,
}

/// The accent colour Windows uses, as `#rrggbb`, or `None` where there is none to read.
#[tauri::command]
pub fn system_accent() -> Option<String> {
    #[cfg(windows)]
    {
        use winreg::RegKey;
        use winreg::enums::HKEY_CURRENT_USER;
        let key = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\DWM")
            .ok()?;
        // Stored as 0xAABBGGRR.
        let abgr: u32 = key.get_value("AccentColor").ok()?;
        let [r, g, b, _] = abgr.to_le_bytes();
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    }
    #[cfg(not(windows))]
    {
        None
    }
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
        bit_perfect: melo_engine::Engine::bit_perfect_supported(),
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
    app: AppHandle,
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    ids: Vec<i64>,
    start: usize,
) -> CommandResult<()> {
    if !local_allowed(&app) {
        return Ok(());
    }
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
    app: AppHandle,
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    album_id: i64,
    start: usize,
) -> CommandResult<()> {
    if !local_allowed(&app) {
        return Ok(());
    }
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
    app: AppHandle,
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    ids: Vec<i64>,
) -> CommandResult<()> {
    if !local_allowed(&app) {
        return Ok(());
    }
    playback.player.enqueue(tracks(&state, &ids)?);
    Ok(())
}

#[tauri::command]
pub fn play_next(
    app: AppHandle,
    state: State<'_, AppState>,
    playback: State<'_, Playback>,
    ids: Vec<i64>,
) -> CommandResult<()> {
    if !local_allowed(&app) {
        return Ok(());
    }
    playback.player.play_next(tracks(&state, &ids)?);
    Ok(())
}

#[tauri::command]
pub fn remove_from_queue(app: AppHandle, playback: State<'_, Playback>, index: usize) {
    if allow(&app, Op::Skip) {
        playback.player.remove(index);
    }
}

#[tauri::command]
pub fn move_in_queue(app: AppHandle, playback: State<'_, Playback>, from: usize, to: usize) {
    if allow(&app, Op::Skip) {
        playback.player.move_track(from, to);
    }
}

/// What similar songs are doing, or why there are none.
#[tauri::command]
pub fn similar_songs(app: AppHandle) -> melo_models::SimilarView {
    app.try_state::<crate::similar::SimilarSongs>()
        .map(|s| s.view())
        .unwrap_or_default()
}

/// Makes a similar song the last of the listener's own.
#[tauri::command]
pub fn keep_similar(app: AppHandle, playback: State<'_, Playback>, index: usize) {
    if allow(&app, Op::Skip) {
        playback.player.keep_similar(index);
    }
}

#[tauri::command]
pub fn clear_queue(app: AppHandle, playback: State<'_, Playback>) {
    if allow(&app, Op::Skip) {
        playback.player.clear_queue();
    }
}

#[tauri::command]
pub fn jump_to(app: AppHandle, playback: State<'_, Playback>, index: usize) {
    if allow(&app, Op::Skip) {
        playback.player.jump(index);
    }
}

#[tauri::command]
pub fn toggle_play(app: AppHandle, playback: State<'_, Playback>) {
    if allow(&app, Op::Toggle) {
        playback.player.toggle();
    }
}

#[tauri::command]
pub fn next_track(app: AppHandle, playback: State<'_, Playback>) {
    if allow(&app, Op::Skip) {
        playback.player.next();
    }
}

#[tauri::command]
pub fn previous_track(app: AppHandle, playback: State<'_, Playback>) {
    if allow(&app, Op::Skip) {
        playback.player.previous();
    }
}

#[tauri::command]
pub fn seek(app: AppHandle, playback: State<'_, Playback>, position_ms: u64) {
    if allow(&app, Op::Seek) {
        playback.player.seek(position_ms);
    }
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

/// Starts a sleep timer: pause after `minutes`, or with `end_of_track` stop when the song
/// ends. Neither cancels it.
#[tauri::command]
pub fn set_sleep_timer(playback: State<'_, Playback>, minutes: Option<u32>, end_of_track: bool) {
    use melo_player::SleepRequest;
    let request = if end_of_track {
        Some(SleepRequest::EndOfTrack)
    } else {
        minutes
            .filter(|m| *m > 0)
            .map(|m| SleepRequest::After(std::time::Duration::from_secs(u64::from(m) * 60)))
    };
    info!(?request, "sleep timer");
    playback.player.set_sleep_timer(request);
}

// Lyrics and covers

/// Lyrics for a song, from the first source that has them. `None` when none do.
#[tauri::command]
pub async fn lyrics(app: AppHandle, track: Track) -> CommandResult<Option<Lyrics>> {
    tauri::async_runtime::spawn_blocking(move || crate::lyrics::find(&app, &track))
        .await
        .map_err(|_| CommandError::Stopped)
}

/// Every set of lyrics that may be this song's, to pick from by hand. `title` and `artist`
/// search under other names; empty or missing, the song's own.
#[tauri::command]
pub async fn lyrics_candidates(
    app: AppHandle,
    track: Track,
    title: Option<String>,
    artist: Option<String>,
) -> CommandResult<Vec<melo_models::LyricsCandidate>> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::lyrics::candidates(&app, &track, title.as_deref(), artist.as_deref())
            .map_err(CommandError::Message)
    })
    .await
    .map_err(|_| CommandError::Stopped)?
}

/// Keeps these lyrics for the song from now on; `null` goes back to finding them.
#[tauri::command]
pub async fn choose_lyrics(
    app: AppHandle,
    track: Track,
    lyrics: Option<Lyrics>,
) -> CommandResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::lyrics::choose(&app, &track, lyrics.as_ref())
    })
    .await
    .map_err(|_| CommandError::Stopped)
}

/// Lyrics from the text of a file the listener picked (LRC or plain).
#[tauri::command]
pub fn lyrics_from_text(text: String) -> Lyrics {
    crate::lyrics::from_file_text(&text)
}

/// How far the listener moved this song's lyrics, in ms; positive shows them later.
#[tauri::command]
pub async fn lyrics_offset(app: AppHandle, track: Track) -> CommandResult<i64> {
    tauri::async_runtime::spawn_blocking(move || crate::lyrics::offset(&app, &track))
        .await
        .map_err(|_| CommandError::Stopped)
}

#[tauri::command]
pub async fn set_lyrics_offset(app: AppHandle, track: Track, ms: i64) -> CommandResult<()> {
    tauri::async_runtime::spawn_blocking(move || crate::lyrics::set_offset(&app, &track, ms))
        .await
        .map_err(|_| CommandError::Stopped)
}

/// The colour that stands for a cover in the art cache, as `#rrggbb`.
#[tauri::command]
pub async fn cover_colour(app: AppHandle, art: String) -> CommandResult<Option<String>> {
    // Only plain names from the art cache; never a path.
    if art.is_empty() || !art.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        if let Ok(Some(hex)) = state
            .db
            .lock()
            .map_err(|_| CommandError::Poisoned)?
            .cached::<String>("colour", &art, i64::MAX)
        {
            return Ok(Some(hex));
        }
        let Some([r, g, b]) = melo_library::cover_colour(&state.paths.art_dir().join(&art)) else {
            return Ok(None);
        };
        let hex = format!("#{r:02x}{g:02x}{b:02x}");
        let _ = state
            .db
            .lock()
            .map_err(|_| CommandError::Poisoned)?
            .put_cached("colour", &art, &hex);
        Ok(Some(hex))
    })
    .await
    .map_err(|_| CommandError::Stopped)?
}

/// The bytes of a cover on the web, so the page can read its colours: a streamed song's cover
/// comes from another site, whose pixels the page may not read. Only `https`, at most 8 MB,
/// and only images.
#[tauri::command]
pub async fn cover_image(url: String) -> CommandResult<tauri::ipc::Response> {
    if !url.starts_with("https://") {
        return Err(CommandError::Message("only https covers".into()));
    }
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        melo_net::Http::new()
            .get_bytes(&url, 8 * 1024 * 1024)
            .map_err(|e| CommandError::Message(e.to_string()))
    })
    .await
    .map_err(|_| CommandError::Stopped)??;
    // JPEG, PNG, WebP and GIF start with these.
    let image = bytes.starts_with(&[0xff, 0xd8])
        || bytes.starts_with(b"\x89PNG")
        || (bytes.len() > 12 && &bytes[8..12] == b"WEBP")
        || bytes.starts_with(b"GIF8");
    if !image {
        return Err(CommandError::Message("not an image".into()));
    }
    Ok(tauri::ipc::Response::new(bytes))
}

/// Notes in the log that a cover did not load, so a report can say which.
#[tauri::command]
pub fn cover_failed(url: String) {
    warn!(url = %url.chars().take(300).collect::<String>(), "a cover did not load");
}

// Crash reports, logs and updates

/// The newest crash report since the user last dismissed one.
#[tauri::command]
pub fn crash_report(state: State<'_, AppState>) -> CommandResult<Option<crate::crash::CrashInfo>> {
    let seen = state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .cached::<u64>("app", "crash_seen", i64::MAX)?
        .unwrap_or(0);
    Ok(crate::crash::last_crash(&state.paths.log_dir, seen))
}

#[tauri::command]
pub fn dismiss_crash(state: State<'_, AppState>, at: u64) -> CommandResult<()> {
    state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .put_cached("app", "crash_seen", &at)?;
    Ok(())
}

/// Asks where to save, then zips the logs, crash reports and a description of this computer.
/// Returns where it was saved, or `None` if the user cancelled.
#[tauri::command]
pub async fn export_logs(app: AppHandle) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let day = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400);
    let picked = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Save Melo's logs")
                .set_file_name(format!("melo-logs-{day}.zip"))
                .add_filter("Zip archive", &["zip"])
                .blocking_save_file()
        })
        .await
        .ok()
        .flatten()
    };
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let report = about_this_computer(&app);
    let log_dir = app.state::<AppState>().paths.log_dir.clone();
    let out = path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        crate::crash::write_bundle(&out, &log_dir, &report)
    })
    .await
    .map_err(|_| CommandError::Stopped)?
    .map_err(|e| CommandError::Message(format!("could not save the logs: {e}")))?;
    Ok(Some(path.display().to_string()))
}

/// What a bug report needs to know about this computer and this copy of Melo. Nothing
/// about the account or the music.
fn about_this_computer(app: &AppHandle) -> String {
    let state = app.state::<AppState>();
    let settings = serde_json::to_string_pretty(&state.settings()).unwrap_or_default();
    let schema = state
        .db
        .lock()
        .ok()
        .and_then(|db| db.schema_version().ok())
        .unwrap_or(0);
    let player = app.try_state::<Playback>().map(|p| p.player.state());
    format!(
        "Melo {version}\nSystem: {os} {arch} ({family})\nDatabase schema: {schema}\n\
         Player: {status}\nYouTube Music signed in: {signed_in}\n\nSettings:\n{settings}\n",
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        family = std::env::consts::FAMILY,
        status = player.as_ref().map_or("not started".into(), |p| format!(
            "{:?}, error: {:?}",
            p.status, p.error
        )),
        signed_in = app
            .try_state::<YouTubeService>()
            .is_some_and(|y| y.yt.signed_in()),
    )
}

#[derive(Debug, Serialize)]
pub struct UpdateState {
    configured: bool,
    available: Option<crate::updates::UpdateInfo>,
}

/// Looks for a new version of Melo.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> CommandResult<UpdateState> {
    if !crate::updates::configured(&app) {
        return Ok(UpdateState {
            configured: false,
            available: None,
        });
    }
    let available = crate::updates::check(&app)
        .await
        .map_err(|e| CommandError::Message(format!("could not look for updates: {e}")))?;
    Ok(UpdateState {
        configured: true,
        available,
    })
}

/// Installs the update the last check found and restarts Melo.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> CommandResult<()> {
    crate::updates::install(&app)
        .await
        .map_err(|e| CommandError::Message(format!("could not install the update: {e}")))
}

/// The notes of the update that just installed this version, once.
#[tauri::command]
pub fn whats_new(app: AppHandle) -> Option<crate::updates::UpdateInfo> {
    crate::updates::whats_new(&app)
}

/// Whether this build offers the private beta, and whether this computer has joined.
#[tauri::command]
pub fn beta_status(app: AppHandle) -> crate::updates::BetaStatus {
    crate::updates::beta_status(&app)
}

/// Joins the private beta with a code and switches to beta updates. Returns the settings
/// as stored.
#[tauri::command]
pub async fn join_beta(app: AppHandle, code: String) -> CommandResult<Settings> {
    let joining = app.clone();
    tauri::async_runtime::spawn_blocking(move || crate::updates::join(&joining, &code))
        .await
        .map_err(|_| CommandError::Stopped)?
        .map_err(CommandError::Message)?;
    let state = app.state::<AppState>();
    update_settings(&state, |s| s.update_channel = UpdateChannel::Beta)?;
    Ok(state.settings())
}

/// Moves between stable and beta updates. Beta needs a computer that joined with a code;
/// leaving keeps its place, so it can come back without a new code.
#[tauri::command]
pub fn set_update_channel(
    app: AppHandle,
    state: State<'_, AppState>,
    channel: UpdateChannel,
) -> CommandResult<Settings> {
    if channel == UpdateChannel::Beta && !crate::updates::beta_status(&app).joined {
        return Err(CommandError::Message(
            "join the beta with a code first".into(),
        ));
    }
    update_settings(&state, |s| s.update_channel = channel)?;
    info!(?channel, "update channel changed");
    Ok(state.settings())
}

/// Finds the newest stable version to go back to from a beta, ready to install.
#[tauri::command]
pub async fn find_stable_to_go_back(
    app: AppHandle,
) -> CommandResult<Option<crate::updates::UpdateInfo>> {
    crate::updates::check_stable_to_go_back(&app)
        .await
        .map_err(|e| CommandError::Message(format!("could not look for the stable version: {e}")))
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
    youtube(app, "search", move |s| s.yt.search_filtered(&query, filter)).await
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

/// Likes a song on YouTube Music, or takes the like away. How it went comes as
/// `youtube://like`.
#[tauri::command]
pub fn youtube_like(app: AppHandle, video_id: String, liked: bool) {
    app.state::<AccountChanges>()
        .like(&app, melo_youtube::Wish { video_id, liked });
}

/// Whether the account likes a song, for one that came without saying.
#[tauri::command]
pub async fn youtube_liked(app: AppHandle, video_id: String) -> CommandResult<Option<bool>> {
    youtube(app, "like state", move |s| match s.yt.auth() {
        Some(auth) => s.yt.liked(&auth, &video_id),
        None => Ok(None),
    })
    .await
}

/// Makes a change to the account in its turn, off the UI thread.
async fn change<T: Send + 'static>(
    app: AppHandle,
    what: &'static str,
    f: impl FnOnce(&melo_youtube::YouTube, &melo_youtube::Auth) -> melo_youtube::Result<T>
    + Send
    + 'static,
) -> Result<T, Problem> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AccountChanges>().change(&app, what, f)
    })
    .await
    .unwrap_or(Err(Problem::NoAnswer))
}

/// The playlists a song can be added to, last used first.
#[tauri::command]
pub async fn playlist_choices(
    app: AppHandle,
    video_id: String,
) -> CommandResult<Vec<YouTubePlaylistChoice>> {
    youtube(app, "playlists to add to", move |s| match s.yt.auth() {
        Some(auth) => s.yt.playlist_choices(&auth, &video_id),
        None => Ok(Vec::new()),
    })
    .await
}

/// Adds a song to a playlist. Gives the new row's id, when known, for undoing it.
#[tauri::command]
pub async fn playlist_add(
    app: AppHandle,
    playlist_id: String,
    video_id: String,
) -> Result<Option<String>, Problem> {
    change(app, "add to playlist", move |yt, auth| {
        yt.add_to_playlist(auth, &playlist_id, &video_id)
    })
    .await
}

/// Makes a playlist, with a song in it if one is given.
#[tauri::command]
pub async fn playlist_create(
    app: AppHandle,
    name: String,
    privacy: YouTubePrivacy,
    video_id: Option<String>,
) -> Result<melo_youtube::Made, Problem> {
    change(app, "new playlist", move |yt, auth| {
        yt.create_playlist(auth, name.trim(), privacy, video_id.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn playlist_rename(
    app: AppHandle,
    playlist_id: String,
    name: String,
) -> Result<(), Problem> {
    change(app, "rename playlist", move |yt, auth| {
        yt.rename_playlist(auth, &playlist_id, name.trim())
    })
    .await
}

#[tauri::command]
pub async fn playlist_delete(app: AppHandle, playlist_id: String) -> Result<(), Problem> {
    // A song waiting to be taken out goes first, whichever playlist it is in.
    app.state::<AccountChanges>().send_removal(&app, None);
    change(app, "delete playlist", move |yt, auth| {
        yt.delete_playlist(auth, &playlist_id)
    })
    .await
}

/// Takes a song out of a playlist after a wait that the screen keeps. News comes as
/// `youtube://removal`.
#[tauri::command]
pub fn playlist_hold_removal(app: AppHandle, entry: melo_youtube::Entry) {
    app.state::<AccountChanges>().hold_removal(&app, entry);
}

/// Undoes a removal that still waits. False when it has been sent.
#[tauri::command]
pub fn playlist_keep(app: AppHandle, entry: melo_youtube::Entry) -> bool {
    app.state::<AccountChanges>().keep(&entry)
}

/// The wait is over.
#[tauri::command]
pub fn playlist_send_removal(app: AppHandle, entry: melo_youtube::Entry) {
    app.state::<AccountChanges>()
        .send_removal(&app, Some(&entry));
}

/// Takes a song out at once, as undoing an addition does.
#[tauri::command]
pub fn playlist_remove(app: AppHandle, entry: melo_youtube::Entry) {
    app.state::<AccountChanges>().remove(&app, entry);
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

/// Gives which filling of the queue the songs are in, so that more of the same list can follow
/// (see [`add_rest`]); `None` when they went to a room's queue.
fn hand_to_player(
    app: &AppHandle,
    tracks: Vec<Track>,
    start: usize,
    action: YouTubeAction,
) -> Option<u64> {
    if tracks.is_empty() {
        return None;
    }
    // A listener's songs go to the room's queue; the host's player takes them from there.
    let play_next = action != YouTubeAction::Enqueue;
    if crate::together::queue_from_listener(app, &tracks, play_next) {
        return None;
    }
    let player = &app.state::<Playback>().player;
    let count = tracks.len();
    match action {
        YouTubeAction::Play => player.play_tracks(tracks, start.min(count - 1)),
        YouTubeAction::PlayNext => player.play_next(tracks),
        YouTubeAction::Enqueue => player.enqueue(tracks),
    }
    info!(count, ?action, "YouTube songs handed to the player");
    Some(player.filling())
}

/// Plays or queues YouTube songs. Each is fetched just before its turn, so this returns at
/// once.
#[tauri::command]
pub fn youtube_play(
    app: AppHandle,
    songs: Vec<YouTubeSong>,
    start: Option<usize>,
    action: YouTubeAction,
) -> CommandResult<Option<u64>> {
    let tracks = songs
        .iter()
        .filter(|s| melo_youtube::is_video_id(&s.video_id))
        .map(crate::youtube::queued_track)
        .collect();
    Ok(hand_to_player(&app, tracks, start.unwrap_or(0), action))
}

/// Adds more of a list whose first songs are in the queue. False when that queue is gone.
#[tauri::command]
pub fn youtube_play_rest(app: AppHandle, filling: u64, songs: Vec<YouTubeSong>) -> bool {
    let tracks = songs
        .iter()
        .filter(|s| melo_youtube::is_video_id(&s.video_id))
        .map(crate::youtube::queued_track)
        .collect();
    app.state::<Playback>().player.add_rest(filling, tracks)
}

/// The same for Spotify songs.
#[tauri::command]
pub fn spotify_play_rest(app: AppHandle, filling: u64, songs: Vec<SpotifySong>) -> bool {
    let tracks = songs
        .iter()
        .filter(|s| s.uri.starts_with("spotify:track:"))
        .map(crate::spotify::queued_track)
        .collect();
    app.state::<Playback>().player.add_rest(filling, tracks)
}

/// How many songs of a long playlist are added to the queue at a time, once it is playing.
const REST: usize = 1000;
/// Most songs a listener sends to a room's queue at once.
const ROOM_SONGS: usize = 500;

/// Plays or queues a whole album or playlist by its playlist id, as a play button gives it.
/// Its first part goes to the player at once, and the rest joins as it arrives. `shuffle`
/// starts from a random song with shuffle on.
#[tauri::command]
pub async fn youtube_play_playlist(
    app: AppHandle,
    playlist_id: String,
    action: YouTubeAction,
    shuffle: Option<bool>,
) -> CommandResult<()> {
    let (started, first) = tauri::async_runtime::channel(1);
    let mut first = first;
    tauri::async_runtime::spawn_blocking(move || {
        play_parts(&app, &playlist_id, action, shuffle == Some(true), &started);
    });
    first.recv().await.unwrap_or(Err(CommandError::Stopped))
}

fn play_parts(
    app: &AppHandle,
    playlist_id: &str,
    action: YouTubeAction,
    shuffle: bool,
    started: &tauri::async_runtime::Sender<CommandResult<()>>,
) {
    // Songs that go in the middle of the queue or to a room have to be together first.
    let whole = action == YouTubeAction::PlayNext || crate::together::following(app);
    let mut waiting: Vec<Track> = Vec::new();
    let mut filling = None;
    let mut handed = false;
    let start = |tracks: Vec<Track>| {
        let mut at = 0;
        if shuffle && action == YouTubeAction::Play && !tracks.is_empty() {
            app.state::<Playback>().player.set_shuffle(true);
            at = random_index(tracks.len());
        }
        let filling = hand_to_player(app, tracks, at, action);
        let _ = started.blocking_send(Ok(()));
        filling
    };
    let yt = app.state::<YouTubeService>().yt.clone();
    let result = yt.playlist_parts(playlist_id, &mut |mut songs| {
        app.state::<AccountChanges>().without_removed(&mut songs);
        waiting.extend(songs.iter().map(crate::youtube::queued_track));
        if whole {
            return waiting.len() < ROOM_SONGS || action == YouTubeAction::PlayNext;
        }
        if !handed {
            if waiting.is_empty() {
                return true;
            }
            handed = true;
            filling = start(std::mem::take(&mut waiting));
            return filling.is_some();
        }
        if waiting.len() < REST {
            return true;
        }
        filling.is_some_and(|f| {
            app.state::<Playback>()
                .player
                .add_rest(f, std::mem::take(&mut waiting))
        })
    });
    // What arrived before a failure still counts.
    if !handed {
        match result {
            Err(e) if waiting.is_empty() => {
                warn!(error = %e, "YouTube Music playlist failed");
                let _ = started.blocking_send(Err(CommandError::Message(e.to_string())));
            }
            _ => {
                start(waiting);
            }
        }
        return;
    }
    let there = filling.is_some_and(|f| app.state::<Playback>().player.add_rest(f, waiting));
    if let Err(e) = result {
        warn!(error = %e, "the rest of a YouTube Music playlist failed");
        if there {
            let _ = app.emit("youtube://rest-failed", ());
        }
    }
}

/// Plays a song known only by its video id, as a `melo://play` link gives it, followed by
/// songs like it.
#[tauri::command]
pub async fn youtube_play_id(app: AppHandle, video_id: String) -> CommandResult<()> {
    if !melo_youtube::is_video_id(&video_id) {
        return Err(CommandError::Gone);
    }
    let handle = app.clone();
    let id = video_id.clone();
    let (songs, _) = youtube(app, "radio", move |s| s.yt.radio(&id, None)).await?;
    let start = songs
        .iter()
        .position(|s| s.video_id == video_id)
        .unwrap_or(0);
    let tracks = songs.iter().map(crate::youtube::queued_track).collect();
    hand_to_player(&handle, tracks, start, YouTubeAction::Play);
    Ok(())
}

/// Starts a radio: the song, then songs like it, as YouTube Music picks them.
#[tauri::command]
pub async fn youtube_radio(app: AppHandle, song: YouTubeSong) -> CommandResult<()> {
    let handle = app.clone();
    let video_id = song.video_id.clone();
    let (mut songs, _) = youtube(app, "radio", move |s| s.yt.radio(&video_id, None)).await?;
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
pub async fn youtube_sign_in(app: AppHandle) -> CommandResult<()> {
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
    let handle = app.clone();
    youtube(app, "account switch", move |s| {
        // Changes already made belong to the account being left.
        handle
            .state::<AccountChanges>()
            .finish(&handle, crate::account::LAST_CHANGES);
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

/// Lets the sound settings be heard while a slider moves, before they are saved.
#[tauri::command]
pub fn preview_sound(app: AppHandle, settings: Settings) {
    if let Some(playback) = app.try_state::<crate::playback::Playback>() {
        crate::playback::apply_sound(&playback.player, &settings);
    }
}

/// Runs a Spotify request off the main thread.
async fn spotify<T: Send + 'static>(
    app: AppHandle,
    what: &'static str,
    f: impl FnOnce(&SpotifyService) -> melo_spotify::Result<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<SpotifyService>()))
        .await
        .map_err(|_| CommandError::Stopped)?
        .inspect_err(|e| warn!(error = %e, "Spotify {what} failed"))
        .map_err(|e| CommandError::Message(spotify_message(&e)))
}

/// What to tell the person when a Spotify request fails.
fn spotify_message(e: &melo_spotify::Error) -> String {
    match e {
        melo_spotify::Error::SignInRequired => "Sign in to Spotify again in Settings".into(),
        melo_spotify::Error::Refused(reason) => reason.clone(),
        melo_spotify::Error::RateLimited(_) => {
            "Spotify asked Melo to slow down. Try again in a minute".into()
        }
        other => format!("Spotify isn't answering right now ({other})"),
    }
}

#[tauri::command]
pub async fn spotify_session(app: AppHandle) -> CommandResult<SpotifySession> {
    spotify(app, "account", |s| Ok(s.state())).await
}

/// Starts signing in to Spotify with an email address. Spotify emails a code.
#[tauri::command]
pub async fn spotify_sign_in(app: AppHandle, email: String) -> CommandResult<SpotifySignIn> {
    spotify(app, "sign-in", move |s| {
        s.session
            .sign_in_with_email(&email)
            .map(crate::spotify::sign_in_step)
    })
    .await
}

/// Sends the code Spotify emailed.
#[tauri::command]
pub async fn spotify_enter_code(app: AppHandle, code: String) -> CommandResult<SpotifySignIn> {
    spotify(app, "sign-in code", move |s| {
        s.session
            .enter_code(&code)
            .map(crate::spotify::sign_in_step)
    })
    .await
}

#[tauri::command]
pub fn spotify_sign_out(app: AppHandle) {
    app.state::<SpotifyService>().session.sign_out();
    info!("signed out of Spotify");
}

#[tauri::command]
pub async fn spotify_liked(app: AppHandle) -> CommandResult<Vec<SpotifySong>> {
    spotify(app, "Liked Songs", |s| s.session.liked_songs()).await
}

#[tauri::command]
pub async fn spotify_playlists(app: AppHandle) -> CommandResult<Vec<SpotifyPlaylist>> {
    spotify(app, "playlists", |s| s.session.playlists()).await
}

/// A playlist and its songs.
#[derive(Debug, Clone, Serialize)]
pub struct SpotifyPlaylistPage {
    /// With the first part only.
    pub playlist: Option<SpotifyPlaylist>,
    pub songs: Vec<SpotifySong>,
    /// The number of the song the next part starts from, when there is one.
    pub next: Option<usize>,
}

#[tauri::command]
pub async fn spotify_playlist(
    app: AppHandle,
    uri: String,
    from: Option<usize>,
) -> CommandResult<SpotifyPlaylistPage> {
    spotify(app, "playlist", move |s| {
        let (playlist, songs, next) = s.session.playlist_part(&uri, from.unwrap_or(0))?;
        Ok(SpotifyPlaylistPage {
            playlist,
            songs,
            next,
        })
    })
    .await
}

#[tauri::command]
pub async fn spotify_search(app: AppHandle, query: String) -> CommandResult<SpotifySearch> {
    spotify(app, "search", move |s| s.session.search(&query)).await
}

/// Plays or queues Spotify songs. Each is matched on YouTube Music and fetched just before
/// its turn, so this returns at once.
#[tauri::command]
pub fn spotify_play(
    app: AppHandle,
    songs: Vec<SpotifySong>,
    start: Option<usize>,
    action: YouTubeAction,
) -> CommandResult<Option<u64>> {
    let tracks = songs
        .iter()
        .filter(|s| s.uri.starts_with("spotify:track:"))
        .map(crate::spotify::queued_track)
        .collect();
    Ok(hand_to_player(&app, tracks, start.unwrap_or(0), action))
}

/// Whether a file from the library may go to the player: not while following a room's host,
/// since nobody else could play it.
fn local_allowed(app: &AppHandle) -> bool {
    if crate::together::following(app) {
        let _ = tauri::Emitter::emit(
            app,
            "together://notice",
            melo_together::Notice::NotShareable,
        );
        return false;
    }
    true
}

// ------------------------------------------------------------------------------- Together --

fn together_error(e: melo_together::Error) -> CommandError {
    CommandError::Message(e.to_string())
}

async fn together<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&melo_together::Together, String) -> melo_together::Result<T> + Send + 'static,
) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let server = crate::together::server(&app);
        let client = app
            .state::<crate::together::TogetherService>()
            .client
            .clone();
        work(&client, server).map_err(together_error)
    })
    .await
    .map_err(|_| CommandError::Stopped)?
}

#[tauri::command]
pub fn together_state(app: AppHandle) -> melo_together::RoomState {
    app.state::<crate::together::TogetherService>()
        .client
        .state()
}

/// Makes a room with this computer as host. Returns its code.
#[tauri::command]
pub async fn together_create(
    app: AppHandle,
    name: String,
    discoverable: bool,
    guests_can_queue: bool,
    max_members: Option<u32>,
) -> CommandResult<String> {
    together(app, move |c, server| {
        c.create(&server, &name, discoverable, guests_can_queue, max_members)
    })
    .await
}

/// Joins a room by a code or a pasted link. Returns its code.
#[tauri::command]
pub async fn together_join(app: AppHandle, invite: String) -> CommandResult<String> {
    together(app, move |c, server| {
        let invite = parse_invite(&invite)?;
        c.join(&invite, &server)
    })
    .await
}

#[tauri::command]
pub async fn together_preview(
    app: AppHandle,
    invite: String,
) -> CommandResult<melo_together::RoomPreview> {
    together(app, move |c, server| {
        let invite = parse_invite(&invite)?;
        c.preview(&invite, &server)
    })
    .await
}

/// The rooms their hosts made discoverable.
#[tauri::command]
pub async fn together_rooms(app: AppHandle) -> CommandResult<Vec<melo_together::RoomListing>> {
    together(app, |c, server| c.discoverable(&server)).await
}

/// Leaves the room; a host may hand it to another member first.
#[tauri::command]
pub async fn together_leave(app: AppHandle, hand_to: Option<String>) -> CommandResult<()> {
    together(app, move |c, _| {
        c.leave(hand_to.as_deref());
        Ok(())
    })
    .await
}

/// Ends the room for everyone.
#[tauri::command]
pub fn together_end(app: AppHandle) {
    app.state::<crate::together::TogetherService>().client.end();
}

#[tauri::command]
pub fn together_kick(app: AppHandle, member_id: String) {
    crate::together::send(&app, &melo_together::Control::Kick { member_id });
}

#[tauri::command]
pub fn together_make_host(app: AppHandle, member_id: String) {
    crate::together::send(&app, &melo_together::Control::SetHost { member_id });
}

#[tauri::command]
pub fn together_set_guests_can_queue(app: AppHandle, enabled: bool) {
    crate::together::send(&app, &melo_together::Control::SetGuestsCanQueue(enabled));
}

/// The links to share for the current room: the web page and the in-app link.
#[derive(Debug, Serialize)]
pub struct TogetherLinks {
    pub web: String,
    pub app: String,
}

#[tauri::command]
pub fn together_links(app: AppHandle) -> Option<TogetherLinks> {
    let state = app
        .state::<crate::together::TogetherService>()
        .client
        .state();
    let (code, server) = (state.code?, state.server?);
    Some(TogetherLinks {
        web: melo_together::invite::web_url(&code, &server),
        app: melo_together::invite::app_url(&code, &server),
    })
}

fn parse_invite(text: &str) -> melo_together::Result<melo_together::RoomInvite> {
    melo_together::invite::parse(text).ok_or_else(|| melo_together::Error::Refused {
        code: "bad_invite".into(),
        message: "That isn't a room code or a Melo Together link.".into(),
        status: 0,
    })
}

// ------------------------------------------------------------------------------ Scrobbling --

#[tauri::command]
pub fn scrobble_services() -> Vec<crate::scrobble::ServiceView> {
    crate::scrobble::Scrobbler::services()
}

#[tauri::command]
pub fn scrobble_accounts(app: AppHandle) -> Vec<crate::scrobble::AccountView> {
    app.state::<crate::scrobble::Scrobbler>().views()
}

/// Opens Last.fm's or Libre.fm's page to allow Melo; the account appears once allowed.
#[tauri::command]
pub async fn scrobble_web_sign_in(
    app: AppHandle,
    service: melo_scrobble::Service,
    api_key: Option<String>,
    api_secret: Option<String>,
) -> CommandResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<crate::scrobble::Scrobbler>().web_sign_in(
            &app,
            service,
            api_key.as_deref().unwrap_or_default(),
            api_secret.as_deref().unwrap_or_default(),
        )
    })
    .await
    .map_err(|_| CommandError::Stopped)?
    .map_err(CommandError::Message)
}

/// Connects ListenBrainz with the person's token. Returns their ListenBrainz name.
#[tauri::command]
pub async fn scrobble_listenbrainz(app: AppHandle, token: String) -> CommandResult<String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<crate::scrobble::Scrobbler>()
            .connect_listenbrainz(&app, &token)
    })
    .await
    .map_err(|_| CommandError::Stopped)?
    .map_err(CommandError::Message)
}

#[tauri::command]
pub fn scrobble_set_enabled(app: AppHandle, service: melo_scrobble::Service, enabled: bool) {
    app.state::<crate::scrobble::Scrobbler>()
        .set_enabled(&app, service, enabled);
}

#[tauri::command]
pub fn scrobble_sign_out(app: AppHandle, service: melo_scrobble::Service) {
    app.state::<crate::scrobble::Scrobbler>()
        .sign_out(&app, service);
}

// ------------------------------------------------------------------------------- Downloads --

#[tauri::command]
pub fn downloads_list(state: State<'_, AppState>) -> CommandResult<Vec<melo_models::Download>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.downloads()?)
}

/// Saves YouTube Music songs to play without the network. Returns how many were new.
#[tauri::command]
pub fn download_youtube(app: AppHandle, songs: Vec<YouTubeSong>) -> usize {
    let jobs = songs
        .iter()
        .filter(|s| melo_youtube::is_video_id(&s.video_id))
        .map(crate::downloads::from_youtube)
        .collect();
    app.state::<crate::downloads::DownloadService>()
        .queue(&app, jobs)
}

/// Saves Spotify songs, through their YouTube Music match. Returns how many were new.
#[tauri::command]
pub fn download_spotify(app: AppHandle, songs: Vec<SpotifySong>) -> usize {
    let jobs = songs
        .iter()
        .filter(|s| s.uri.starts_with("spotify:track:"))
        .map(crate::downloads::from_spotify)
        .collect();
    app.state::<crate::downloads::DownloadService>()
        .queue(&app, jobs)
}

#[tauri::command]
pub fn download_remove(app: AppHandle, id: String) {
    crate::downloads::remove(&app, &id);
}

/// Asks again for a download that failed.
#[tauri::command]
pub fn download_retry(app: AppHandle, state: State<'_, AppState>, id: String) -> CommandResult<()> {
    let found = state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .download(&id)?;
    if let Some(d) = found {
        app.state::<crate::downloads::DownloadService>()
            .queue(&app, vec![d]);
    }
    Ok(())
}

/// Plays saved songs from `start`.
#[tauri::command]
pub fn downloads_play(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    start: usize,
    action: YouTubeAction,
) -> CommandResult<()> {
    let all = state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .downloads()?;
    let start_id = ids.get(start).cloned();
    let picked: Vec<&melo_models::Download> = ids
        .iter()
        .filter_map(|id| all.iter().find(|d| &d.id == id))
        .collect();
    let tracks: Vec<Track> = picked
        .iter()
        .filter_map(|d| crate::downloads::track_of(d))
        .collect();
    let start = start_id
        .and_then(|id| {
            picked
                .iter()
                .filter(|d| d.path.is_some())
                .position(|d| d.id == id)
        })
        .unwrap_or(0);
    hand_to_player(&app, tracks, start, action);
    Ok(())
}

// --------------------------------------------------------------------------------- Backups --

/// The sections of the last backup restored here that only Melo for Android uses, written
/// back in the next backup so nothing is lost on the way from a phone and back.
fn kept_backup_path(app: &AppHandle) -> std::path::PathBuf {
    app.state::<AppState>()
        .paths
        .data_dir
        .join("android-backup.json")
}

/// Asks where to save, then writes a backup Melo for Android can restore.
/// Returns where it was saved, or `None` if the user cancelled.
#[tauri::command]
pub async fn backup_export(app: AppHandle) -> CommandResult<Option<String>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Back up Melo")
                .set_file_name("melo-backup.json")
                .add_filter("Melo backup", &["json"])
                .blocking_save_file()
        })
        .await
        .ok()
        .flatten()
    };
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let settings = app
        .state::<AppState>()
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .settings()?;
    let mut kept: Option<serde_json::Map<String, serde_json::Value>> =
        std::fs::read_to_string(kept_backup_path(&app))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());
    // This computer's add-ons, in the shape Melo for Android keeps them.
    let addons = app.state::<crate::addons::AddonService>().all();
    if let Ok(list) = serde_json::to_value(&addons) {
        kept.get_or_insert_with(Default::default)
            .insert("addons".into(), list);
    }
    let content = melo_backup::export(&settings, kept.as_ref());
    std::fs::write(&path, content)
        .map_err(|e| CommandError::Message(format!("Could not save the backup: {e}")))?;
    info!("backup saved");
    Ok(Some(path.display().to_string()))
}

/// Asks where to save a picture made in the window (a lyric card), a PNG in the request's body,
/// and saves it. The suggested name comes percent-encoded in `x-name`. False when cancelled.
#[tauri::command]
pub async fn save_picture(app: AppHandle, request: tauri::ipc::Request<'_>) -> CommandResult<bool> {
    use tauri_plugin_dialog::DialogExt;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(CommandError::Message("no picture was sent".into()));
    };
    if !bytes.starts_with(b"\x89PNG") {
        return Err(CommandError::Message("that is not a PNG picture".into()));
    }
    let bytes = bytes.clone();
    let name = request
        .headers()
        .get("x-name")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| tauri::Url::parse(&format!("https://melo.invalid/?n={v}")).ok())
        .and_then(|u| u.query_pairs().next().map(|(_, n)| n.into_owned()))
        .unwrap_or_else(|| "melo-lyrics.png".into());
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Save the picture")
            .set_file_name(name)
            .add_filter("PNG picture", &["png"])
            .blocking_save_file()
    })
    .await
    .map_err(|_| CommandError::Stopped)?;
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(false);
    };
    std::fs::write(&path, bytes)
        .map_err(|e| CommandError::Message(format!("could not write the file: {e}")))?;
    Ok(true)
}

/// Asks for a backup from either app and restores it. Returns the settings now in use, or
/// `None` if the user cancelled.
#[tauri::command]
pub async fn backup_import(app: AppHandle) -> CommandResult<Option<Settings>> {
    use tauri_plugin_dialog::DialogExt;
    let picked = {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app.dialog()
                .file()
                .set_title("Restore a Melo backup")
                .add_filter("Melo backup", &["json"])
                .blocking_pick_file()
        })
        .await
        .ok()
        .flatten()
    };
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(None);
    };
    let content = std::fs::read_to_string(&path)
        .map_err(|e| CommandError::Message(format!("Could not read the backup: {e}")))?;
    let current = app
        .state::<AppState>()
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .settings()?;
    let restored = melo_backup::restore(&content, &current)
        .map_err(|e| CommandError::Message(e.to_string()))?;
    if let Some(list) = restored
        .kept
        .get("addons")
        .and_then(|v| serde_json::from_value::<Vec<melo_addons::Addon>>(v.clone()).ok())
    {
        app.state::<crate::addons::AddonService>()
            .replace_all(&app, list);
    }
    // Add-on addresses can hold tokens; they live in the encrypted add-on store, not here.
    let mut kept_sections = restored.kept.clone();
    kept_sections.remove("addons");
    let kept = serde_json::to_string(&kept_sections).unwrap_or_default();
    if let Err(e) = std::fs::write(kept_backup_path(&app), kept) {
        warn!(error = %e, "could not keep the phone's backup sections");
    }
    info!("backup restored");
    let state = app.state::<AppState>();
    save_settings(app.clone(), state, restored.settings).map(Some)
}

// ------------------------------------------------------------------------- Mini-player, keys --

/// Opens the mini-player in place of the main window, or with `open` false, goes back.
/// Async so it runs off the main thread: on Windows, building a window from a command
/// that runs on the main thread deadlocks the new webview, which then stays blank.
#[tauri::command]
pub async fn mini_player(app: AppHandle, open: bool) {
    if open {
        crate::mini::open(&app);
    } else {
        crate::mini::close(&app);
    }
}

/// The desktop lyrics as they are now.
#[tauri::command]
pub fn desktop_lyrics(app: AppHandle) -> crate::desktop_lyrics::DesktopLyrics {
    crate::desktop_lyrics::get(&app)
}

/// Changes the desktop lyrics. Async for the same reason as `mini_player`.
#[tauri::command]
pub async fn change_desktop_lyrics(
    app: AppHandle,
    change: crate::desktop_lyrics::Change,
) -> crate::desktop_lyrics::DesktopLyrics {
    crate::desktop_lyrics::change(&app, change)
}

/// Keeps where the desktop lyrics were dragged to.
#[tauri::command]
pub fn desktop_lyrics_moved(app: AppHandle) {
    crate::desktop_lyrics::moved(&app);
}

/// The mini-player's style.
#[tauri::command]
pub fn mini_style(app: AppHandle) -> crate::mini::MiniStyle {
    crate::mini::style(&app)
}

/// Keeps the mini-player's style and, when it is open, fits its window to it.
#[tauri::command]
pub fn set_mini_style(app: AppHandle, style: crate::mini::MiniStyle) -> CommandResult<()> {
    app.state::<AppState>()
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .put_cached("app", crate::mini::STYLE_KEY, &style)?;
    crate::mini::fit(&app, style);
    Ok(())
}

/// Hotkeys that could not be taken, by action, with the reason.
#[tauri::command]
pub fn hotkey_problems(app: AppHandle) -> std::collections::BTreeMap<String, String> {
    app.try_state::<crate::hotkeys::Hotkeys>()
        .map(|h| h.problems())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------- Add-ons --

#[tauri::command]
pub fn addons_list(app: AppHandle) -> Vec<crate::addons::AddonView> {
    app.state::<crate::addons::AddonService>().views()
}

/// Asks the add-on at `url` what it is and adds it. Slow: it waits for the add-on.
#[tauri::command]
pub async fn addon_add(app: AppHandle, url: String) -> CommandResult<crate::addons::AddonView> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<crate::addons::AddonService>().add(&app, &url)
    })
    .await
    .map_err(|_| CommandError::Stopped)?
    .map_err(CommandError::Message)
}

#[tauri::command]
pub fn addon_remove(app: AppHandle, id: String) {
    app.state::<crate::addons::AddonService>().remove(&app, &id);
}

#[tauri::command]
pub fn addon_set_enabled(app: AppHandle, id: String, enabled: bool) {
    app.state::<crate::addons::AddonService>()
        .set_enabled(&app, &id, enabled);
}

#[tauri::command]
pub fn addon_set_quality(app: AppHandle, id: String, value: Option<String>) {
    app.state::<crate::addons::AddonService>()
        .set_quality(&app, &id, value);
}

/// Moves an add-on one place up (-1) or down (1).
#[tauri::command]
pub fn addon_move(app: AppHandle, id: String, by: i32) {
    app.state::<crate::addons::AddonService>()
        .shift(&app, &id, by);
}

/// Searches every enabled add-on. Slow: add-ons look things up themselves.
#[tauri::command]
pub async fn addon_search(
    app: AppHandle,
    query: String,
) -> CommandResult<Vec<crate::addons::AddonRow>> {
    if app.state::<AppState>().settings().offline_mode {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let quality = app.state::<AppState>().settings().stream_quality;
        app.state::<crate::addons::AddonService>()
            .search(&query, quality)
    })
    .await
    .map_err(|_| CommandError::Stopped)
}

/// Plays or queues songs from the add-ons' search; each file is fetched just before its turn.
#[tauri::command]
pub fn addon_play(
    app: AppHandle,
    rows: Vec<crate::addons::AddonRow>,
    start: Option<usize>,
    action: YouTubeAction,
) {
    let tracks = rows.iter().map(crate::addons::track_of).collect();
    hand_to_player(&app, tracks, start.unwrap_or(0), action);
}

// Pins and the play log.

/// Tells every window the pins changed, so the sidebar and Home show the new list.
fn pins_changed<R: Runtime>(app: &AppHandle<R>) {
    use tauri::Emitter;
    let _ = app.emit("pins://changed", ());
}

#[tauri::command]
pub fn pins(state: State<'_, AppState>) -> CommandResult<Vec<melo_library::Pin>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.pins()?)
}

#[tauri::command]
pub fn pin<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    key: String,
    item: serde_json::Value,
) -> CommandResult<()> {
    state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .pin(&key, &item)?;
    pins_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn unpin<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    key: String,
) -> CommandResult<()> {
    state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .unpin(&key)?;
    pins_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn move_pin<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    key: String,
    to: usize,
) -> CommandResult<()> {
    state
        .db
        .lock()
        .map_err(|_| CommandError::Poisoned)?
        .move_pin(&key, to)?;
    pins_changed(&app);
    Ok(())
}

/// The songs played lately, each once, newest first.
#[tauri::command]
pub fn recent_plays(
    state: State<'_, AppState>,
    limit: usize,
) -> CommandResult<Vec<melo_library::Play>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.recent_plays(limit.min(500))?)
}

/// The songs played most often.
#[tauri::command]
pub fn most_played(
    state: State<'_, AppState>,
    limit: usize,
) -> CommandResult<Vec<melo_library::Play>> {
    let db = state.db.lock().map_err(|_| CommandError::Poisoned)?;
    Ok(db.most_played(limit.min(500))?)
}
