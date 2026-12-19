// Hotkeys as the Rust side stores them ("CmdOrCtrl+Alt+KeyP") and as people read them.

import { t } from "./i18n.svelte";

const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.userAgent);

const allowed =
  /^(Key[A-Z]|Digit\d|F\d{1,2}|Arrow(Up|Down|Left|Right)|Numpad\w+|Space|Enter|Tab|Equal|Minus|Comma|Period|Slash|Semicolon|Quote|Backquote|Backslash|BracketLeft|BracketRight|Home|End|PageUp|PageDown|Insert|Delete|Media\w+|AudioVolume\w+)$/;

/** Keys that work alone, with no Ctrl, Alt or Shift. */
const alone = /^(F\d{1,2}|Media\w+|AudioVolume\w+)$/;

/**
 * The hotkey a key press stands for, "" to clear it, or null while it isn't one yet
 * (only modifiers held, or a key Melo can't take).
 */
export function fromEvent(e: KeyboardEvent): string | null {
  const mods: string[] = [];
  if (mac ? e.metaKey : e.ctrlKey) mods.push("CmdOrCtrl");
  if (mac && e.ctrlKey) mods.push("Ctrl");
  if (!mac && e.metaKey) mods.push("Super");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (mods.length === 0 && (e.code === "Backspace" || e.code === "Delete")) return "";
  if (!allowed.test(e.code)) return null;
  if (mods.length === 0 && !alone.test(e.code)) return null;
  return [...mods, e.code].join("+");
}

const names: Record<string, string> = {
  CmdOrCtrl: mac ? "Cmd" : "Ctrl",
  Super: mac ? "Cmd" : "Win",
  Alt: mac ? "Option" : "Alt",
  Period: ".",
  Comma: ",",
  Equal: "=",
  Minus: "-",
  Slash: "/",
  Semicolon: ";",
  Quote: "'",
  Backquote: "`",
  Backslash: "\\",
  BracketLeft: "[",
  BracketRight: "]",
  ArrowUp: "Up",
  ArrowDown: "Down",
  ArrowLeft: "Left",
  ArrowRight: "Right",
  MediaPlayPause: "Play/Pause",
  MediaTrackNext: "Next track",
  MediaTrackPrevious: "Previous track",
};

/** "Ctrl + Alt + P" */
export function label(keys: string): string {
  if (!keys) return t("None");
  return keys
    .split("+")
    .map((k) => names[k] ?? k.replace(/^Key|^Digit/, ""))
    .join(" + ");
}

/** The in-app shortcut for Ctrl or Cmd, for help text. */
export const ctrl = mac ? "Cmd" : "Ctrl";
