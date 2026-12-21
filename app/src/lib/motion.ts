// How much Melo moves: the Motion setting (Full, Calm, Off), and the system's reduced-motion
// setting, which always wins. CSS reads `data-motion` on the root; script asks `motionLevel()`.

import type { Motion } from "./types";

export function applyMotion(level: Motion): void {
  const root = document.documentElement;
  if (level === "full") delete root.dataset.motion;
  else root.dataset.motion = level;
}

/** The motion to use now. */
export function motionLevel(): Motion {
  if (typeof document === "undefined") return "full";
  if (typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches) return "off";
  const set = document.documentElement.dataset.motion;
  return set === "off" || set === "calm" ? set : "full";
}

/** True when nothing should move. */
export const stillness = () => motionLevel() === "off";
