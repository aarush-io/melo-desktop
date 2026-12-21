// Styles: the personality of the interface (shapes, type, motion, surfaces), picked apart
// from the theme, which is only its brightness. A style is a set of tokens in
// styles/tokens.css, selected by `data-style` on the root element, so adding one means a
// token block there and one entry in `styles` below.

import type { Style } from "./types";

export interface StyleInfo {
  id: Style;
  /** What Settings calls it. */
  label: string;
  /** One line under the name. */
  hint: string;
}

/** The styles on offer, in the order Settings shows them. */
export const styles: StyleInfo[] = [
  { id: "melo", label: "Melo", hint: "Calm and clean" },
  { id: "liquid_glass", label: "Liquid Glass", hint: "See-through, lit by the cover" },
  { id: "dot", label: "Dot", hint: "Dot-matrix, one red" },
];

const KEY = "melo.look";

interface Remembered {
  theme?: string;
  style?: Style;
  frosted?: boolean;
  mono?: boolean;
}

function remembered(): Remembered {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Remembered;
  } catch {
    return {};
  }
}

/** Keeps the choice for the next start, so the window opens already dressed in it. */
export function remember(part: Remembered): void {
  try {
    localStorage.setItem(KEY, JSON.stringify({ ...remembered(), ...part }));
  } catch {
    // A full or blocked store only means a brief flash at the next start.
  }
}

/** What the last run used, before the settings have loaded. */
export function lastLook(): Remembered {
  return remembered();
}

/**
 * Sets `data-style` (and for Liquid Glass `data-glass`) on the root element, and keeps the
 * choice for the next start unless `keep` is false.
 */
export function applyStyle(style: Style, frosted: boolean, mono = false, keep = true): void {
  const root = document.documentElement;
  root.dataset.style = style;
  if (style === "liquid_glass") root.dataset.glass = frosted ? "frosted" : "clear";
  else delete root.dataset.glass;
  if (style === "dot" && mono) root.dataset.mono = "true";
  else delete root.dataset.mono;
  if (keep) remember({ style, frosted, mono });
}
