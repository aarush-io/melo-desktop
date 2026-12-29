// Short notes at the bottom of the window, such as "Removed from Liked songs", with one thing
// to do about each: Undo, or Try again. They stay when the screen changes, for a few seconds,
// and for as long as they are pointed at or focused.

import { t } from "./i18n.svelte";

export interface Note {
  id: number;
  /** Already translated. */
  text: string;
  error: boolean;
  action: { label: string; run: () => void; undo: boolean } | null;
  /** Shows what the note is about. */
  open: (() => void) | null;
  /** Runs once when the note goes away without its action being used. */
  onclose: (() => void) | null;
}

const STAYS_MS = 6000;
const ERROR_STAYS_MS = 12000;

class NoteStore {
  list = $state<Note[]>([]);
  private next = 1;
  private timers = new Map<number, ReturnType<typeof setTimeout>>();

  show(
    text: string,
    with_: { error?: boolean; undo?: () => void; open?: () => void; again?: () => void; onclose?: () => void } = {},
  ): number {
    const id = this.next++;
    const action = with_.undo
      ? { label: t("Undo"), run: with_.undo, undo: true }
      : with_.again
        ? { label: t("Try again"), run: with_.again, undo: false }
        : null;
    this.list = [...this.list, { id, text, error: with_.error ?? false, action, open: with_.open ?? null, onclose: with_.onclose ?? null }];
    this.start(id);
    return id;
  }

  /** Holds a note open while it is pointed at or focused. */
  hold(id: number) {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
  }

  /** Lets a held note go again, from the start. */
  start(id: number) {
    this.hold(id);
    const note = this.list.find((n) => n.id === id);
    if (!note) return;
    this.timers.set(id, setTimeout(() => this.close(id), note.error ? ERROR_STAYS_MS : STAYS_MS));
  }

  close(id: number) {
    this.take(id)?.onclose?.();
  }

  /** Takes a note away without a word to its `onclose`. */
  drop(id: number) {
    this.take(id);
  }

  act(id: number) {
    this.take(id)?.action?.run();
  }

  /** Undoes the newest note that can be. False when there is none. */
  undo(): boolean {
    const note = this.list.filter((n) => n.action?.undo).at(-1);
    if (!note) return false;
    this.act(note.id);
    return true;
  }

  private take(id: number): Note | undefined {
    this.hold(id);
    const note = this.list.find((n) => n.id === id);
    this.list = this.list.filter((n) => n.id !== id);
    return note;
  }
}

export const notes = new NoteStore();
