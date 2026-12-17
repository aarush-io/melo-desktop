import { invoke, isTauri } from "@tauri-apps/api/core";
import { defaultSettings, type AppInfo, type Settings } from "./types";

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
