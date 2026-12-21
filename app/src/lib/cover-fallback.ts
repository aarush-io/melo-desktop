import { youtubeBrowse } from "./api";
import type { YouTubeBrowse, YouTubePage } from "./types";

/**
 * Where to find another picture when a cover's address is missing or dead. YouTube Music
 * hands out cover addresses that stop working (a playlist owner changes its picture, an
 * image is taken down), and a pin or a recent item keeps the address it was saved with.
 */
export type CoverFallback = { video: string } | { browse: YouTubeBrowse };

/** A song's cover from its video, when the song itself gives none. */
export function songFallback(track: { video_id?: string | null }): CoverFallback | undefined {
  return track.video_id ? { video: track.video_id } : undefined;
}

/** The picture of an album, playlist or artist page; moods and categories have none. */
export function pageFallback(browse: YouTubeBrowse | null | undefined): CoverFallback | undefined {
  return browse ? { browse } : undefined;
}

export function fallbackKey(f: CoverFallback | undefined): string {
  if (!f) return "";
  return "video" in f ? `v:${f.video}` : `b:${f.browse.browse_id}:${f.browse.params ?? ""}`;
}

const found = new Map<string, Promise<string | null>>();
const LIMIT = 200;

// Pages are looked up a few at a time, so a library full of missing covers can't flood YouTube.
let running = 0;
const waiting: (() => void)[] = [];
async function slot<T>(work: () => Promise<T>): Promise<T> {
  if (running >= 3) await new Promise<void>((go) => waiting.push(go));
  running++;
  try {
    return await work();
  } finally {
    running--;
    waiting.shift()?.();
  }
}

/** An image without its size: Google's image server puts the size after the last `=`. */
function imageId(url: string): string {
  const at = url.lastIndexOf("=");
  return url.includes("googleusercontent.com/") && at > 0 ? url.slice(0, at) : url.split("?")[0]!;
}

/** The first picture on a page that isn't the one that failed: its header, then its songs. */
function pictureOn(page: YouTubePage, except: string | null): string | null {
  const dead = except ? imageId(except) : null;
  const fresh = (u: string | null | undefined): u is string => !!u && imageId(u) !== dead;
  const header = page.header?.thumbnail;
  if (fresh(header)) return header;
  for (const shelf of page.shelves) {
    for (const item of shelf.items) {
      if (item.type !== "song") continue;
      if (fresh(item.thumbnail)) return item.thumbnail;
      if (item.video_id) return videoThumb(item.video_id);
    }
  }
  return null;
}

/** YouTube's still from a video: there for every video, unlike a song's square cover. */
function videoThumb(id: string): string {
  return `https://i.ytimg.com/vi/${encodeURIComponent(id)}/mqdefault.jpg`;
}

/** Another address for a cover, or `null` when there is none. Cached. */
export function findCover(f: CoverFallback, except: string | null): Promise<string | null> {
  if ("video" in f) return Promise.resolve(videoThumb(f.video));
  const key = `${fallbackKey(f)}|${except ?? ""}`;
  let promise = found.get(key);
  if (!promise) {
    promise = slot(() => youtubeBrowse(f.browse))
      .then((page) => pictureOn(page, except))
      .catch(() => null);
    if (found.size >= LIMIT) found.delete(found.keys().next().value!);
    found.set(key, promise);
  }
  return promise;
}
