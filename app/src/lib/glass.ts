// Liquid Glass's veil, set from the cover playing: the thinnest one that keeps every word
// readable (see veil.ts). The theme's colours are read from the page itself, so a change to
// the tokens is picked up with no second copy of them here.

import { coverColour } from "./api";
import { over, safeVeilAlpha, veilAlpha, type GlassLook, type Rgb, type Rgba } from "./veil";

let probeEl: HTMLElement | null = null;

/** What the browser makes of a CSS colour such as `var(--surface-1)`, as red, green, blue and opacity. */
function colour(css: string): Rgba {
  if (!probeEl) {
    probeEl = document.createElement("span");
    probeEl.setAttribute("aria-hidden", "true");
    probeEl.style.cssText = "position:fixed;visibility:hidden;pointer-events:none";
    document.documentElement.append(probeEl);
  }
  probeEl.style.color = "";
  probeEl.style.color = css;
  const out = getComputedStyle(probeEl).color;
  const nums = out.match(/-?[\d.]+(?:e-?\d+)?/g)?.map(Number) ?? [];
  if (out.startsWith("color(")) {
    const [r = 0, g = 0, b = 0, a = 1] = nums;
    return [r * 255, g * 255, b * 255, a];
  }
  const [r = 0, g = 0, b = 0, a = 1] = nums;
  return [r, g, b, a];
}

const rgb = ([r, g, b]: Rgba): Rgb => [r, g, b];

/** How strong the mint glow is at its brightest; the idle backdrop in App.svelte draws it at this. */
const IDLE_GLOW = 0.7;

/** The colours of the theme and style on screen now. */
function readLook(): GlassLook {
  const floor = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--glass-veil-floor"));
  return {
    veil: rgb(colour("var(--glass-veil)")),
    floor: Number.isFinite(floor) ? floor : 0.3,
    surfaces: [colour("var(--surface-1)"), colour("var(--surface-2)"), colour("var(--surface-3)")],
    float: colour("var(--float-bg)"),
    text: [
      rgb(colour("var(--text-primary)")),
      rgb(colour("var(--text-secondary)")),
      rgb(colour("var(--text-muted)")),
    ],
  };
}

function parseHex(hex: string): Rgb | null {
  const m = hex.match(/^#([0-9a-f]{6})$/i);
  if (!m?.[1]) return null;
  const n = parseInt(m[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Stops the veil from following the cover, back to the style's own thinnest. */
export function clearVeil(): void {
  document.documentElement.style.removeProperty("--glass-veil-alpha");
}

/**
 * Sets the veil for the cover in the art cache called `art`. With no song playing the backdrop
 * is Melo's mint; with a song whose cover is unknown, the veil is one that is enough over any.
 * `stale()` says another update has come in since, so this one gives up.
 */
export async function updateVeil(art: string | null | undefined, playing: boolean, stale: () => boolean): Promise<void> {
  let cover: Rgb | null = null;
  if (art) {
    const hex = await coverColour(art).catch(() => null);
    if (stale()) return;
    cover = hex ? parseHex(hex) : null;
  } else if (!playing) {
    // The mint glow shown with no cover, at its strongest, over the style's base colour.
    cover = over([...rgb(colour("var(--brand-deep)")), IDLE_GLOW] as Rgba, rgb(colour("var(--glass-base)")));
  }
  const look = readLook();
  const alpha = cover ? veilAlpha(cover, look) : safeVeilAlpha(look);
  document.documentElement.style.setProperty("--glass-veil-alpha", alpha.toFixed(3));
}
