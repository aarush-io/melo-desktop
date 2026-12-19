import { getCurrentWindow } from "@tauri-apps/api/window";

import type { Theme } from "./types";

const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");
let current: Theme = "system";
const listeners = new Set<() => void>();

export type ResolvedTheme = "light" | "dark" | "black";

function resolve(theme: Theme): ResolvedTheme {
  if (theme === "system") return darkQuery.matches ? "dark" : "light";
  return theme;
}

/** The theme on screen now, with "system" worked out. */
export function resolvedTheme(): ResolvedTheme {
  return resolve(current);
}

/** Calls `fn` whenever the theme on screen changes. Returns a function that stops it. */
export function onThemeChange(fn: () => void): () => void {
  listeners.add(fn);
  return () => listeners.delete(fn);
}

/** Sets `data-theme` on the root element; "system" follows the OS live. */
export function applyTheme(theme: Theme): void {
  current = theme;
  document.documentElement.dataset.theme = resolve(theme);
  syncTitleBar(theme);
  listeners.forEach((fn) => fn());
}

/** Gives the window's own title bar the same light or dark look; "system" lets the OS pick. */
function syncTitleBar(theme: Theme): void {
  if (!("__TAURI_INTERNALS__" in window)) return;
  const native = theme === "system" ? null : theme === "light" ? "light" : "dark";
  getCurrentWindow()
    .setTheme(native)
    .catch((e: unknown) => console.warn("could not set the title bar's theme", e));
}

darkQuery.addEventListener("change", () => applyTheme(current));
