// A few colours that stand for a cover: for the colour picker's swatches and the song view's
// backdrops. The cover is drawn small and its pixels grouped by colour in OKLCH, so two
// colours that look alike count as one.

import { artUrl, coverColour, coverImage } from "./api";
import { oklchToHex, rgbToOklch, type Oklch } from "./colour";

interface HasCover {
  art?: string | null;
  art_url?: string | null;
}

/** Up to `count` colours from a track's cover: one in the art cache, or one on the web. */
export function trackPalette(track: HasCover, count = 5): Promise<string[]> {
  if (track.art) {
    const src = artUrl(track.art);
    return src ? coverPalette(src, count) : Promise.resolve([]);
  }
  const url = track.art_url;
  if (!url) return Promise.resolve([]);
  const key = `web:${url}:${count}`;
  let found = cache.get(key);
  if (!found) {
    // The app fetches it, so the page may read it; outside the app it is read as it is.
    found = coverImage(url).then(async (blob) => {
      const src = blob ? URL.createObjectURL(blob) : url;
      try {
        const pixels = await load(src);
        return pixels ? paletteOf(pixels, count) : [];
      } finally {
        if (blob) URL.revokeObjectURL(src);
      }
    });
    remember(key, found);
  }
  return found;
}

/** The one colour that stands for a track's cover, as `#rrggbb`. */
export async function trackColour(track: HasCover): Promise<string | null> {
  if (track.art) {
    const hex = await coverColour(track.art).catch(() => null);
    if (hex) return hex;
  }
  return (await trackPalette(track, 3))[0] ?? null;
}

/** A track's cover as a picture a canvas may draw and read, or null. */
export async function coverPicture(track: HasCover): Promise<HTMLImageElement | null> {
  let src = track.art ? artUrl(track.art) : null;
  let blob: Blob | null = null;
  if (!src && track.art_url) {
    blob = await coverImage(track.art_url);
    src = blob ? URL.createObjectURL(blob) : track.art_url;
  }
  if (!src) return null;
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.src = src;
  try {
    await img.decode();
    return img;
  } catch {
    return null;
  } finally {
    if (blob) URL.revokeObjectURL(src);
  }
}

function remember(key: string, found: Promise<string[]>) {
  cache.set(key, found);
  if (cache.size > 40) cache.delete(cache.keys().next().value as string);
}

const SIZE = 32;
const cache = new Map<string, Promise<string[]>>();

/** Up to `count` colours from the image at `src`, the most common and most colourful first. */
export function coverPalette(src: string, count = 5): Promise<string[]> {
  let found = cache.get(`${src}:${count}`);
  if (!found) {
    found = load(src).then((pixels) => (pixels ? paletteOf(pixels, count) : []));
    remember(`${src}:${count}`, found);
  }
  return found;
}

function load(src: string): Promise<Uint8ClampedArray | null> {
  return new Promise((done) => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      try {
        const canvas = document.createElement("canvas");
        canvas.width = canvas.height = SIZE;
        const g = canvas.getContext("2d", { willReadFrequently: true });
        if (!g) return done(null);
        g.drawImage(img, 0, 0, SIZE, SIZE);
        done(g.getImageData(0, 0, SIZE, SIZE).data);
      } catch {
        // A cover from another site without permission to read it.
        done(null);
      }
    };
    img.onerror = () => done(null);
    img.src = src;
  });
}

/** Groups pixels (RGBA bytes) into colours that look different, and ranks them. */
export function paletteOf(pixels: Uint8ClampedArray, count: number): string[] {
  // Buckets by lightness, chroma and hue, coarse enough to merge near-identical colours.
  const buckets = new Map<string, { sum: [number, number, number]; n: number }>();
  for (let i = 0; i < pixels.length; i += 4) {
    if ((pixels[i + 3] ?? 0) < 128) continue;
    const c = rgbToOklch([pixels[i] ?? 0, pixels[i + 1] ?? 0, pixels[i + 2] ?? 0]);
    const grey = c[1] < 0.03;
    const key = `${Math.round(c[0] * 6)}:${grey ? "g" : Math.round(c[2] / 30) % 12}`;
    const b = buckets.get(key) ?? { sum: [0, 0, 0], n: 0 };
    // Summed as L, a, b, so hues either side of 0° average to red, not to the far side.
    const h = (c[2] * Math.PI) / 180;
    b.sum = [b.sum[0] + c[0], b.sum[1] + c[1] * Math.cos(h), b.sum[2] + c[1] * Math.sin(h)];
    b.n++;
    buckets.set(key, b);
  }
  const colours = [...buckets.values()].map(({ sum, n }) => {
    const [L, A, B] = [sum[0] / n, sum[1] / n, sum[2] / n];
    const c: Oklch = [L, Math.hypot(A, B), ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360];
    // Colourful areas weigh more than grey ones of the same size.
    return { c, score: n * (0.35 + c[1] * 6) };
  });
  colours.sort((a, b) => b.score - a.score);
  const picked: Oklch[] = [];
  for (const { c } of colours) {
    if (picked.every((p) => distance(p, c) > 0.12)) picked.push(c);
    if (picked.length === count) break;
  }
  return picked.map((c) => oklchToHex(c));
}

function distance(a: Oklch, b: Oklch): number {
  const ah = (a[2] * Math.PI) / 180;
  const bh = (b[2] * Math.PI) / 180;
  const da = a[1] * Math.cos(ah) - b[1] * Math.cos(bh);
  const db = a[1] * Math.sin(ah) - b[1] * Math.sin(bh);
  return Math.hypot(a[0] - b[0], da, db);
}
