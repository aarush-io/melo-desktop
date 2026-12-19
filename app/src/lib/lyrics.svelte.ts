// Lyrics for the song playing, fetched once per song while something shows them.

import { t } from "./i18n.svelte";

import { untrack } from "svelte";

import { lyrics as fetchLyrics } from "./api";
import { playerStore } from "./player.svelte";
import type { Lyrics, Track } from "./types";

function keyOf(track: Track): string {
  return track.video_id ? `yt:${track.video_id}` : `id:${track.id}`;
}

class LyricsStore {
  /** The song these lyrics belong to. */
  key = $state<string | null>(null);
  lyrics = $state<Lyrics | null>(null);
  loading = $state(false);
  error = $state<string | null>(null);
  /** How many views show lyrics now; nothing is fetched while it is 0. */
  private viewers = $state(0);

  constructor() {
    $effect.root(() => {
      $effect(() => {
        const track = playerStore.state.track;
        if (this.viewers === 0 || !track) return;
        const key = keyOf(track);
        if (key === this.key) return;
        void this.load(key, $state.snapshot(track) as Track);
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
    this.lyrics = null;
    this.error = null;
    this.loading = true;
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
}

export const lyricsStore = new LyricsStore();
