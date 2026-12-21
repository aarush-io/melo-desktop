// How much Melo moves: the Motion setting (Full, Calm, Off), and the system's reduced-motion
// setting, which always wins. CSS reads `data-motion` on the root; script asks `motionLevel()`.

import { flushSync } from "svelte";
import { settleMs, springAt, SPRINGS, type SpringName } from "./spring";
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


/**
 * Duration and easing for a Svelte transition or animation, following the Motion setting: a
 * spring under Full, a short ease under Calm, nothing under Off.
 */
export function timing(name: SpringName): { duration: number; easing: (t: number) => number } {
  const level = motionLevel();
  if (level === "off") return { duration: 0, easing: (t) => t };
  if (level === "calm") return { duration: 180, easing: (t) => 1 - (1 - t) ** 3 };
  const s = SPRINGS[name];
  const ms = settleMs(s);
  return { duration: ms, easing: (t) => springAt((t * ms) / 1000, s) };
}

/**
 * Makes a change to the page as a view transition: elements sharing a `view-transition-name`
 * morph from where they were to where they are, and the rest cross-fades. `kind` goes on the
 * root as `data-vt` while it runs, so CSS can tell one kind of change from another. Under
 * Motion Off, or where view transitions are missing, the change simply happens.
 */
export function withTransition(change: () => void, kind = "change"): void {
  const doc = document as Document & {
    startViewTransition?: (cb: () => void) => { finished: Promise<void> };
  };
  if (motionLevel() === "off" || !doc.startViewTransition) {
    change();
    return;
  }
  const root = document.documentElement;
  root.dataset.vt = kind;
  const vt = doc.startViewTransition(() => {
    // flushSync is refused inside an effect; then the change just happens without waiting.
    try {
      flushSync(change);
    } catch {
      change();
    }
  });
  void vt.finished.finally(() => {
    if (root.dataset.vt === kind) delete root.dataset.vt;
  });
}
