// Home's feed from YouTube Music, kept for the whole session: leaving Home for Library or
// Search and coming back shows it as it was, where it was, without loading it again.

import { youtubeBrowse, youtubeMore } from "./api";
import { t } from "./i18n.svelte";
import { Reconnect, unreachable } from "./reconnect";
import { pages } from "./youtube.svelte";
import type { YouTubeBrowse, YouTubePage, YouTubeShelf } from "./types";

/** After this long away, Home looks for a newer feed, quietly, keeping the one shown. */
const FRESH_MS = 30 * 60_000;

class HomeFeed {
  page = $state<YouTubePage | null>(null);
  /** Shelves added below the first page as the listener scrolls. */
  extra = $state<YouTubeShelf[]>([]);
  /** The whole feed, without a mood chip, which the dial is made from. */
  base = $state<YouTubeShelf[]>([]);
  token = $state<string | null>(null);
  chip = $state<YouTubeBrowse | null>(null);
  loading = $state(false);
  loadingMore = $state(false);
  error = $state<string | null>(null);
  /** Where Home was scrolled to when it was left. */
  scroll = 0;

  private account: number | null = null;
  private loadedAt = 0;
  private ticket = 0;
  private readonly reconnect = new Reconnect(() => void this.load(this.chip ?? pages.home, true));

  /** Home opened: loads only if there is nothing yet, the account changed, or it is old. */
  open(account: number) {
    if (account !== this.account) {
      this.account = account;
      this.chip = null;
      this.scroll = 0;
      void this.load(pages.home);
    } else if (Date.now() - this.loadedAt > FRESH_MS && !this.loading) {
      void this.load(this.chip ?? pages.home, true);
    }
  }

  /** Loads a page of the feed; `quiet` keeps what is shown until the new one is here. */
  async load(target: YouTubeBrowse, quiet = false) {
    const mine = ++this.ticket;
    if (!quiet) {
      this.loading = true;
      this.error = null;
    }
    try {
      const next = await youtubeBrowse(target);
      if (mine !== this.ticket) return;
      this.page = next;
      this.extra = [];
      if (target === pages.home) this.base = next.shelves;
      this.token = next.continuation;
      this.loadedAt = Date.now();
      this.error = null;
      this.reconnect.stop();
    } catch (e) {
      if (mine !== this.ticket) return;
      // A quiet try that fails keeps what is shown, an earlier error included.
      if (!quiet) {
        this.error = unreachable(e)
          ? t("Can't reach YouTube Music. Melo keeps trying.")
          : t("Could not load this page: {error}", { error: String(e) });
      }
      if (unreachable(e)) this.reconnect.wait();
      else this.reconnect.stop();
    } finally {
      if (mine === this.ticket) this.loading = false;
    }
  }

  async more() {
    if (!this.token || this.loadingMore || this.loading) return;
    this.loadingMore = true;
    try {
      const next = await youtubeMore("browse", this.token);
      this.extra = [...this.extra, ...next.shelves];
      if (this.chip === null) this.base = [...this.base, ...next.shelves];
      this.token = next.continuation;
    } catch {
      this.token = null;
    } finally {
      this.loadingMore = false;
    }
  }

  pickChip(next: YouTubeBrowse) {
    const same = this.chip && this.chip.browse_id === next.browse_id && this.chip.params === next.params;
    this.chip = same ? null : next;
    this.scroll = 0;
    void this.load(this.chip ?? pages.home);
  }
}

export const homeFeed = new HomeFeed();
