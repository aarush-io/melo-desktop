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
};
