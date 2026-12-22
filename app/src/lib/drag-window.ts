// Moving one of Melo's small windows by its own surface.

import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** How far the pointer goes, button held, before it is a drag. */
const START_PX = 4;

/**
 * Call on `pointerdown`. The window follows once the pointer has really moved: on Windows a
 * drag asked for by a plain click never ends, and no drag works after it.
 */
export function dragWindow(e: PointerEvent): void {
  if (e.button !== 0 || !isTauri()) return;
  const [x, y] = [e.screenX, e.screenY];
  const stop = () => {
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", stop);
    window.removeEventListener("pointercancel", stop);
  };
  const move = (m: PointerEvent) => {
    if (!(m.buttons & 1)) return stop();
    if (Math.hypot(m.screenX - x, m.screenY - y) < START_PX) return;
    stop();
    void getCurrentWindow().startDragging();
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", stop);
  window.addEventListener("pointercancel", stop);
}
