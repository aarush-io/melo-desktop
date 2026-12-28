// The one right-click menu. Songs, tiles and pins hand it their entries; it opens at the
// pointer, or under the item when opened from the keyboard (the Menu key or Shift+F10).

import type { IconName } from "../components/Icon.svelte";

export interface MenuEntry {
  /** Already translated. */
  label: string;
  icon?: IconName;
  /** Draws the icon filled in. */
  full?: boolean;
  run: () => void;
  /** Draws a line above this entry, to group the ones below it. */
  divider?: boolean;
  /** Why this can't be used now, already translated. The entry stays, dimmed, and says so. */
  dimmed?: string;
}

class MenuStore {
  open = $state<{ x: number; y: number; entries: MenuEntry[] } | null>(null);

  show(e: MouseEvent | KeyboardEvent, entries: MenuEntry[]) {
    if (entries.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    let x: number;
    let y: number;
    if (e instanceof MouseEvent && e.type === "contextmenu" && (e.clientX || e.clientY)) {
      x = e.clientX;
      y = e.clientY;
    } else {
      const box = (e.currentTarget as HTMLElement | null)?.getBoundingClientRect();
      x = box ? box.left + 16 : 0;
      y = box ? box.bottom : 0;
    }
    this.open = { x, y, entries };
  }

  close() {
    this.open = null;
  }
}

export const menu = new MenuStore();

/** Whether a key press asks for the context menu: the Menu key, or Shift+F10. */
export function isMenuKey(e: KeyboardEvent): boolean {
  return e.key === "ContextMenu" || (e.shiftKey && e.key === "F10");
}

/** Copies text to the clipboard, quietly doing nothing where that isn't allowed. */
export function copy(text: string) {
  void navigator.clipboard?.writeText(text).catch(() => {});
}
