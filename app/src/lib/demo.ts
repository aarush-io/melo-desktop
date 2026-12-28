// Demo data, for looking at the UI in a browser. Only when the page is opened outside Melo's
// window with `?demo` on the address (for example http://localhost:1420/?demo&theme=dark).
// It gives every screen something to show: covers, a song playing, a queue, lyrics and pins.
// Nothing here is used inside the real app.
//
// Other options on the address: `theme=light|dark|black`, `style=melo|glass|frost|dot` (glass and frost are the two kinds of Liquid Glass), and
// `view=` to open a screen (see demoView). `/gallery.html` shows them all side by side.

import { isTauri } from "@tauri-apps/api/core";

import type { Album, Folder, Lyrics, Pin, PlayerState, QueueView, Settings, Track } from "./types";

export const demo: boolean =
  !isTauri() && typeof location !== "undefined" && new URLSearchParams(location.search).has("demo");

/** Which screen the address asks to open: `view=home|search|library|settings|together|now|lyrics|queue`. */
export function demoView(): string | null {
  return demo ? new URLSearchParams(location.search).get("view") : null;
}

/** Settings the address asks for, on top of the defaults. */
export function demoSettings(base: Settings): Settings {
  if (!demo) return base;
  const q = new URLSearchParams(location.search);
  const theme = q.get("theme");
  const style = q.get("style");
  return {
    ...base,
    theme: theme === "light" || theme === "dark" || theme === "black" ? theme : base.theme,
    style: style === "glass" || style === "frost" ? "liquid_glass" : style === "melo" || style === "dot" ? style : base.style,
    glass_frosted: style === "frost" ? true : style === "glass" ? false : base.glass_frosted,
  };
}

// Covers: drawn as pictures in code. They are chosen to be hard on every style: very bright,
// very dark, grey, busy and colourful.
interface Palette {
  name: string;
  a: string;
  b: string;
  c: string;
  /** The colour that stands for the cover, as the app would work it out. */
  colour: string;
}

/** The item at `i`, wrapping round, for lists that are never empty. */
function pick<T>(list: readonly T[], i: number): T {
  return list[i % list.length] as T;
}

const palettes: Palette[] = [
  { name: "colourful", a: "#ff5e7e", b: "#ffb347", c: "#4d7cff", colour: "#e8506f" },
  { name: "dark", a: "#0b0c14", b: "#1b1f3a", c: "#2e3566", colour: "#2a3060" },
  { name: "bright", a: "#fff7c2", b: "#ffe066", c: "#fffdf0", colour: "#f2d44a" },
  { name: "grey", a: "#7a7a7e", b: "#a3a3a8", c: "#5d5d61", colour: "#818186" },
  { name: "green", a: "#0f5c44", b: "#8fe3bc", c: "#d7fff0", colour: "#3aa57d" },
  { name: "busy", a: "#d7263d", b: "#02c39a", c: "#f4d35e", colour: "#d7263d" },
];

function coverSvg(p: Palette, seed: number): string {
  const r = (n: number) => ((seed * 9301 + n * 49297) % 233280) / 233280;
  const shapes = [0, 1, 2, 3, 4]
    .map((i) => {
      const x = Math.round(r(i) * 300);
      const y = Math.round(r(i + 7) * 300);
      const s = 50 + Math.round(r(i + 3) * 120);
      const fill = pick([p.b, p.c, p.a], i);
      return i % 2
        ? `<circle cx="${x}" cy="${y}" r="${s}" fill="${fill}" opacity=".85"/>`
        : `<rect x="${x - s / 2}" y="${y - s / 2}" width="${s}" height="${s}" fill="${fill}" opacity=".8" transform="rotate(${Math.round(r(i + 1) * 60)} ${x} ${y})"/>`;
    })
    .join("");
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 300">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${p.a}"/>` +
    `<stop offset="1" stop-color="${p.b}"/></linearGradient></defs>` +
    `<rect width="300" height="300" fill="url(#g)"/>${shapes}</svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

/** The picture for a demo cover name such as `demo-2`. */
export function demoCover(art: string | null | undefined): string | null {
  const m = art?.match(/^demo-(\d+)$/);
  if (!demo || !m) return null;
  const i = Number(m[1]);
  return coverSvg(pick(palettes, i), i + 1);
}

export function demoCoverColour(art: string): string | null {
  const m = art.match(/^demo-(\d+)$/);
  return m ? pick(palettes, Number(m[1])).colour : null;
}

const albumNames = [
  ["Paper Lanterns", "Mira Sol", 2024],
  ["Night Shift", "The Quiet Hours", 2021],
  ["Sunday Light", "Okoro", 2023],
  ["Static Bloom", "Halden", 2019],
  ["Greenhouse", "Fern & Wire", 2022],
  ["Loud Colours", "Pico Parade", 2020],
] as const;

const songNames = [
  "Open Windows",
  "Slow Orbit",
  "Lantern Song",
  "Midnight Bus",
  "Afterglow",
  "Paper Planes",
  "Salt and Honey",
  "Neon Rain",
  "Soft Static",
  "Wildflower Radio",
  "Greenhouse Hum",
  "Sunday Drive",
];

export const demoAlbums: Album[] = albumNames.map(([title, artist, year], i) => ({
  id: i + 1,
  title,
  artist,
  year,
  art: `demo-${i}`,
  track_count: 2,
  duration_ms: 2 * 205_000,
}));

export const demoTracks: Track[] = songNames.map((title, i) => {
  const album = pick(demoAlbums, i);
  return {
    id: i + 1,
    path: `C:\\Music\\${album.title}\\${title}.flac`,
    title,
    artist: album.artist,
    album: album.title,
    album_id: album.id,
    album_artist: album.artist,
    track_no: Math.floor(i / demoAlbums.length) + 1,
    disc_no: 1,
    year: album.year,
    duration_ms: 170_000 + ((i * 17_000) % 90_000),
    art: album.art,
    gain_db: null,
  };
});

export const demoFolders: Folder[] = [{ id: 1, path: "C:\\Music", track_count: demoTracks.length }];

const nowIndex = 2;

export const demoPlayerState: PlayerState = {
  status: "playing",
  track: pick(demoTracks, nowIndex),
  position_ms: 72_000,
  volume: 0.7,
  shuffle: false,
  repeat: "off",
  queue_index: nowIndex,
  queue_len: demoTracks.length,
  error: null,
  error_id: 0,
  loading: false,
  sleep_timer: null,
};

export const demoQueue: QueueView = { tracks: demoTracks, own: demoTracks.length, index: nowIndex };

// Two verses with an instrumental gap between them, two singers and a background vocal, so
// the demo shows each way lyrics can be laid out.
const timed: [number, string][] = [
  [8_000, "Open the windows, let the evening in"],
  [12_500, "Paper lanterns floating on the wind (on the wind)"],
  [17_000, "Every little light is a place we've been"],
  [21_500, "Hold the quiet till the song begins"],
  [26_000, ""],
  [38_000, "v1: Slow the room down, let it breathe"],
  [42_500, "v2: Colours in the dark where we used to meet"],
  [47_000, "v1: Take the long way home (the long way home)"],
  [51_500, "v2: Nothing here is hurrying, nothing here is gone"],
  [56_000, "Sing it once more for the lanterns"],
  [60_500, "Sing it once more for the road"],
];
const lines = timed.map(([, text]) => text.replace(/^v\d: /, "")).filter((l) => l !== "");

export const demoLyrics: Lyrics = {
  source: "lrclib",
  synced: timed.map(([start_ms, text]) => ({ start_ms, text })),
  plain: lines.join("\n"),
  instrumental: false,
  credit: null,
};

export const demoPins: Pin[] = [0, 1, 2, 3, 4, 5].map((i) => {
  const album = pick(demoAlbums, i);
  return {
    key: `demo:${i}`,
    item: {
      source: "youtube",
      kind: i % 3 === 0 ? "artist" : i % 3 === 1 ? "album" : "playlist",
      title: i % 3 === 0 ? album.artist : album.title,
      subtitle: i % 3 === 0 ? "Artist" : album.artist,
      art_url: coverSvg(pick(palettes, i), i + 1),
      browse: { browse_id: `demo-${i}`, params: null },
      play_playlist_id: null,
    },
  };
});
