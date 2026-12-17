// YouTube Music search, kept outside the screen so results survive switching screens.

import { onYouTubeDownload, youtubePlay, youtubeSearch } from "./api";
import type { YouTubeAction, YouTubeSong } from "./types";

class SearchStore {
  query = $state("");
  /** The query the results are for. */
  searched = $state("");
  results = $state<YouTubeSong[]>([]);
  searching = $state(false);
  error = $state<string | null>(null);
  /** Songs being fetched, with how far along each is, 0 to 1, or null when unknown. */
  loading = $state<Record<string, number | null>>({});
  private latest = 0;

  async search(query: string) {
    const q = query.trim();
    if (!q) return;
    const ticket = ++this.latest;
    this.searching = true;
    this.error = null;
    try {
      const results = await youtubeSearch(q);
      if (ticket !== this.latest) return;
      this.results = results;
      this.searched = q;
    } catch (e) {
      if (ticket === this.latest) this.error = `Could not search YouTube Music: ${String(e)}`;
    } finally {
      if (ticket === this.latest) this.searching = false;
    }
  }

  async play(song: YouTubeSong, action: YouTubeAction) {
    this.loading[song.video_id] = null;
    this.error = null;
    try {
      await youtubePlay(song, action);
    } catch (e) {
      this.error = `Could not play “${song.title}”: ${String(e)}`;
    } finally {
      delete this.loading[song.video_id];
    }
  }

  connect(): Promise<() => void> {
    return onYouTubeDownload((p) => {
      if (p.video_id in this.loading) {
        this.loading[p.video_id] = p.total ? Math.min(1, p.received / p.total) : null;
      }
    });
  }
}

export const searchStore = new SearchStore();
