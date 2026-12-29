// Spotify as the UI sees it: the signed-in account, the library once loaded, and the
// playlist the user has opened, kept outside the screens so they survive switching screens.
// Spotify songs play through their match on YouTube Music.

import { t } from "./i18n.svelte";
import { SongList, type Part } from "./song-list.svelte";
import { Reconnect, unreachable } from "./reconnect";

import {
  spotifyLiked,
  spotifyPlay,
  spotifyPlayRest,
  spotifyPlaylist,
  spotifyPlaylists,
  spotifySession,
} from "./api";
import type {
  SpotifyPlaylist,
  SpotifyPlaylistPage,
  SpotifySession,
  SpotifySong,
  YouTubeAction,
} from "./types";

/** The screens a playlist can be opened on. */
type Screen = "library" | "search";

class SpotifyStore {
  session = $state<SpotifySession>({ signed_in: false, username: null, display_name: null });
  /** Liked Songs, newest first, or null until loaded. */
  liked = $state<SpotifySong[] | null>(null);
  /** The playlists in the library, or null until loaded. */
  playlists = $state<SpotifyPlaylist[] | null>(null);
  /** The playlist being shown, with its songs, and the screen it was opened on. */
  open = $state.raw<(SpotifyPlaylistPage & { playlist: SpotifyPlaylist; from: Screen }) | null>(null);
  loading = $state(false);
  /** The last thing that went wrong, shown on whichever screen is open. */
  error = $state<string | null>(null);
  private readonly reconnect = new Reconnect(() => {
    if (this.session.signed_in) void this.loadPlaylists();
  });

  async refreshSession() {
    try {
      const next = await spotifySession();
      if (
        next.username !== this.session.username ||
        next.signed_in !== this.session.signed_in
      ) {
        this.liked = null;
        this.playlists = null;
        this.open = null;
      }
      // Only when something changed: screens load again when the session does, and loading
      // checks the session when it fails, so a new copy each time went round without end.
      if (
        next.signed_in !== this.session.signed_in ||
        next.username !== this.session.username ||
        next.display_name !== this.session.display_name
      ) {
        this.session = next;
      }
    } catch (e) {
      this.error = t("Could not check your Spotify account: {error}", { error: String(e) });
    }
  }

  async loadLiked(again = false) {
    if (this.liked && !again) return;
    await this.load("load your Liked Songs", async () => {
      this.liked = await spotifyLiked();
    });
  }

  async loadPlaylists(again = false) {
    if (this.playlists && !again) return;
    await this.load("load your playlists", async () => {
      try {
        this.playlists = await spotifyPlaylists();
        this.reconnect.stop();
      } catch (e) {
        if (unreachable(e)) this.reconnect.wait();
        else this.reconnect.stop();
        throw e;
      }
    });
  }

  async openPlaylist(playlist: SpotifyPlaylist, from: Screen) {
    // Show the name and cover at once; the songs follow.
    this.open = { playlist, songs: [], next: null, from };
    await this.load(t("open “{name}”", { name: playlist.name }), async () => {
      const page = await spotifyPlaylist(playlist.uri);
      if (this.open?.playlist.uri === playlist.uri)
        this.open = { ...page, playlist: page.playlist ?? playlist, from };
    });
  }

  /** Plays a playlist without opening it. */
  async playPlaylist(playlist: SpotifyPlaylist) {
    await this.load(t("play “{name}”", { name: playlist.name }), async () => {
      const page = await spotifyPlaylist(playlist.uri);
      await spotifyList(playlist, page).playAll("play");
    });
  }

  close() {
    this.open = null;
  }

  /** Gives the queue the songs are in, for adding more of the same list. */
  async play(songs: SpotifySong[], action: YouTubeAction, start = 0): Promise<number | null> {
    this.error = null;
    try {
      return await spotifyPlay(songs, action, start);
    } catch (e) {
      this.error = t("Could not play that: {error}", { error: String(e) });
      return null;
    }
  }

  private async load(what: string, run: () => Promise<void>) {
    this.loading = true;
    this.error = null;
    try {
      await run();
    } catch (e) {
      this.error = t("Could not {what}: {error}", { what: t(what), error: String(e) });
      // A sign-in Spotify no longer accepts is cleared by the app; show that.
      await this.refreshSession();
    } finally {
      this.loading = false;
    }
  }
}

export const spotify = new SpotifyStore();

const spotifyWays = {
  fields: (s: SpotifySong) => ({ title: s.title, artist: s.artists.join(", "), album: s.album, ms: s.duration_ms }),
  play: (songs: SpotifySong[], start: number, add: boolean) => spotify.play(songs, add ? "enqueue" : "play", start),
  rest: spotifyPlayRest,
};

/** A Spotify playlist as a list to search, sort and play, with its first part loaded. */
export function spotifyList(playlist: SpotifyPlaylist, page: SpotifyPlaylistPage): SongList<SpotifySong> {
  const part = (p: SpotifyPlaylistPage): Part<SpotifySong> => {
    const from = p.next;
    return { items: p.songs, next: from === null ? null : async () => part(await spotifyPlaylist(playlist.uri, from)) };
  };
  return new SongList({ ...spotifyWays, id: playlist.uri, first: part(page), total: playlist.length || null });
}

/** The Spotify account's liked songs, which come whole. */
export function spotifyLikedList(songs: SpotifySong[]): SongList<SpotifySong> {
  return new SongList({ ...spotifyWays, id: "spotify:liked", first: { items: songs, next: null } });
}
