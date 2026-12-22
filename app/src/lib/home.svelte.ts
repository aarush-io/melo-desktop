// What Home shows above YouTube Music's own shelves: the dial (Speed Dial, Artists and
// Mixes), built from the listener's pins and the music in their Home feed.

import { pageFallback, type CoverFallback } from "./cover-fallback";
import { t } from "./i18n.svelte";
import { copy, type MenuEntry } from "./menu.svelte";
import { pinEntry, pinStore, youtubePin } from "./pins.svelte";
import { plainSong, youtube } from "./youtube.svelte";
import type { Pin, YouTubeCard, YouTubeItem, YouTubeShelf, YouTubeSong } from "./types";

/** One square in the dial. */
export interface DialTile {
  key: string;
  title: string;
  subtitle: string | null;
  /** A cover on the web. */
  url: string | null;
  /** A cover in Melo's art cache. */
  art: string | null;
  /** Where to find a picture when the cover is missing or dead. */
  fallback?: CoverFallback;
  round: boolean;
  pinned: boolean;
  open: () => void;
  play?: () => void;
  menu: () => MenuEntry[];
}

export type DialView = "speed" | "artists" | "mixes";

/** Shelves whose music suits the Speed Dial best, by their title on YouTube Music. */
const dialShelves = /speed dial|listen again|schnellwahl|marcación rápida|accès rapide|chiamata rapida|discagem rápida/i;
const mixWords = /mix|radio|daily|discover|replay|on repeat/i;

export function pinTile(p: Pin): DialTile {
  const item = p.item;
  return {
    key: p.key,
    title: item.title,
    subtitle: item.subtitle,
    url: item.source === "local" ? null : item.art_url,
    art: item.source === "local" ? item.art : null,
    fallback: item.source === "youtube" ? pageFallback(item.browse) : undefined,
    round: item.kind === "artist",
    pinned: true,
    open: () => pinStore.open(p),
    play:
      item.source === "youtube" && item.play_playlist_id
        ? () => void youtube.playPlaylist(item.play_playlist_id!, "play")
        : undefined,
    menu: () => [{ label: t("Open"), icon: "forward", run: () => pinStore.open(p) }, pinEntry(p)],
  };
}

export function cardTile(card: YouTubeCard): DialTile {
  const p = youtubePin(card);
  return {
    key: `youtube:${card.browse.browse_id}`,
    title: card.title,
    subtitle: card.subtitle,
    url: card.thumbnail,
    art: null,
    fallback: card.kind === "category" ? undefined : pageFallback(card.browse),
    round: card.kind === "artist" || card.kind === "profile",
    pinned: false,
    open: () => youtube.open(card.browse),
    play: card.play_playlist_id ? () => void youtube.playPlaylist(card.play_playlist_id!, "play") : undefined,
    menu: () => {
      const list: MenuEntry[] = [{ label: t("Open"), icon: "forward", run: () => youtube.open(card.browse) }];
      if (card.play_playlist_id) {
        const id = card.play_playlist_id;
        list.push({ label: t("Add to queue"), icon: "plus", run: () => void youtube.playPlaylist(id, "enqueue") });
      }
      if (p) list.push(pinEntry(p));
      list.push({
        label: t("Copy link"),
        icon: "link",
        divider: !p,
        run: () => copy(`https://music.youtube.com/browse/${card.browse.browse_id}`),
      });
      return list;
    },
  };
}

export function songTile(song: YouTubeSong): DialTile {
  return {
    key: `song:${song.video_id}`,
    title: song.title,
    subtitle: song.artist,
    url: song.thumbnail,
    art: null,
    fallback: { video: song.video_id },
    round: false,
    pinned: false,
    open: () => void youtube.play([song], "play"),
    play: () => void youtube.play([song], "play"),
    menu: () => [
      { label: t("Play next"), icon: "playNext", run: () => void youtube.play([song], "play_next") },
      { label: t("Add to queue"), icon: "plus", run: () => void youtube.play([song], "enqueue") },
      { label: t("Start a radio from this song"), icon: "radio", run: () => void youtube.radio(song) },
      {
        label: t("Copy link"),
        icon: "link",
        divider: true,
        run: () => copy(`https://music.youtube.com/watch?v=${song.video_id}`),
      },
    ],
  };
}

/** An artist named on a song, for the Artists view; its picture comes later. */
function artistTile(id: string, name: string): DialTile {
  const browse = { browse_id: id, params: null };
  return {
    key: `youtube:${id}`,
    title: name,
    subtitle: t("Artist"),
    url: null,
    art: null,
    fallback: { browse },
    round: true,
    pinned: false,
    open: () => youtube.open(browse),
    menu: () => [
      { label: t("Open"), icon: "forward", run: () => youtube.open(browse) },
      pinEntry({
        key: `youtube:${id}`,
        item: { source: "youtube", kind: "artist", title: name, subtitle: null, art_url: null, browse, play_playlist_id: null },
      }),
    ],
  };
}

function itemTile(item: YouTubeItem): DialTile | null {
  if (item.type === "song") return songTile(plainSong(item));
  if (item.kind === "category") return null;
  return cardTile(item);
}

/** Every item in the feed, the dial's own shelves first. */
function feed(shelves: YouTubeShelf[]): YouTubeItem[] {
  const first = shelves.filter((s) => s.title && dialShelves.test(s.title));
  const rest = shelves.filter((s) => !first.includes(s));
  return [...first, ...rest].flatMap((s) => s.items);
}

function unique(tiles: (DialTile | null)[]): DialTile[] {
  const seen = new Set<string>();
  return tiles.filter((tile): tile is DialTile => {
    if (!tile || seen.has(tile.key)) return false;
    seen.add(tile.key);
    return true;
  });
}

/** The tiles of one view of the dial, pins first. `deal` reshuffles everything after them. */
export function dialTiles(view: DialView, shelves: YouTubeShelf[], pins: Pin[], deal: number): DialTile[] {
  const items = feed(shelves);
  let pinned: DialTile[];
  let fill: (DialTile | null)[];
  if (view === "artists") {
    pinned = pins.filter((p) => p.item.kind === "artist").map(pinTile);
    // Artist cards first, then the artists named on the feed's songs, most named first.
    const cards = items.flatMap((i) => (i.type === "card" && i.kind === "artist" ? [cardTile(i)] : []));
    const named = new Map<string, { name: string; count: number }>();
    for (const i of items) {
      if (i.type !== "song") continue;
      for (const a of i.artists) {
        if (!a.browse_id) continue;
        const seen = named.get(a.browse_id);
        named.set(a.browse_id, { name: a.name, count: (seen?.count ?? 0) + 1 });
      }
    }
    const linked = [...named.entries()].sort((a, b) => b[1].count - a[1].count).map(([id, a]) => artistTile(id, a.name));
    fill = [...cards, ...linked];
  } else if (view === "mixes") {
    pinned = pins.filter((p) => p.item.kind === "playlist" && mixWords.test(p.item.title)).map(pinTile);
    // Playlists named as mixes, and every playlist on a shelf of mixes ("Mixed for you").
    fill = shelves.flatMap((s) => {
      const mixShelf = s.title != null && mixWords.test(s.title);
      return s.items.flatMap((i) =>
        i.type === "card" && i.kind === "playlist" && (mixShelf || mixWords.test(i.title)) ? [cardTile(i)] : [],
      );
    });
  } else {
    pinned = pins.map(pinTile);
    // Songs fill in after albums, artists and playlists, which a tile suits better.
    const cards = items.filter((i) => i.type === "card").map(itemTile);
    const songs = items.filter((i) => i.type === "song").map(itemTile);
    // Without a picture a tile says nothing at a glance, so those are left out.
    fill = [...cards, ...songs].filter((tile) => tile?.url);
  }
  const pinnedKeys = new Set(pinned.map((p) => p.key));
  const rest = unique(fill).filter((tile) => !pinnedKeys.has(tile.key));
  return [...pinned, ...shuffled(rest, deal)];
}

/** The same order for the same deal, so the dial doesn't reshuffle on every change. */
function shuffled<T>(list: T[], deal: number): T[] {
  if (deal === 0) return list;
  const out = [...list];
  let seed = deal * 9301 + 49297;
  for (let i = out.length - 1; i > 0; i--) {
    seed = (seed * 9301 + 49297) % 233280;
    const j = Math.floor((seed / 233280) * (i + 1));
    [out[i], out[j]] = [out[j]!, out[i]!];
  }
  return out;
}

/** Songs in the feed, for "I'm feeling lucky". */
export function feedSongs(shelves: YouTubeShelf[]): YouTubeSong[] {
  return feed(shelves).flatMap((i) => (i.type === "song" ? [plainSong(i)] : []));
}

/** "Good morning", "Good afternoon" or "Good evening", by the clock. */
export function greeting(now = new Date()): string {
  const hour = now.getHours();
  if (hour >= 5 && hour < 12) return t("Good morning");
  if (hour >= 12 && hour < 17) return t("Good afternoon");
  return t("Good evening");
}
