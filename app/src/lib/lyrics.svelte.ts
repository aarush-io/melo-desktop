// Lyrics for the song playing, fetched once per song while something shows them, with the
// listener's fixes for that song: a timing nudge, and lyrics picked by hand.

import { canRomanize } from "./romanize";
import { t } from "./i18n.svelte";

import { untrack } from "svelte";
import { isTauri } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";

import {
  chooseLyrics,
  lyrics as fetchLyrics,
  lyricsCandidates,
  lyricsFromText,
  lyricsOffset,
  setLyricsOffset,
} from "./api";
import { createClock } from "./clock";
import { lineAt, shape } from "./lyrics-shape";
import { playerStore } from "./player.svelte";
import type { Lyrics, LyricsCandidate, Track } from "./types";

function keyOf(track: Track): string {
  return track.video_id ? `yt:${track.video_id}` : `id:${track.id}`;
}

/** One nudge, in ms. */
export const NUDGE_MS = 100;
const LIMIT_MS = 60_000;

/** A fix made in one of Melo's windows, for the others that show the same song. */
interface Fix {
  from: number;
  key: string;
  /** The timing, when that is what changed; without it, the lyrics did. */
  offset?: number;
}
const FIXED = "lyrics://fixed";
const ME = Math.random();

function tell(key: string, offset?: number) {
  if (isTauri()) void emit(FIXED, { from: ME, key, offset } satisfies Fix).catch(() => {});
}

class LyricsStore {
  /** The song these lyrics belong to. */
  key = $state<string | null>(null);
  lyrics = $state<Lyrics | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  /** How far this song's lyrics are moved, in ms: positive shows them later. */
  offset = $state(0);
  /** A short word on the last change, such as "Lyrics 0.3 s later", shown for a moment. */
  note = $state<string | null>(null);
  /** The lyrics window ("Wrong lyrics?") is open. */
  picking = $state(false);
  /** The share card is open. */
  sharing = $state(false);
  /** How many views show lyrics now; nothing is fetched while it is 0. */
  private viewers = $state(0);
  private track: Track | null = null;
  private noteTimer: ReturnType<typeof setTimeout> | undefined;
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  /** The song position between the player's reports, for tapping in time. */
  private clock = createClock();

  constructor() {
    if (isTauri()) {
      void listen<Fix>(FIXED, ({ payload: fix }) => {
        if (fix.from === ME || fix.key !== this.key) return;
        if (fix.offset !== undefined) this.offset = fix.offset;
        else this.key = null; // finds them again, now the ones picked
      }).catch(() => {});
    }
    $effect.root(() => {
      $effect(() => {
        const track = playerStore.state.track;
        if (this.viewers === 0 || !track) return;
        const key = keyOf(track);
        if (key === this.key) return;
        void this.load(key, $state.snapshot(track) as Track);
      });
      $effect(() => {
        this.clock.sync(playerStore.state.position_ms, playerStore.state.status === "playing");
      });
    });
  }

  /** Call while a view shows lyrics; the returned function says it stopped. */
  watch(): () => void {
    // Views call this from an effect: reading the count there would make that effect
    // depend on it and run again forever.
    untrack(() => this.viewers++);
    return () => untrack(() => this.viewers--);
  }

  private async load(key: string, track: Track) {
    this.key = key;
    this.track = track;
    this.lyrics = null;
    this.error = null;
    this.offset = 0;
    this.loading = true;
    void lyricsOffset(track)
      .then((ms) => {
        if (this.key === key) this.offset = ms;
      })
      .catch(() => {});
    try {
      const found = await fetchLyrics(track);
      if (this.key === key) this.lyrics = found;
    } catch (e) {
      if (this.key === key) this.error = t("Could not get the lyrics: {error}", { error: String(e) });
    } finally {
      if (this.key === key) this.loading = false;
    }
  }

  /** Looks again, for example after a network error. */
  retry() {
    this.key = null;
  }

  /** Whether there are timed lines of the song playing now to move. */
  get timed(): boolean {
    const track = playerStore.state.track;
    return !!track && keyOf(track) === this.key && (this.lyrics?.synced.length ?? 0) > 0;
  }

  /** Whether this song has words Melo can write in Latin letters. */
  get latinable(): boolean {
    const l = this.lyrics;
    return !!l && (l.synced.some((x) => canRomanize(x.text)) || canRomanize(l.plain ?? ""));
  }

  /** Moves the lyrics by `ms`: positive later, negative earlier. */
  nudge(ms: number) {
    if (!this.timed) return;
    this.setOffset(this.offset + ms);
  }

  setOffset(ms: number) {
    const track = this.track;
    if (!track || !this.timed) return;
    this.offset = Math.max(-LIMIT_MS, Math.min(LIMIT_MS, Math.round(ms)));
    this.say(describe(this.offset));
    // Saved once the listener stops pressing.
    clearTimeout(this.saveTimer);
    const at = this.offset;
    tell(keyOf(track), at);
    this.saveTimer = setTimeout(() => void setLyricsOffset(track, at).catch(() => {}), 600);
  }

  /**
   * The listener pressed the moment a line starts in the music. Whichever line is nearest
   * that moment (the one highlighted, or the next) is moved to start exactly then.
   */
  tap() {
    if (!this.timed) return;
    const lines = this.lyrics?.synced;
    if (!lines || lines.length === 0) return;
    const now = this.clock.now();
    const shaped = shape(lines, this.offset).lines;
    const at = lineAt(shaped, now);
    const near = [shaped[at], shaped[at + 1]].filter((l) => l !== undefined);
    const best = near.sort((a, b) => Math.abs(a.start - now) - Math.abs(b.start - now))[0];
    if (!best) return;
    const raw = lines[best.index]!.start_ms;
    this.setOffset(now - raw);
  }

  private say(text: string) {
    this.note = text;
    clearTimeout(this.noteTimer);
    this.noteTimer = setTimeout(() => (this.note = null), 1_600);
  }

  /** Every set of lyrics that may be this song's; other names search under those. */
  candidates(title?: string, artist?: string): Promise<LyricsCandidate[]> {
    const track = this.track ?? (playerStore.state.track as Track | null);
    if (!track) return Promise.resolve([]);
    return lyricsCandidates($state.snapshot(track) as Track, title, artist);
  }

  /** Keeps these lyrics for the song from now on. */
  async choose(lyrics: Lyrics) {
    const track = this.track;
    if (!track) return;
    this.lyrics = lyrics;
    this.error = null;
    await chooseLyrics(track, $state.snapshot(lyrics) as Lyrics);
    tell(keyOf(track));
    this.say(t("Melo will use these lyrics for this song"));
  }

  /** Lyrics from a file the listener picked. */
  async chooseFile(file: File) {
    const lyrics = await lyricsFromText(await file.text());
    if (lyrics.synced.length === 0 && !lyrics.plain?.trim()) throw new Error(t("This file has no lyrics in it."));
    await this.choose(lyrics);
  }

  /** Forgets the lyrics picked by hand and finds them again. */
  async automatic() {
    const track = this.track;
    if (!track) return;
    await chooseLyrics(track, null);
    tell(keyOf(track));
    this.key = null;
  }
}

/** "Lyrics 0.3 s later", "Lyrics 1.2 s earlier", "Lyrics on time". */
export function describe(ms: number): string {
  if (ms === 0) return t("Lyrics as found");
  const s = (Math.abs(ms) / 1000).toFixed(1);
  return ms > 0 ? t("Lyrics {seconds} s later", { seconds: s }) : t("Lyrics {seconds} s earlier", { seconds: s });
}

export const lyricsStore = new LyricsStore();
