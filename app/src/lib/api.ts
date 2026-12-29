import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { miniStyleOf, type MiniStyle } from "./mini";
import { DESKTOP_LYRICS, type DesktopLyrics } from "./desktop-lyrics";
import {
  defaultSettings,
  emptyPlayerState,
  type AccountProblem,
  type Album,
  type PlaylistChoice,
  type PlaylistEntry,
  type RemovalNews,
  type YouTubePrivacy,
  type AppInfo,
  type BetaStatus,
  type CrashInfo,
  type Lyrics,
  type LyricsCandidate,
  type MeloLink,
  type Pin,
  type PinItem,
  type Play,
  type UpdateChannel,
  type UpdateInfo,
  type UpdateState,
  type Folder,
  type PlayerState,
  type QueueView,
  type SimilarView,
  type Repeat,
  type ScanProgress,
  type Settings,
  type Track,
  type DownloadProgress,
  type SpotifyPlaylist,
  type SpotifyPlaylistPage,
  type SpotifySearch,
  type SpotifySession,
  type SpotifySignIn,
  type SpotifySong,
  type LikeAnswer,
  type YouTubeAccount,
  type YouTubeAction,
  type YouTubeBrowse,
  type YouTubeMore,
  type YouTubePage,
  type YouTubeSearchFilter,
  type YouTubeSession,
  type YouTubeSong,
  emptyRoom,
  type RoomEndReason,
  type RoomListing,
  type RoomNotice,
  type RoomPreview,
  type RoomState,
  type TogetherLinks,
  type ScrobbleAccount,
  type ScrobbleService,
  type ScrobbleServiceInfo,
  type Download,
  type SavingProgress,
  type HotkeyAction,
  type AddonRow,
  type AddonView,
} from "./types";
import {
  demo,
  demoAlbums,
  demoCover,
  demoCoverColour,
  demoFolders,
  demoLyrics,
  demoPins,
  demoPlayerState,
  demoQueue,
  demoSettings,
  demoTracks,
} from "./demo";

// Outside Tauri (plain `npm run dev` in a browser) the UI still runs, with
// settings kept in memory, so screens can be built without the Rust side.
let browserSettings: Settings = demoSettings({ ...defaultSettings });

export async function getSettings(): Promise<Settings> {
  if (!isTauri()) return { ...browserSettings };
  return invoke<Settings>("get_settings");
}

/** Lets sound settings be heard while a slider moves, without saving them. */
export async function previewSound(settings: Settings): Promise<void> {
  if (isTauri()) await invoke("preview_sound", { settings });
}

export async function saveSettings(settings: Settings): Promise<Settings> {
  if (!isTauri()) {
    browserSettings = { ...settings };
    return { ...browserSettings };
  }
  return invoke<Settings>("save_settings", { settings });
}

/** The accent colour the system uses, as `#rrggbb`, or `null` where there is none. */
export async function systemAccent(): Promise<string | null> {
  if (!isTauri()) return "#0078d4";
  return invoke<string | null>("system_accent");
}

export async function getAppInfo(): Promise<AppInfo | null> {
  if (!isTauri()) return null;
  return invoke<AppInfo>("app_info");
}

// Library. Outside Tauri the library is empty.

export async function libraryFolders(): Promise<Folder[]> {
  return isTauri() ? invoke<Folder[]>("library_folders") : demo ? demoFolders : [];
}

/** Asks for a folder and starts scanning it. `null` if the user cancelled. */
export async function addLibraryFolder(): Promise<Folder | null> {
  return isTauri() ? invoke<Folder | null>("add_library_folder") : null;
}

export async function removeLibraryFolder(id: number): Promise<void> {
  if (isTauri()) await invoke("remove_library_folder", { id });
}

export async function rescanLibrary(): Promise<void> {
  if (isTauri()) await invoke("rescan_library");
}

export async function libraryAlbums(): Promise<Album[]> {
  return isTauri() ? invoke<Album[]>("library_albums") : demo ? demoAlbums : [];
}

export async function albumTracks(albumId: number): Promise<Track[]> {
  return isTauri()
    ? invoke<Track[]>("album_tracks", { albumId })
    : demo
      ? demoTracks.filter((t) => t.album_id === albumId)
      : [];
}

export async function libraryTracks(): Promise<Track[]> {
  return isTauri() ? invoke<Track[]>("library_tracks") : demo ? demoTracks : [];
}

/** The URL of a cover from the cache. */
export function artUrl(art: string | null | undefined): string | null {
  if (!isTauri()) return demoCover(art);
  if (!art) return null;
  return convertFileSrc(art, "melo-art");
}

export function onScanProgress(
  handler: (p: ScanProgress) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<ScanProgress>("library://scan", (e) => handler(e.payload))
    : noop();
}

export function onLibraryChanged(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("library://changed", () => handler()) : noop();
}

// Player

export async function playerState(): Promise<PlayerState> {
  return isTauri()
    ? invoke<PlayerState>("player_state")
    : demo
      ? { ...demoPlayerState }
      : { ...emptyPlayerState };
}

export async function playerQueue(): Promise<QueueView> {
  return isTauri()
    ? invoke<QueueView>("player_queue")
    : demo
      ? demoQueue
      : { tracks: [], own: 0, index: null };
}

export async function similarSongs(): Promise<SimilarView> {
  return isTauri() ? invoke<SimilarView>("similar_songs") : { status: "waiting", like: null };
}

function call(cmd: string, args?: Record<string, unknown>): Promise<void> {
  return isTauri() ? invoke<void>(cmd, args) : Promise.resolve();
}

export const player = {
  playTracks: (ids: number[], start: number) =>
    call("play_tracks", { ids, start }),
  playAlbum: (albumId: number, start: number) =>
    call("play_album", { albumId, start }),
  enqueue: (ids: number[]) => call("enqueue", { ids }),
  playNext: (ids: number[]) => call("play_next", { ids }),
  remove: (index: number) => call("remove_from_queue", { index }),
  move: (from: number, to: number) => call("move_in_queue", { from, to }),
  clear: () => call("clear_queue"),
  /** Moves a similar song to the end of the listener's own. */
  keep: (index: number) => call("keep_similar", { index }),
  jump: (index: number) => call("jump_to", { index }),
  toggle: () => call("toggle_play"),
  next: () => call("next_track"),
  previous: () => call("previous_track"),
  seek: (positionMs: number) =>
    call("seek", { positionMs: Math.round(positionMs) }),
  setVolume: (volume: number, save: boolean) =>
    call("set_volume", { volume, save }),
  setShuffle: (on: boolean) => call("set_shuffle", { on }),
  setRepeat: (repeat: Repeat) => call("set_repeat", { repeat }),
  /** Pause after `minutes`, or stop at the end of the song; neither cancels the timer. */
  sleep: (minutes: number | null, endOfTrack = false) =>
    call("set_sleep_timer", { minutes, endOfTrack }),
};

// Lyrics and covers

export async function lyrics(track: Track): Promise<Lyrics | null> {
  if (isTauri()) return invoke<Lyrics | null>("lyrics", { track });
  const chosen = demoChoices.get(demoKey(track));
  return chosen !== undefined ? chosen : demo ? demoLyrics : null;
}

/** Every set of lyrics that may be this song's; other names search under those instead. */
export async function lyricsCandidates(track: Track, title?: string, artist?: string): Promise<LyricsCandidate[]> {
  if (isTauri()) return invoke<LyricsCandidate[]>("lyrics_candidates", { track, title: title ?? null, artist: artist ?? null });
  if (!demo) return [];
  const plain = { ...demoLyrics, synced: [], credit: null };
  return [
    { id: "demo:1", title: track.title, artist: track.artist, album: track.album, duration_ms: track.duration_ms, lyrics: demoLyrics },
    { id: "demo:2", title: `${track.title} (Live)`, artist: track.artist, album: null, duration_ms: track.duration_ms + 21_000, lyrics: demoLyrics },
    { id: "demo:3", title: track.title, artist: track.artist, album: null, duration_ms: 0, lyrics: plain },
  ];
}

const demoChoices = new Map<string, Lyrics | null>();
const demoOffsets = new Map<string, number>();
const demoKey = (t: Track) => t.video_id ?? String(t.id);

/** Keeps these lyrics for the song from now on; `null` goes back to finding them. */
export async function chooseLyrics(track: Track, lyrics: Lyrics | null): Promise<void> {
  if (isTauri()) return invoke("choose_lyrics", { track, lyrics });
  demoChoices.set(demoKey(track), lyrics);
}

/** Lyrics from the text of a file the listener picked (LRC or plain). */
export async function lyricsFromText(text: string): Promise<Lyrics> {
  if (isTauri()) return invoke<Lyrics>("lyrics_from_text", { text });
  const synced = [...text.matchAll(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)$/gm)].map((m) => ({
    start_ms: Math.round((Number(m[1]) * 60 + Number(m[2])) * 1000),
    text: (m[3] ?? "").trim(),
  }));
  return { source: "file", synced, plain: text, instrumental: false, credit: "From a file you picked" };
}

/** How far the listener moved this song's lyrics, in ms; positive shows them later. */
export async function lyricsOffset(track: Track): Promise<number> {
  return isTauri() ? invoke<number>("lyrics_offset", { track }) : (demoOffsets.get(demoKey(track)) ?? 0);
}

export async function setLyricsOffset(track: Track, ms: number): Promise<void> {
  if (isTauri()) return invoke("set_lyrics_offset", { track, ms });
  demoOffsets.set(demoKey(track), ms);
}

/** A cover on the web, fetched by the app so its colours can be read; `null` if it cannot be. */
export async function coverImage(url: string): Promise<Blob | null> {
  if (!isTauri()) return null;
  try {
    const bytes = await invoke<ArrayBuffer>("cover_image", { url });
    return new Blob([bytes]);
  } catch {
    return null;
  }
}

/** Asks where to save a PNG and saves it. False when it was cancelled. */
export async function savePicture(picture: Blob, name: string): Promise<boolean> {
  if (!isTauri()) {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(picture);
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 10_000);
    return true;
  }
  return invoke<boolean>("save_picture", new Uint8Array(await picture.arrayBuffer()), {
    headers: { "x-name": encodeURIComponent(name) },
  });
}

const reportedCovers = new Set<string>();
/** Notes a cover that did not load in the log, once per address. */
export function reportCoverFailure(url: string): void {
  if (!isTauri() || reportedCovers.has(url)) return;
  reportedCovers.add(url);
  void invoke("cover_failed", { url }).catch(() => {});
}

/** The colour that stands for a cover in the art cache, as `#rrggbb`. */
export async function coverColour(art: string): Promise<string | null> {
  return isTauri() ? invoke<string | null>("cover_colour", { art }) : demo ? demoCoverColour(art) : null;
}

// Crash reports, logs, updates and links

export async function crashReport(): Promise<CrashInfo | null> {
  return isTauri() ? invoke<CrashInfo | null>("crash_report") : null;
}

export async function dismissCrash(at: number): Promise<void> {
  if (isTauri()) await invoke("dismiss_crash", { at });
}

/** Asks where to save and zips the logs there. The path, or `null` if cancelled. */
export async function exportLogs(): Promise<string | null> {
  return isTauri() ? invoke<string | null>("export_logs") : null;
}

export async function checkUpdate(): Promise<UpdateState> {
  return isTauri()
    ? invoke<UpdateState>("check_update")
    : { configured: false, available: null };
}

export async function installUpdate(): Promise<void> {
  if (isTauri()) await invoke("install_update");
}

/** The notes of the update that just installed this version, once. */
export async function whatsNew(): Promise<UpdateInfo | null> {
  return isTauri() ? invoke<UpdateInfo | null>("whats_new") : null;
}

export async function betaStatus(): Promise<BetaStatus> {
  return isTauri()
    ? invoke<BetaStatus>("beta_status")
    : { offered: false, joined: false, prerelease: false };
}

/** Joins the private beta with a code. Returns the settings as stored. */
export async function joinBeta(code: string): Promise<Settings> {
  return invoke<Settings>("join_beta", { code });
}

export async function setUpdateChannel(channel: UpdateChannel): Promise<Settings> {
  return invoke<Settings>("set_update_channel", { channel });
}

/** The newest stable version to go back to from a beta, ready to install. */
export async function findStableToGoBack(): Promise<UpdateInfo | null> {
  return isTauri() ? invoke<UpdateInfo | null>("find_stable_to_go_back") : null;
}

export function onUpdate(
  handler: (u: UpdateInfo) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<UpdateInfo>("app://update", (e) => handler(e.payload))
    : noop();
}

export function onLink(handler: (l: MeloLink) => void): Promise<UnlistenFn> {
  return isTauri()
    ? listen<MeloLink>("app://link", (e) => handler(e.payload))
    : noop();
}

export function onPlayerState(
  handler: (s: PlayerState) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<PlayerState>("player://state", (e) => handler(e.payload))
    : noop();
}

export function onPlayerQueue(
  handler: (q: QueueView) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<QueueView>("player://queue", (e) => handler(e.payload))
    : noop();
}

export function onSimilarSongs(
  handler: (s: SimilarView) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<SimilarView>("player://similar", (e) => handler(e.payload))
    : noop();
}

export function onPlayerPosition(
  handler: (ms: number) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<number>("player://position", (e) => handler(e.payload))
    : noop();
}

// YouTube Music. Outside Tauri there are no results.

const emptyMore: YouTubeMore = { shelves: [], items: [], continuation: null };

let onRead: (found: YouTubePage | YouTubeMore, asked: number) => void = () => {};

/** Hears about every page and list as it comes in, with when it was asked for. */
export function onSongsRead(handler: typeof onRead) {
  onRead = handler;
}

async function reading<T extends YouTubePage | YouTubeMore>(ask: Promise<T>): Promise<T> {
  const asked = Date.now();
  const found = await ask;
  onRead(found, asked);
  return found;
}

export async function youtubeSearch(
  query: string,
  filter: YouTubeSearchFilter | null,
): Promise<YouTubeMore> {
  return isTauri()
    ? reading(invoke<YouTubeMore>("youtube_search", { query, filter }))
    : emptyMore;
}

/** Likes a song, or takes the like away. How it went comes to `onYouTubeLike`. */
export async function youtubeLike(videoId: string, liked: boolean): Promise<void> {
  if (isTauri()) await invoke("youtube_like", { videoId, liked });
}

/** Whether the account likes a song; null when YouTube Music doesn't say. */
export async function youtubeLiked(videoId: string): Promise<boolean | null> {
  return isTauri() ? invoke<boolean | null>("youtube_liked", { videoId }) : null;
}

export function onYouTubeLike(handler: (answer: LikeAnswer) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<LikeAnswer>("youtube://like", (e) => handler(e.payload)) : noop();
}

/** Why a change to the account failed, from what its command threw. */
export function accountProblem(e: unknown): AccountProblem {
  return e === "signed_out" || e === "refused" ? e : "no_answer";
}

/** The playlists a song can be added to, last used first. */
export async function playlistChoices(videoId: string): Promise<PlaylistChoice[]> {
  return isTauri() ? invoke<PlaylistChoice[]>("playlist_choices", { videoId }) : [];
}

/** Adds a song. Gives the new row's own id, when YouTube Music says it. */
export async function playlistAdd(playlistId: string, videoId: string): Promise<string | null> {
  return isTauri() ? invoke<string | null>("playlist_add", { playlistId, videoId }) : null;
}

/** Makes a playlist; `added` is null when no song was to go in. */
export async function playlistCreate(
  name: string,
  privacy: YouTubePrivacy,
  videoId: string | null,
): Promise<{ playlist_id: string; added: boolean | null }> {
  if (!isTauri()) return { playlist_id: "PLdemo", added: videoId ? true : null };
  return invoke("playlist_create", { name, privacy, videoId });
}

export async function playlistRename(playlistId: string, name: string): Promise<void> {
  if (isTauri()) await invoke("playlist_rename", { playlistId, name });
}

export async function playlistDelete(playlistId: string): Promise<void> {
  if (isTauri()) await invoke("playlist_delete", { playlistId });
}

/** Leaves a row out and waits: `playlistKeep` undoes it, `playlistSendRemoval` sends it. */
export async function playlistHoldRemoval(entry: PlaylistEntry): Promise<void> {
  if (isTauri()) await invoke("playlist_hold_removal", { entry });
}

/** False when the removal has been sent already. */
export async function playlistKeep(entry: PlaylistEntry): Promise<boolean> {
  return isTauri() ? invoke<boolean>("playlist_keep", { entry }) : true;
}

export async function playlistSendRemoval(entry: PlaylistEntry): Promise<void> {
  if (isTauri()) await invoke("playlist_send_removal", { entry });
}

/** Takes a row out at once. */
export async function playlistRemove(entry: PlaylistEntry): Promise<void> {
  if (isTauri()) await invoke("playlist_remove", { entry });
}

export function onPlaylistRemoval(handler: (news: RemovalNews) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<RemovalNews>("youtube://removal", (e) => handler(e.payload)) : noop();
}

export async function youtubeSuggestions(input: string): Promise<string[]> {
  return isTauri() ? invoke<string[]>("youtube_suggestions", { input }) : [];
}

export async function youtubeBrowse(page: YouTubeBrowse): Promise<YouTubePage> {
  if (!isTauri())
    return {
      kind: "other",
      header: null,
      chips: [],
      shelves: [],
      continuation: null,
    };
  return reading(invoke<YouTubePage>("youtube_browse", { page }));
}

/** The rest of a long list, from a token a search or a page gave. */
export async function youtubeMore(
  from: "search" | "browse",
  token: string,
): Promise<YouTubeMore> {
  return isTauri()
    ? reading(invoke<YouTubeMore>("youtube_more", { from, token }))
    : emptyMore;
}

/** Plays or queues songs. Each is fetched just before its turn. */
export async function youtubePlay(
  songs: YouTubeSong[],
  action: YouTubeAction,
  start = 0,
): Promise<number | null> {
  return isTauri() ? invoke<number | null>("youtube_play", { songs, start, action }) : null;
}

/** Adds more of a list to the queue `youtubePlay` gave. False when that queue is gone. */
export async function youtubePlayRest(filling: number, songs: YouTubeSong[]): Promise<boolean> {
  return isTauri() ? invoke<boolean>("youtube_play_rest", { filling, songs }) : false;
}

/** The rest of a playlist that is playing couldn't be loaded. */
export function onYouTubeRestFailed(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("youtube://rest-failed", () => handler()) : noop();
}

/** Plays or queues a whole album or playlist. */
export async function youtubePlayPlaylist(
  playlistId: string,
  action: YouTubeAction,
  shuffle = false,
): Promise<void> {
  if (isTauri())
    await invoke("youtube_play_playlist", { playlistId, action, shuffle });
}

/** Plays the song, then songs like it. */
export async function youtubeRadio(song: YouTubeSong): Promise<void> {
  if (isTauri()) await invoke("youtube_radio", { song });
}

/** Plays a song known only by its id, then songs like it. */
export async function youtubePlayId(videoId: string): Promise<void> {
  if (isTauri()) await invoke("youtube_play_id", { videoId });
}

export async function youtubeSession(): Promise<YouTubeSession> {
  return isTauri()
    ? invoke<YouTubeSession>("youtube_session")
    : { signed_in: false, account: null };
}

/** Opens Google's sign-in page in its own window. */
export async function youtubeSignIn(): Promise<void> {
  if (isTauri()) await invoke("youtube_sign_in");
}

export async function youtubeSignOut(): Promise<void> {
  if (isTauri()) await invoke("youtube_sign_out");
}

export async function youtubeAccounts(): Promise<YouTubeAccount[]> {
  return isTauri() ? invoke<YouTubeAccount[]>("youtube_accounts") : [];
}

export async function youtubeUseAccount(
  account: YouTubeAccount,
): Promise<YouTubeSession> {
  return isTauri()
    ? invoke<YouTubeSession>("youtube_use_account", { account })
    : { signed_in: false, account: null };
}

/** Sent when the sign-in window has finished signing in. */
export function onYouTubeSession(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("youtube://session", () => handler()) : noop();
}

/** Sent when Google turned the sign-in away; its window has closed by then. */
export function onYouTubeRefused(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("youtube://sign-in-refused", () => handler()) : noop();
}

export function onYouTubeDownload(
  handler: (p: DownloadProgress) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<DownloadProgress>("youtube://download", (e) => handler(e.payload))
    : noop();
}

function noop(): Promise<UnlistenFn> {
  return Promise.resolve(() => {});
}

// Spotify. Its songs play through their match on YouTube Music.

const signedOutOfSpotify: SpotifySession = { signed_in: false, username: null, display_name: null };

export async function spotifySession(): Promise<SpotifySession> {
  return isTauri()
    ? invoke<SpotifySession>("spotify_session")
    : { ...signedOutOfSpotify };
}

/** Asks Spotify to email a sign-in code to this address. */
export async function spotifySignIn(email: string): Promise<SpotifySignIn> {
  if (!isTauri()) throw new Error("Signing in needs the Melo app");
  return invoke<SpotifySignIn>("spotify_sign_in", { email });
}

export async function spotifyEnterCode(code: string): Promise<SpotifySignIn> {
  if (!isTauri()) throw new Error("Signing in needs the Melo app");
  return invoke<SpotifySignIn>("spotify_enter_code", { code });
}

export async function spotifySignOut(): Promise<void> {
  if (isTauri()) await invoke("spotify_sign_out");
}

export async function spotifyLiked(): Promise<SpotifySong[]> {
  return isTauri() ? invoke<SpotifySong[]>("spotify_liked") : [];
}

export async function spotifyPlaylists(): Promise<SpotifyPlaylist[]> {
  return isTauri() ? invoke<SpotifyPlaylist[]>("spotify_playlists") : [];
}

/** Part of a Spotify playlist, from its song number `from` on. */
export async function spotifyPlaylist(
  uri: string,
  from = 0,
): Promise<SpotifyPlaylistPage> {
  if (!isTauri()) throw new Error("Spotify needs the Melo app");
  return invoke<SpotifyPlaylistPage>("spotify_playlist", { uri, from });
}

export async function spotifySearch(query: string): Promise<SpotifySearch> {
  return isTauri()
    ? invoke<SpotifySearch>("spotify_search", { query })
    : { songs: [], playlists: [] };
}

/** Plays or queues Spotify songs, each matched on YouTube Music just before its turn. */
export async function spotifyPlay(
  songs: SpotifySong[],
  action: YouTubeAction,
  start = 0,
): Promise<number | null> {
  return isTauri() ? invoke<number | null>("spotify_play", { songs, start, action }) : null;
}

export async function spotifyPlayRest(filling: number, songs: SpotifySong[]): Promise<boolean> {
  return isTauri() ? invoke<boolean>("spotify_play_rest", { filling, songs }) : false;
}

// Melo Together. Outside Tauri there is no room.

const notInApp = () => Promise.reject(new Error("Melo Together needs the desktop app."));

export async function togetherState(): Promise<RoomState> {
  return isTauri() ? invoke<RoomState>("together_state") : { ...emptyRoom };
}

export async function togetherCreate(
  name: string,
  discoverable: boolean,
  guestsCanQueue: boolean,
): Promise<string> {
  if (!isTauri()) return notInApp();
  return invoke<string>("together_create", { name, discoverable, guestsCanQueue, maxMembers: null });
}

/** Joins by a code or a pasted link. */
export async function togetherJoin(invite: string): Promise<string> {
  if (!isTauri()) return notInApp();
  return invoke<string>("together_join", { invite });
}

export async function togetherPreview(invite: string): Promise<RoomPreview> {
  if (!isTauri()) return notInApp();
  return invoke<RoomPreview>("together_preview", { invite });
}

export async function togetherRooms(): Promise<RoomListing[]> {
  return isTauri() ? invoke<RoomListing[]>("together_rooms") : [];
}

export async function togetherLeave(handTo: string | null = null): Promise<void> {
  if (isTauri()) await invoke("together_leave", { handTo });
}

export async function togetherEnd(): Promise<void> {
  if (isTauri()) await invoke("together_end");
}

export async function togetherKick(memberId: string): Promise<void> {
  if (isTauri()) await invoke("together_kick", { memberId });
}

export async function togetherMakeHost(memberId: string): Promise<void> {
  if (isTauri()) await invoke("together_make_host", { memberId });
}

export async function togetherSetGuestsCanQueue(enabled: boolean): Promise<void> {
  if (isTauri()) await invoke("together_set_guests_can_queue", { enabled });
}

export async function togetherLinks(): Promise<TogetherLinks | null> {
  return isTauri() ? invoke<TogetherLinks | null>("together_links") : null;
}

export function onTogetherState(handler: (s: RoomState) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<RoomState>("together://state", (e) => handler(e.payload)) : noop();
}

export function onTogetherNotice(handler: (n: RoomNotice) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<RoomNotice>("together://notice", (e) => handler(e.payload)) : noop();
}

export function onTogetherEnded(handler: (r: RoomEndReason) => void): Promise<UnlistenFn> {
  return isTauri()
    ? listen<RoomEndReason>("together://ended", (e) => handler(e.payload))
    : noop();
}

// Scrobbling.

export async function scrobbleServices(): Promise<ScrobbleServiceInfo[]> {
  return isTauri() ? invoke<ScrobbleServiceInfo[]>("scrobble_services") : [];
}

export async function scrobbleAccounts(): Promise<ScrobbleAccount[]> {
  return isTauri() ? invoke<ScrobbleAccount[]>("scrobble_accounts") : [];
}

/** Opens the service's page to allow Melo; the account shows up once allowed. */
export async function scrobbleWebSignIn(
  service: ScrobbleService,
  apiKey: string | null = null,
  apiSecret: string | null = null,
): Promise<void> {
  if (!isTauri()) return notInApp();
  await invoke("scrobble_web_sign_in", { service, apiKey, apiSecret });
}

export async function scrobbleListenBrainz(token: string): Promise<string> {
  if (!isTauri()) return notInApp();
  return invoke<string>("scrobble_listenbrainz", { token });
}

export async function scrobbleSetEnabled(service: ScrobbleService, enabled: boolean): Promise<void> {
  if (isTauri()) await invoke("scrobble_set_enabled", { service, enabled });
}

export async function scrobbleSignOut(service: ScrobbleService): Promise<void> {
  if (isTauri()) await invoke("scrobble_sign_out", { service });
}

export function onScrobbleAccounts(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("scrobble://accounts", () => handler()) : noop();
}

export function onScrobbleError(handler: (message: string) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<string>("scrobble://error", (e) => handler(e.payload)) : noop();
}

// Downloads. Outside Tauri there are none.

export async function downloadsList(): Promise<Download[]> {
  return isTauri() ? invoke<Download[]>("downloads_list") : [];
}

/** Saves YouTube Music songs. Returns how many were new. */
export async function downloadYouTube(songs: YouTubeSong[]): Promise<number> {
  return isTauri() ? invoke<number>("download_youtube", { songs }) : 0;
}

/** Saves Spotify songs through their YouTube Music match. Returns how many were new. */
export async function downloadSpotify(songs: SpotifySong[]): Promise<number> {
  return isTauri() ? invoke<number>("download_spotify", { songs }) : 0;
}

export async function downloadRemove(id: string): Promise<void> {
  if (isTauri()) await invoke("download_remove", { id });
}

export async function downloadRetry(id: string): Promise<void> {
  if (isTauri()) await invoke("download_retry", { id });
}

export async function downloadsPlay(
  ids: string[],
  start: number,
  action: YouTubeAction,
): Promise<void> {
  if (isTauri()) await invoke("downloads_play", { ids, start, action });
}

export function onDownloadsChanged(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("downloads://changed", () => handler()) : noop();
}

export function onSavingProgress(
  handler: (p: SavingProgress) => void,
): Promise<UnlistenFn> {
  return isTauri()
    ? listen<SavingProgress>("downloads://progress", (e) => handler(e.payload))
    : noop();
}

// Backups, in the format Melo for Android reads.

/** Asks where to save a backup. Returns where it went, or null if cancelled. */
export async function backupExport(): Promise<string | null> {
  return isTauri() ? invoke<string | null>("backup_export") : null;
}

/** Asks for a backup and restores it. Returns the settings now in use, or null if cancelled. */
export async function backupImport(): Promise<Settings | null> {
  return isTauri() ? invoke<Settings | null>("backup_import") : null;
}

// The mini-player and hotkeys.

/** Opens the mini-player in place of the main window, or with false, goes back. */
export async function miniPlayer(open: boolean): Promise<void> {
  if (isTauri()) await invoke("mini_player", { open });
}

/** The mini-player's style, kept apart from the settings: either window may change it. */
export async function getMiniStyle(): Promise<MiniStyle> {
  return miniStyleOf(isTauri() ? await invoke<string>("mini_style") : null);
}

/** Changes the mini-player's style, and its window's size when it is open. */
export async function setMiniStyle(style: MiniStyle): Promise<void> {
  if (isTauri()) await invoke("set_mini_style", { style });
}

/** The desktop lyrics, kept apart from the settings: their own window changes them too. */
export async function getDesktopLyrics(): Promise<DesktopLyrics> {
  return isTauri() ? invoke<DesktopLyrics>("desktop_lyrics") : { ...DESKTOP_LYRICS };
}

/** Changes what is given and leaves the rest; opens or closes the window to match. */
export async function changeDesktopLyrics(change: Partial<DesktopLyrics>): Promise<DesktopLyrics> {
  return isTauri() ? invoke<DesktopLyrics>("change_desktop_lyrics", { change }) : { ...DESKTOP_LYRICS, ...change };
}

export function onDesktopLyrics(handler: (now: DesktopLyrics) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<DesktopLyrics>("desktop-lyrics://changed", (e) => handler(e.payload)) : noop();
}

/** Keeps where the desktop lyrics were dragged to. */
export async function desktopLyricsMoved(): Promise<void> {
  if (isTauri()) await invoke("desktop_lyrics_moved");
}

/** Hotkeys that could not be taken, with the reason. */
export async function hotkeyProblems(): Promise<Partial<Record<HotkeyAction, string>>> {
  return isTauri() ? invoke("hotkey_problems") : {};
}

export function onHotkeysChanged(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("hotkeys://changed", () => handler()) : noop();
}

// Add-ons.

export async function addonsList(): Promise<AddonView[]> {
  return isTauri() ? invoke<AddonView[]>("addons_list") : [];
}

/** Asks the add-on at `url` what it is, and adds it. */
export async function addonAdd(url: string): Promise<AddonView> {
  if (!isTauri()) throw new Error("Add-ons need the desktop app.");
  return invoke<AddonView>("addon_add", { url });
}

export async function addonRemove(id: string): Promise<void> {
  if (isTauri()) await invoke("addon_remove", { id });
}

export async function addonSetEnabled(id: string, enabled: boolean): Promise<void> {
  if (isTauri()) await invoke("addon_set_enabled", { id, enabled });
}

export async function addonSetQuality(id: string, value: string | null): Promise<void> {
  if (isTauri()) await invoke("addon_set_quality", { id, value });
}

/** Moves an add-on one place up (-1) or down (1). */
export async function addonMove(id: string, by: number): Promise<void> {
  if (isTauri()) await invoke("addon_move", { id, by });
}

export async function addonSearch(query: string): Promise<AddonRow[]> {
  return isTauri() ? invoke<AddonRow[]>("addon_search", { query }) : [];
}

export async function addonPlay(rows: AddonRow[], action: YouTubeAction, start = 0): Promise<void> {
  if (isTauri()) await invoke("addon_play", { rows, start, action });
}

export function onAddonsChanged(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("addons://changed", () => handler()) : noop();
}

// Pins and the play log. Outside Melo's window (the UI in a browser) pins live in memory.

let memoryPins: Pin[] = demo ? [...demoPins] : [];

export async function pins(): Promise<Pin[]> {
  return isTauri() ? invoke<Pin[]>("pins") : [...memoryPins];
}

export async function pin(key: string, item: PinItem): Promise<void> {
  if (isTauri()) return invoke("pin", { key, item });
  const at = memoryPins.findIndex((p) => p.key === key);
  if (at >= 0) memoryPins[at] = { key, item };
  else memoryPins = [...memoryPins, { key, item }];
}

export async function unpin(key: string): Promise<void> {
  if (isTauri()) return invoke("unpin", { key });
  memoryPins = memoryPins.filter((p) => p.key !== key);
}

export async function movePin(key: string, to: number): Promise<void> {
  if (isTauri()) return invoke("move_pin", { key, to });
  const from = memoryPins.findIndex((p) => p.key === key);
  if (from < 0) return;
  const [moved] = memoryPins.splice(from, 1);
  if (moved) memoryPins.splice(Math.min(to, memoryPins.length), 0, moved);
}

export function onPinsChanged(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("pins://changed", () => handler()) : noop();
}

export async function recentPlays(limit: number): Promise<Play[]> {
  return isTauri() ? invoke<Play[]>("recent_plays", { limit }) : [];
}

export async function mostPlayed(limit: number): Promise<Play[]> {
  return isTauri() ? invoke<Play[]>("most_played", { limit }) : [];
}

export function onPlaysChanged(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("plays://changed", () => handler()) : noop();
}

// ---------------------------------------------------------------------- Theme packs --

export interface RawPack {
  manifest: unknown;
  tokens: unknown;
}

export async function packsList(): Promise<RawPack[]> {
  if (!isTauri()) return [];
  return invoke<RawPack[]>("packs_list");
}

/** Asks for a pack folder. `null` if cancelled. Nothing is installed yet. */
export async function packsPick(): Promise<RawPack | null> {
  if (!isTauri()) return null;
  return invoke<RawPack | null>("packs_pick");
}

export async function packsSave(id: string, manifest: unknown, tokens: unknown): Promise<void> {
  if (isTauri()) await invoke("packs_save", { id, manifest, tokens });
}

export async function packsRemove(id: string): Promise<void> {
  if (isTauri()) await invoke("packs_remove", { id });
}

export interface RawCatalog {
  registry: unknown;
  /** True when the network failed and this is the copy kept from the last time it worked. */
  cached: boolean;
}

// In the browser build there is no app to fetch with; the catalog file from this checkout
// stands in, so the store can be tried with `npm run dev`.
const localCatalog = import.meta.glob("../../../themes/registry.json", { eager: true, import: "default" });

/** The theme store's catalog, from Melo's repository (or the last copy, when offline). */
export async function storeFetch(): Promise<RawCatalog> {
  if (isTauri()) return invoke<RawCatalog>("store_fetch");
  return { registry: Object.values(localCatalog)[0] ?? { packs: [] }, cached: false };
}
