import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  defaultSettings,
  emptyPlayerState,
  type Album,
  type AppInfo,
  type Folder,
  type PlayerState,
  type QueueView,
  type Repeat,
  type ScanProgress,
  type Settings,
  type Track,
  type DownloadProgress,
  type YouTubeAction,
  type YouTubeSong,
} from "./types";

// Outside Tauri (plain `npm run dev` in a browser) the UI still runs, with
// settings kept in memory, so screens can be built without the Rust side.
let browserSettings: Settings = { ...defaultSettings };

export async function getSettings(): Promise<Settings> {
  if (!isTauri()) return { ...browserSettings };
  return invoke<Settings>("get_settings");
}

export async function saveSettings(settings: Settings): Promise<Settings> {
  if (!isTauri()) {
    browserSettings = { ...settings };
    return { ...browserSettings };
  }
  return invoke<Settings>("save_settings", { settings });
}

export async function getAppInfo(): Promise<AppInfo | null> {
  if (!isTauri()) return null;
  return invoke<AppInfo>("app_info");
}

// Library. Outside Tauri the library is empty.

export async function libraryFolders(): Promise<Folder[]> {
  return isTauri() ? invoke<Folder[]>("library_folders") : [];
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
  return isTauri() ? invoke<Album[]>("library_albums") : [];
}

export async function albumTracks(albumId: number): Promise<Track[]> {
  return isTauri() ? invoke<Track[]>("album_tracks", { albumId }) : [];
}

export async function libraryTracks(): Promise<Track[]> {
  return isTauri() ? invoke<Track[]>("library_tracks") : [];
}

/** The URL of a cover from the cache. */
export function artUrl(art: string | null | undefined): string | null {
  if (!art || !isTauri()) return null;
  return convertFileSrc(art, "melo-art");
}

export function onScanProgress(handler: (p: ScanProgress) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<ScanProgress>("library://scan", (e) => handler(e.payload)) : noop();
}

export function onLibraryChanged(handler: () => void): Promise<UnlistenFn> {
  return isTauri() ? listen("library://changed", () => handler()) : noop();
}

// Player

export async function playerState(): Promise<PlayerState> {
  return isTauri() ? invoke<PlayerState>("player_state") : { ...emptyPlayerState };
}

export async function playerQueue(): Promise<QueueView> {
  return isTauri() ? invoke<QueueView>("player_queue") : { tracks: [], index: null };
}

function call(cmd: string, args?: Record<string, unknown>): Promise<void> {
  return isTauri() ? invoke<void>(cmd, args) : Promise.resolve();
}

export const player = {
  playTracks: (ids: number[], start: number) => call("play_tracks", { ids, start }),
  playAlbum: (albumId: number, start: number) => call("play_album", { albumId, start }),
  enqueue: (ids: number[]) => call("enqueue", { ids }),
  playNext: (ids: number[]) => call("play_next", { ids }),
  remove: (index: number) => call("remove_from_queue", { index }),
  move: (from: number, to: number) => call("move_in_queue", { from, to }),
  clear: () => call("clear_queue"),
  jump: (index: number) => call("jump_to", { index }),
  toggle: () => call("toggle_play"),
  next: () => call("next_track"),
  previous: () => call("previous_track"),
  seek: (positionMs: number) => call("seek", { positionMs: Math.round(positionMs) }),
  setVolume: (volume: number, save: boolean) => call("set_volume", { volume, save }),
  setShuffle: (on: boolean) => call("set_shuffle", { on }),
  setRepeat: (repeat: Repeat) => call("set_repeat", { repeat }),
};

export function onPlayerState(handler: (s: PlayerState) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<PlayerState>("player://state", (e) => handler(e.payload)) : noop();
}

export function onPlayerQueue(handler: (q: QueueView) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<QueueView>("player://queue", (e) => handler(e.payload)) : noop();
}

export function onPlayerPosition(handler: (ms: number) => void): Promise<UnlistenFn> {
  return isTauri() ? listen<number>("player://position", (e) => handler(e.payload)) : noop();
}

// YouTube Music. Outside Tauri there are no results.

export async function youtubeSearch(query: string): Promise<YouTubeSong[]> {
  return isTauri() ? invoke<YouTubeSong[]>("youtube_search", { query }) : [];
}

/** Downloads the song (or takes it from the cache) and plays or queues it. */
export async function youtubePlay(song: YouTubeSong, action: YouTubeAction): Promise<void> {
  if (isTauri()) await invoke("youtube_play", { song, action });
}

export function onYouTubeDownload(handler: (p: DownloadProgress) => void): Promise<UnlistenFn> {
  return isTauri()
    ? listen<DownloadProgress>("youtube://download", (e) => handler(e.payload))
    : noop();
}

function noop(): Promise<UnlistenFn> {
  return Promise.resolve(() => {});
}
