import type { Theme } from "./types";

const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");
let current: Theme = "system";

function resolve(theme: Theme): "light" | "dark" | "black" {
  if (theme === "system") return darkQuery.matches ? "dark" : "light";
  return theme;
}

/** Sets `data-theme` on the root element; "system" follows the OS live. */
export function applyTheme(theme: Theme): void {
  current = theme;
  document.documentElement.dataset.theme = resolve(theme);
}

darkQuery.addEventListener("change", () => applyTheme(current));
