// Tints the app with the colour of the cover playing, adjusted so text on it stays
// readable in each theme. Without a colour the theme's own accent shows.

import { onThemeChange, resolvedTheme, type ResolvedTheme } from "./theme";

let colour: string | null = null;
onThemeChange(() => apply());

/** Uses `hex` (`#rrggbb`) as the accent, or the theme's own with `null`. */
export function setAccent(hex: string | null): void {
  colour = hex;
  apply();
}

function apply(): void {
  const root = document.documentElement.style;
  const shades = colour ? accentShades(colour, resolvedTheme()) : null;
  if (!shades) {
    for (const name of ["--accent", "--accent-strong", "--on-accent", "--accent-glow"]) {
      root.removeProperty(name);
    }
    return;
  }
  root.setProperty("--accent", shades.accent);
  root.setProperty("--accent-strong", shades.strong);
  root.setProperty("--on-accent", shades.on);
  root.setProperty("--accent-glow", shades.glow);
}

export interface AccentShades {
  accent: string;
  strong: string;
  on: string;
  /** The cover's own colour, darker or lighter for backgrounds. */
  glow: string;
}

/** Accent colours from a cover colour, readable on the theme's surfaces. */
export function accentShades(hex: string, theme: ResolvedTheme): AccentShades | null {
  const rgb = parseHex(hex);
  if (!rgb) return null;
  let [h, s, l] = rgbToHsl(rgb);
  const dark = theme !== "light";
  // Grey covers keep a little colour so the accent still reads as one.
  s = Math.min(0.9, Math.max(s, 0.35));
  l = dark ? clamp(l, 0.62, 0.74) : clamp(l, 0.36, 0.48);
  const accent = hslToRgb([h, s, l]);
  const strong = hslToRgb([h, s, dark ? l + 0.08 : l - 0.08]);
  const on = luminance(accent) > 0.4 ? hslToRgb([h, 0.5, 0.1]) : [255, 255, 255];
  const glow = hslToRgb([h, Math.min(0.7, s), dark ? 0.22 : 0.86]);
  return { accent: toHex(accent), strong: toHex(strong), on: toHex(on), glow: toHex(glow) };
}

type Rgb = [number, number, number];

function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v));
}

function parseHex(hex: string): Rgb | null {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  const n = parseInt(m[1] ?? "0", 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function toHex(rgb: number[]): string {
  return "#" + rgb.map((c) => Math.round(clamp(c, 0, 255)).toString(16).padStart(2, "0")).join("");
}

function rgbToHsl([r, g, b]: Rgb): [number, number, number] {
  const [rn, gn, bn] = [r / 255, g / 255, b / 255];
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h: number;
  if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;
  return [h / 6, s, l];
}

function hslToRgb([h, s, l]: [number, number, number]): Rgb {
  l = clamp(l, 0, 1);
  if (s === 0) return [l * 255, l * 255, l * 255];
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const hue = (t: number) => {
    if (t < 0) t += 1;
    if (t > 1) t -= 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  return [hue(h + 1 / 3) * 255, hue(h) * 255, hue(h - 1 / 3) * 255];
}

/** Relative luminance, 0 for black to 1 for white. */
function luminance([r, g, b]: Rgb | number[]): number {
  const lin = (c = 0) => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}
