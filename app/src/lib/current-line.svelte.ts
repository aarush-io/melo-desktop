// The line being sung and the one after it, for the small views that show only those: the
// mini-player's Lyrics style and the desktop lyrics. Call it while a component is made.

import { lyricsStore } from "./lyrics.svelte";
import { gapAt, lineAt, shape, wordTimes } from "./lyrics-shape";
import { playerStore } from "./player.svelte";
import { romanize } from "./romanize";
import type { LyricsLatin } from "./types";

export function currentLine(latin: () => LyricsLatin) {
  $effect(() => lyricsStore.watch());

  const show = (s: string) => (latin() === "off" ? s : romanize(s));
  const shaped = $derived.by(() => {
    const s = shape(lyricsStore.lyrics?.synced ?? [], lyricsStore.offset);
    return {
      gaps: s.gaps,
      lines: s.lines.map((l) => ({
        ...l,
        text: show(l.text || l.background || ""),
        words: l.words.map((w) => ({ ...w, text: show(w.text) })),
      })),
    };
  });
  const position = $derived(playerStore.state.position_ms);
  const active = $derived(lineAt(shaped.lines, position));
  const gap = $derived(gapAt(shaped.gaps, position));
  const line = $derived(gap ? undefined : shaped.lines[active]);
  const next = $derived(shaped.lines[gap ? gap.before : active + 1]);
  const words = $derived(line ? wordTimes(line, shaped.lines[active + 1]?.start ?? null) : []);

  return {
    /** The line playing; none before the first, and while the music plays alone. */
    get line() {
      return line;
    },
    get next() {
      return next;
    },
    /** The line's words and when each is sung. */
    get words() {
      return words;
    },
    /** The song has timed lines. */
    get timed() {
      return shaped.lines.length > 0;
    },
  };
}
