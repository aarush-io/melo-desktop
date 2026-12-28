// Every setting Melo has, so Settings and the command palette can find one by name, by what it
// does, or by another word for it. `label` is the row's own English text: scripts/check-settings-index
// fails `npm run check` if a label is no longer in Settings, so this cannot drift.

import type { SettingsGroup } from "./settings-dialog.svelte";

export interface SettingEntry {
  group: SettingsGroup;
  /** The row's label, exactly as Settings shows it in English. */
  label: string;
  /** Other words people use for it. */
  words?: string;
}

export const SETTINGS_INDEX: SettingEntry[] = [
  { group: "appearance", label: "Theme", words: "dark light black mode night system colour scheme" },
  { group: "appearance", label: "Interface size", words: "ui scale zoom bigger smaller text size font size display dpi" },
  { group: "appearance", label: "Motion", words: "animation animations reduce motion movement effects transitions" },
  { group: "appearance", label: "Song view", words: "now playing vinyl record cassette tape dots scene turntable" },
  { group: "appearance", label: "Backdrop", words: "background behind song view aurora mesh gradient grain glow plain" },
  { group: "appearance", label: "Style", words: "look skin liquid glass dot neo brutalism melo theme pack" },
  { group: "appearance", label: "Glass", words: "frosted clear blur transparency liquid glass" },
  {
    group: "appearance",
    label: "Accent",
    words: "colour color tint highlight cover album art dynamic system windows custom picker hex eyedropper",
  },
  { group: "appearance", label: "Mini-player style", words: "mini player small window compact bar card record vinyl lyrics always on top" },
  { group: "appearance", label: "Desktop lyrics", words: "floating overlay karaoke on top always lyrics screen lock click through" },
  { group: "appearance", label: "Lyric colours", words: "lyrics color colour karaoke sung text background picker" },
  { group: "appearance", label: "Monochrome", words: "black and white grey gray dot" },
  { group: "appearance", label: "Font", words: "typeface type text serif sans mono letters" },
  { group: "appearance", label: "Language", words: "translation locale" },
  { group: "themes", label: "More themes", words: "store theme packs community browse install download" },
  { group: "themes", label: "Install a theme from a folder", words: "theme pack local import" },
  { group: "playback", label: "Streaming quality", words: "bitrate opus audio quality youtube data" },
  { group: "playback", label: "Close to tray", words: "background minimize system tray keep playing" },
  { group: "playback", label: "Remember the queue", words: "resume carry on continue restore last song startup" },
  { group: "playback", label: "Keep playing similar songs", words: "autoplay radio endless continue after queue ends recommendations" },
  { group: "playback", label: "Offline mode", words: "no internet network downloads airplane" },
  { group: "playback", label: "Crossfade", words: "fade gapless transition mix" },
  { group: "playback", label: "Normalize volume", words: "loudness replaygain level" },
  { group: "playback", label: "Equalizer", words: "eq bass treble sound presets bands" },
  { group: "accounts", label: "YouTube Music", words: "account sign in google login" },
  { group: "accounts", label: "Spotify", words: "account sign in login liked songs" },
  { group: "accounts", label: "Length tolerance", words: "add-on addon match duration" },
  { group: "accounts", label: "Direct Source Stream", words: "add-on addon lossless flac" },
  { group: "accounts", label: "Scrobbling", words: "last.fm lastfm listenbrainz history" },
  { group: "accounts", label: "Show what's playing now", words: "now playing scrobble" },
  { group: "accounts", label: "First artist only", words: "scrobble artists featured" },
  { group: "accounts", label: "Your name in rooms", words: "together listen party name" },
  { group: "accounts", label: "Server", words: "together room server" },
  { group: "shortcuts", label: "Hotkeys in other apps", words: "global keys media keys keyboard" },
  { group: "shortcuts", label: "Default keys", words: "reset shortcuts keyboard" },
  { group: "storage", label: "Back up", words: "backup export save settings android" },
  { group: "storage", label: "Restore", words: "backup import android" },
  { group: "storage", label: "Discord presence", words: "rich presence status activity" },
  { group: "storage", label: "Live listener count", words: "privacy telemetry stats" },
  { group: "storage", label: "Lyrics from NetEase Cloud Music", words: "lyrics source timed synced privacy" },
  { group: "storage", label: "Look for updates", words: "auto update check version" },
  { group: "about", label: "Version", words: "about build number" },
  { group: "about", label: "Join the private beta", words: "beta test code discord" },
  { group: "about", label: "Updates from", words: "channel beta stable" },
  { group: "about", label: "Check for updates", words: "update new version" },
  { group: "about", label: "Logs", words: "bug report crash export debug" },
  { group: "about", label: "Data folder", words: "files location database" },
];

/** Lower-case, without accents, so "colour" and "Colour" and "colóur" match. */
const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/**
 * Settings matching `query`, best first. Every word typed must appear in the label (as shown,
 * in the user's language, or in English) or in the other words; a label starting with the
 * query ranks highest.
 */
export function searchSettings(query: string, shown: (label: string) => string): SettingEntry[] {
  const words = fold(query).split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const scored: [SettingEntry, number][] = [];
  for (const entry of SETTINGS_INDEX) {
    const label = fold(shown(entry.label));
    const hay = `${label} ${fold(entry.label)} ${fold(entry.words ?? "")}`;
    if (!words.every((w) => hay.includes(w))) continue;
    const q = words.join(" ");
    const score = label.startsWith(q) ? 0 : label.includes(q) ? 1 : words.every((w) => label.includes(w)) ? 2 : 3;
    scored.push([entry, score]);
  }
  return scored.sort((a, b) => a[1] - b[1]).map(([e]) => e);
}
