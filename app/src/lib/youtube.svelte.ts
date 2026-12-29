// YouTube Music as the UI sees it: the signed-in account, songs being fetched, and the
// pages the user has opened, kept outside the screens so they survive switching screens.

import { demoView } from "./demo";
import { t } from "./i18n.svelte";
import { notes } from "./notes.svelte";
import { Reconnect } from "./reconnect";

import {
  onYouTubeDownload,
  onYouTubeRefused,
  onYouTubeRestFailed,
  onYouTubeSession,
  youtubePlay,
  youtubePlayPlaylist,
  youtubeRadio,
  youtubeSession,
} from "./api";
import type { YouTubeAction, YouTubeBrowse, YouTubeSession, YouTubeSong } from "./types";

class YouTubeStore {
  session = $state<YouTubeSession>({ signed_in: false, account: null });
  /** Songs being downloaded, with how far along each is, 0 to 1, or null when unknown. */
  progress = $state<Record<string, number | null>>({});
  /** Google turned the last sign-in away, and the message about it is open. */
  refused = $state(demoView() === "refused");
  /** The last thing that went wrong, shown on whichever screen is open. */
  error = $state<string | null>(null);
  /** The pages opened from Home, Search or the Library, the last one showing. */
  pages = $state<YouTubeBrowse[]>([]);
  /** Bumped whenever the account changes, so screens can load again. */
  accountChanges = $state(0);
  /** Told of an account change before the screens are. */
  onaccount: (() => void)[] = [];
  private readonly reconnect = new Reconnect(() => void this.refreshSession());

  async refreshSession() {
    try {
      const next = await youtubeSession();
      // Signed in, but who could not be read (no network): keep who it was and ask again.
      if (next.signed_in && !next.account) {
        next.account = this.session.account;
        this.reconnect.wait();
      } else {
        this.reconnect.stop();
      }
      const changed =
        next.signed_in !== this.session.signed_in ||
        next.account?.auth_user !== this.session.account?.auth_user ||
        next.account?.page_id !== this.session.account?.page_id;
      this.session = next;
      if (changed) {
        // First, so what is known of the old account is gone before screens load again.
        this.onaccount.forEach((told) => told());
        this.accountChanges++;
      }
    } catch (e) {
      this.error = t("Could not check your YouTube Music account: {error}", { error: String(e) });
    }
  }

  async connect(): Promise<() => void> {
    const unlisten = await Promise.all([
      onYouTubeSession(() => void this.refreshSession()),
      onYouTubeRefused(() => (this.refused = true)),
      onYouTubeRestFailed(() =>
        notes.show(t("Only the first part of the playlist is in the queue. The connection was lost."), { error: true }),
      ),
      onYouTubeDownload((p) => {
        if (p.total != null && p.received >= p.total) {
          delete this.progress[p.video_id];
        } else {
          this.progress[p.video_id] = p.total ? Math.min(1, p.received / p.total) : null;
        }
      }),
    ]);
    await this.refreshSession();
    return () => unlisten.forEach((u) => u());
  }

  open(page: YouTubeBrowse) {
    this.pages = [...this.pages, page];
  }

  back() {
    this.pages = this.pages.slice(0, -1);
  }

  closePages() {
    this.pages = [];
  }

  /** Gives the queue the songs are in, for adding more of the same list. */
  async play(songs: YouTubeSong[], action: YouTubeAction, start = 0): Promise<number | null> {
    let queue: number | null = null;
    await this.attempt("play that", async () => {
      queue = await youtubePlay(songs, action, start);
    });
    return queue;
  }

  async playPlaylist(playlistId: string, action: YouTubeAction, shuffle = false) {
    await this.attempt("play that", () => youtubePlayPlaylist(playlistId, action, shuffle));
  }

  async radio(song: YouTubeSong) {
    await this.attempt(t("start a radio from “{title}”", { title: song.title }), () => youtubeRadio(song));
  }

  private async attempt(what: string, run: () => Promise<void>) {
    this.error = null;
    try {
      await run();
    } catch (e) {
      this.error = t("Could not {what}: {error}", { what: t(what), error: String(e) });
    }
  }
}

export const youtube = new YouTubeStore();

/** A song from a page or a search, without the list's own `type` tag. */
export function plainSong(song: YouTubeSong & { type?: string }): YouTubeSong {
  const { type: _type, ...rest } = song;
  return rest;
}

const page = (browse_id: string) => ({ browse_id, params: null });

/** YouTube Music's own pages that Melo links to. */
export const pages = {
  home: page("FEmusic_home"),
  moods: page("FEmusic_moods_and_genres"),
  playlists: page("FEmusic_liked_playlists"),
  likedSongs: page("VLLM"),
  songs: page("FEmusic_liked_videos"),
  albums: page("FEmusic_liked_albums"),
  artists: page("FEmusic_library_corpus_track_artists"),
  history: page("FEmusic_history"),
} satisfies Record<string, YouTubeBrowse>;
