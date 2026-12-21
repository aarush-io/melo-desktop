// Tints the app with the colour of the cover playing (or one picked), adjusted by the colour
// engine so it marks controls clearly and text on it stays readable in each theme. Without a
// colour the theme's own accent shows.

import { accentFrom, parseHex, type AccentShades, type Rgb } from "./colour";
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

export type { AccentShades };

/** The page colour of each theme, which the accent is measured against. */
const PAGE: Record<ResolvedTheme, Rgb> = {
  light: [247, 246, 242],
  dark: [13, 13, 15],
  black: [0, 0, 0],
};

/** Accent colours from a colour, readable on the theme's page. */
export function accentShades(hex: string, theme: ResolvedTheme): AccentShades | null {
  const rgb = parseHex(hex);
  return rgb ? accentFrom(rgb, PAGE[theme]) : null;
}
