// Mirrors of the Rust types the shell sends over IPC.
// Keep in step with crates/melo-models and app/src-tauri/src/commands.rs.

export type Theme = "system" | "light" | "dark" | "black";
export type StreamQuality = "low" | "normal" | "high";

export interface Settings {
  theme: Theme;
  colour_from_cover: boolean;
  normalize_volume: boolean;
  stream_quality: StreamQuality;
  close_to_tray: boolean;
  discord_presence: boolean;
  language: string | null;
  /** 0 to 100. */
  volume: number;
  shuffle: boolean;
  repeat: Repeat;
}

export interface AppInfo {
  version: string;
  data_dir: string;
  log_dir: string;
  schema_version: number;
}

export const defaultSettings: Settings = {
  theme: "system",
  colour_from_cover: true,
  normalize_volume: true,
  stream_quality: "high",
  close_to_tray: false,
  discord_presence: false,
  language: null,
  volume: 100,
  shuffle: false,
  repeat: "off",
};

export type Repeat = "off" | "all" | "one";
export type PlaybackStatus = "stopped" | "playing" | "paused";

export interface Folder {
  id: number;
  path: string;
  track_count: number;
}

export interface Track {
  id: number;
  path: string;
  title: string;
  artist: string;
  album: string | null;
  album_id: number | null;
  album_artist: string | null;
  track_no: number | null;
  disc_no: number | null;
  year: number | null;
  duration_ms: number;
  /** File name in the cover cache. */
  art: string | null;
  gain_db: number | null;
}

export interface Album {
  id: number;
  title: string;
  artist: string;
  year: number | null;
  art: string | null;
  track_count: number;
  duration_ms: number;
}

export interface ScanProgress {
  folder: string;
  seen: number;
  added: number;
  updated: number;
  removed: number;
  failed: number;
  done: boolean;
}

export interface PlayerState {
  status: PlaybackStatus;
  track: Track | null;
  position_ms: number;
  /** 0 to 1. */
  volume: number;
  shuffle: boolean;
  repeat: Repeat;
  queue_index: number | null;
  queue_len: number;
  error: string | null;
}

export interface QueueView {
  tracks: Track[];
  index: number | null;
}

export const emptyPlayerState: PlayerState = {
  status: "stopped",
  track: null,
  position_ms: 0,
  volume: 1,
  shuffle: false,
  repeat: "off",
  queue_index: null,
  queue_len: 0,
  error: null,
};

/** A song found on YouTube Music. */
export interface YouTubeSong {
  video_id: string;
  title: string;
  artist: string;
  album: string | null;
  /** 0 when YouTube Music doesn't say. */
  duration_ms: number;
  thumbnail: string | null;
  explicit: boolean;
}

export type YouTubeAction = "play" | "play_next" | "enqueue";

export interface DownloadProgress {
  video_id: string;
  received: number;
  total: number | null;
}
