// Melo draws its own title bar, so it moves, sizes and closes the window itself. On macOS
// the system's traffic lights stay and sit over the left of Melo's bar.

import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** Whether this is macOS, where the system draws the window buttons. */
export const isMac = /Mac/.test(navigator.userAgent);

/** Whether Melo draws minimize, maximize and close: in the app, everywhere but macOS. */
export const ownControls = isTauri() && !isMac;

export type Edge = "North" | "South" | "East" | "West" | "NorthEast" | "NorthWest" | "SouthEast" | "SouthWest";

class WindowStore {
  maximized = $state(false);
  /** Truly full screen, for the song playing; nothing of Melo's frame shows. */
  fullscreen = $state(false);

  /** Follows the window being maximized or restored, by button, keys or the system. */
  async connect(): Promise<() => void> {
    if (!isTauri()) return () => {};
    const win = getCurrentWindow();
    const sync = async () => {
      this.maximized = await win.isMaximized().catch(() => false);
    };
    await sync();
    return await win.onResized(() => void sync());
  }

  minimize() {
    if (isTauri()) void getCurrentWindow().minimize();
  }

  toggleMaximize() {
    if (isTauri()) void getCurrentWindow().toggleMaximize();
  }

  /** Starts sizing the window from one of its edges or corners, as the system frame would. */
  resize(edge: Edge) {
    if (isTauri()) void getCurrentWindow().startResizeDragging(edge);
  }

  async setFullscreen(on: boolean) {
    this.fullscreen = on;
    try {
      if (isTauri()) await getCurrentWindow().setFullscreen(on);
      else if (on) await document.documentElement.requestFullscreen?.();
      else if (document.fullscreenElement) await document.exitFullscreen();
    } catch {
      // Full screen refused: the view still fills the window.
    }
  }

  close() {
    if (isTauri()) void getCurrentWindow().close();
  }
}

export const appWindow = new WindowStore();
