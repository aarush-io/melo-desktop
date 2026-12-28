// The listener's pins: playlists, albums, artists and mixes kept at hand in the sidebar
// and, later, at the front of Home's Speed Dial. Stored by the app, in the listener's order.

import { t } from "./i18n.svelte";
import { movePin, onPinsChanged, pin, pins as loadPins, unpin } from "./api";
import { nav } from "./nav.svelte";
import { spotify } from "./spotify.svelte";
import { youtube } from "./youtube.svelte";
import type { MenuEntry } from "./menu.svelte";
import type { Album, Pin, PinItem, SpotifyPlaylist, YouTubeCard } from "./types";

/** Kinds of YouTube Music card that can be pinned: the ones that open a page of music. */
const pinnable = new Set(["album", "artist", "playlist"]);

export function youtubePin(card: YouTubeCard): Pin | null {
  if (!pinnable.has(card.kind)) return null;
  return {
    key: `youtube:${card.browse.browse_id}`,
    item: {
      source: "youtube",
      kind: card.kind,
      title: card.title,
      subtitle: card.subtitle,
      art_url: card.thumbnail,
      browse: card.browse,
      play_playlist_id: card.play_playlist_id,
    },
  };
}

export function spotifyPin(playlist: SpotifyPlaylist): Pin {
  return {
    key: playlist.uri,
    item: {
      source: "spotify",
      kind: "playlist",
      title: playlist.name,
      subtitle: playlist.owner,
      art_url: playlist.cover,
      playlist,
    },
  };
}

export function albumPin(album: Album): Pin {
  return {
    key: `local-album:${album.id}`,
    item: {
      source: "local",
      kind: "album",
      title: album.title,
      subtitle: album.artist,
      art: album.art,
      album_id: album.id,
    },
  };
}

/** What a pin is, for the line under its name: "Playlist · Spotify". */
export function pinKind(item: PinItem): string {
  const kind = { album: t("Album"), artist: t("Artist"), playlist: t("Playlist") }[
    item.kind as "album" | "artist" | "playlist"
  ];
  const source = { youtube: "YouTube Music", spotify: "Spotify", local: t("This computer") }[item.source];
  return kind ? `${kind} · ${source}` : source;
}

/** The Pin or Unpin entry of a right-click menu. */
export function pinEntry(p: Pin, divider = true): MenuEntry {
  return {
    label: pinStore.has(p.key) ? t("Unpin") : t("Pin to the sidebar"),
    icon: "pin",
    divider,
    run: () => void pinStore.toggle(p),
  };
}

class PinStore {
  list = $state<Pin[]>([]);
  error = $state<string | null>(null);
  /** A local album the Library screen should open, set when its pin is picked. */
  albumToOpen = $state<number | null>(null);

  async connect(): Promise<() => void> {
    const unlisten = await onPinsChanged(() => void this.refresh());
    await this.refresh();
    return unlisten;
  }

  async refresh() {
    try {
      this.list = await loadPins();
    } catch (e) {
      this.error = t("Could not load your pins: {error}", { error: String(e) });
    }
  }

  has(key: string): boolean {
    return this.list.some((p) => p.key === key);
  }

  async toggle(p: Pin) {
    await this.attempt(() => (this.has(p.key) ? unpin(p.key) : pin(p.key, p.item)));
  }

  /** Gives a pin a new name, when there is one. */
  async rename(key: string, title: string) {
    const p = this.list.find((p) => p.key === key);
    if (p) await this.attempt(() => pin(key, { ...p.item, title }));
  }

  /** Takes a pin away, when there is one. */
  async drop(key: string) {
    if (this.has(key)) await this.attempt(() => unpin(key));
  }

  async move(key: string, to: number) {
    await this.attempt(() => movePin(key, to));
  }

  /** Opens what a pin stands for, on the screen it belongs to. */
  open(p: Pin) {
    const item = p.item;
    if (item.source === "youtube") {
      youtube.open(item.browse);
    } else if (item.source === "spotify") {
      nav.go("library");
      void spotify.openPlaylist(item.playlist, "library");
    } else {
      nav.go("library");
      this.albumToOpen = item.album_id;
    }
  }

  private async attempt(run: () => Promise<void>) {
    this.error = null;
    try {
      await run();
      await this.refresh();
    } catch (e) {
      this.error = t("Could not change your pins: {error}", { error: String(e) });
    }
  }
}

export const pinStore = new PinStore();
