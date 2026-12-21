// The interface size. It is the webview's own zoom, so text, icons and hit areas grow together
// and the layout reflows to the new width, rather than a picture being blown up. Each display
// keeps its own size: a laptop screen and a big monitor rarely want the same one.

import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { currentMonitor, getCurrentWindow } from "@tauri-apps/api/window";
import type { Settings } from "./types";

/** The sizes offered, in percent. */
export const SCALES = [80, 90, 100, 110, 125, 150] as const;

const clampScale = (p: number) => Math.min(150, Math.max(80, Math.round(p)));

class UiScale {
  /** The name of the display the window is on ("" outside the app or when unknown). */
  display = $state("");
  /** The size now shown, in percent. */
  applied = $state(100);

  /** Follows the window from one display to another. */
  async connect(): Promise<() => void> {
    if (!isTauri()) return () => {};
    const win = getCurrentWindow();
    const sync = async () => {
      const monitor = await currentMonitor().catch(() => null);
      const name = monitor?.name ?? "";
      if (name !== this.display) this.display = name;
    };
    await sync();
    return await win.onMoved(() => void sync());
  }

  /** The size this display should use. */
  percentFor(settings: Settings): number {
    const own = settings.ui_scales[this.display];
    return clampScale(own ?? settings.ui_scales[""] ?? 100);
  }

  apply(percent: number) {
    if (percent === this.applied) return;
    this.applied = percent;
    if (isTauri()) void getCurrentWebview().setZoom(percent / 100).catch(() => {});
    else document.documentElement.style.setProperty("zoom", String(percent / 100));
  }

  /**
   * Settings with this display's size set to `percent`. The first size ever chosen also
   * becomes the size for displays that have none of their own.
   */
  withPercent(settings: Settings, percent: number): Settings {
    const p = clampScale(percent);
    const scales = { ...settings.ui_scales, [this.display]: p };
    if (!("" in settings.ui_scales)) scales[""] = p;
    return { ...settings, ui_scales: scales };
  }

  /** The next size up (1) or down (-1) from the current one. */
  step(settings: Settings, dir: 1 | -1): number {
    const now = this.percentFor(settings);
    const next = dir > 0 ? SCALES.find((s) => s > now) : [...SCALES].reverse().find((s) => s < now);
    return next ?? now;
  }
}

export const uiScale = new UiScale();
