// Puts a theme pack on the window: the base style it starts from, plus its tokens in one
// <style> element. Taking it off leaves the base style as it was. See lib/pack.ts.

import { applyStyle } from "./style";
import { packCss, type Pack } from "./pack";

const STYLE_ID = "melo-pack";

export function clearPack(): void {
  document.getElementById(STYLE_ID)?.remove();
  delete document.documentElement.dataset.pack;
}

/** Applies a pack that has already passed `validatePack`. */
export function applyPack(pack: Pack, glassFrosted = false): void {
  const root = document.documentElement;
  applyStyle(pack.manifest.base, glassFrosted, false, false);
  let el = document.getElementById(STYLE_ID) as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = STYLE_ID;
    document.head.append(el);
  }
  el.textContent = packCss(pack);
  root.dataset.pack = pack.manifest.id;
}
