// Puts theme packs on the window. Every known pack's tokens sit in one <style> element, each
// under its own `[data-pack]`, so Settings can draw a live preview of any of them; the one in
// use is the pack named on the root element, and its base style is set beside it. A pack
// that is switched off leaves the base style as it was. See lib/pack.ts.

import { applyStyle } from "./style";
import { packCss, type Pack } from "./pack";
import type { Style } from "./types";

const STYLE_ID = "melo-packs";
const KEY = "melo.pack";

function styleElement(): HTMLStyleElement {
  let el = document.getElementById(STYLE_ID) as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = STYLE_ID;
    document.head.append(el);
  }
  return el;
}

/** Writes the tokens of every pack that can be previewed or used. */
export function syncPacks(packs: Pack[]): void {
  styleElement().textContent = packs.map(packCss).join("\n");
}

export function clearPack(): void {
  delete document.documentElement.dataset.pack;
  try {
    localStorage.removeItem(KEY);
  } catch {
    // Only a brief flash at the next start.
  }
}

/** Makes `pack` the look: its base style on the root element, and its id beside it. */
export function applyPack(pack: Pack, glassFrosted = false): void {
  applyStyle(pack.manifest.base, glassFrosted, false, false);
  document.documentElement.dataset.pack = pack.manifest.id;
  try {
    localStorage.setItem(KEY, JSON.stringify({ id: pack.manifest.id, base: pack.manifest.base, css: packCss(pack) }));
  } catch {
    // Only a brief flash at the next start.
  }
}

/** Before the first paint: the pack the last run used, from what was kept. Returns its base
 * style, or null when there was none. */
export function applyLastPack(): Style | null {
  try {
    const kept = JSON.parse(localStorage.getItem(KEY) ?? "null") as { id?: string; base?: Style; css?: string } | null;
    if (!kept?.id || !kept.css || (kept.base !== "melo" && kept.base !== "dot")) return null;
    styleElement().textContent = kept.css;
    document.documentElement.dataset.pack = kept.id;
    return kept.base;
  } catch {
    return null;
  }
}
