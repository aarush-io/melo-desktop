// YouTube Music search, and Spotify's when signed in, kept outside the screen so results
// survive switching screens.

import { t } from "./i18n.svelte";
import { nav } from "./nav.svelte";

import {
  addonSearch,
  spotifySearch,
  youtubeMore,
  youtubeSearch,
  youtubeSuggestions,
} from "./api";
import type {
  AddonRow,
  SpotifySearch,
  YouTubeItem,
  YouTubeSearchFilter,
  YouTubeShelf,
} from "./types";

export type SearchTab = "all" | YouTubeSearchFilter | "spotify" | "addons";

class SearchStore {
  query = $state("");
  tab = $state<SearchTab>("all");
  /** The query the results are for. */
  searched = $state("");
  /** What "All" shows: a shelf for each kind, best match first. */
  shelves = $state<YouTubeShelf[]>([]);
  /** What one kind's tab shows. */
  items = $state<YouTubeItem[]>([]);
  continuation = $state<string | null>(null);
  /** What the Spotify tab shows. */
  spotify = $state<SpotifySearch>({ songs: [], playlists: [] });
  /** What the Add-ons tab shows. */
  addonRows = $state<AddonRow[]>([]);
  suggestions = $state<string[]>([]);
  searching = $state(false);
  loadingMore = $state(false);
  error = $state<string | null>(null);
  private latest = 0;
  private suggestTicket = 0;

  async search(query = this.query, tab = this.tab) {
    const q = query.trim();
    if (!q) return;
    const ticket = ++this.latest;
    this.query = q;
    this.tab = tab;
    this.searching = true;
    this.error = null;
    this.suggestions = [];
    try {
      if (tab === "addons") {
        const found = await addonSearch(q);
        if (ticket !== this.latest) return;
        this.addonRows = found;
        this.searched = q;
        return;
      }
      if (tab === "spotify") {
        const found = await spotifySearch(q);
        if (ticket !== this.latest) return;
        this.spotify = found;
        this.searched = q;
        return;
      }
      const found = await youtubeSearch(q, tab === "all" ? null : tab);
      if (ticket !== this.latest) return;
      this.shelves = found.shelves;
      this.items = found.items;
      this.continuation = found.continuation;
      this.searched = q;
    } catch (e) {
      if (ticket === this.latest) {
        const where = tab === "spotify" ? "Spotify" : tab === "addons" ? t("your add-ons") : "YouTube Music";
        this.error = t("Could not search {where}: {error}", { where, error: String(e) });
      }
    } finally {
      if (ticket === this.latest) this.searching = false;
    }
  }

  async more() {
    const token = this.continuation;
    if (!token || this.loadingMore) return;
    const ticket = this.latest;
    this.loadingMore = true;
    try {
      const next = await youtubeMore("search", token);
      if (ticket !== this.latest) return;
      this.items = [
        ...this.items,
        ...next.items,
        ...next.shelves.flatMap((s) => s.items),
      ];
      this.continuation = next.continuation;
    } catch (e) {
      if (ticket === this.latest)
        this.error = t("Could not load more results: {error}", { error: String(e) });
    } finally {
      this.loadingMore = false;
    }
  }

  async suggest(input: string) {
    const ticket = ++this.suggestTicket;
    if (!input.trim()) {
      this.suggestions = [];
      return;
    }
    const found = await youtubeSuggestions(input).catch(() => []);
    if (ticket === this.suggestTicket) this.suggestions = found.slice(0, 8);
  }

  clearSuggestions() {
    this.suggestTicket++;
    this.suggestions = [];
  }
}

export const searchStore = new SearchStore();

/** Goes to Search and looks for `query`. */
export function searchFor(query: string, tab?: SearchTab) {
  nav.go("search");
  void searchStore.search(query, tab);
}
