// Melo's colour engine. Colours are worked on in OKLCH, where equal steps look equal, so a
// colour can be made lighter or darker without its hue drifting. Contrast is measured the WCAG
// way, at runtime: any colour a person picks, or a cover gives, is moved (in lightness only,
// keeping its hue and as much of its colour as fits) until it is readable. No imports, so the
// checks can load it on their own.

export type Rgb = [number, number, number];
/** Lightness 0 to 1, chroma 0 to about 0.37, hue in degrees. */
export type Oklch = [number, number, number];

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

export function parseHex(hex: string): Rgb | null {
  const m = /^#?([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return null;
  let h = m[1] ?? "";
  if (h.length === 3) h = [...h].map((c) => c + c).join("");
  const n = parseInt(h, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** A colour as CSS writes it back: `#rrggbb` or `rgb(r, g, b)` (with or without commas). */
export function parseCssColour(text: string): Rgb | null {
  const hex = parseHex(text.trim());
  if (hex) return hex;
  const m = text.match(/rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)/);
  return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : null;
}

export function toHex(rgb: Rgb | number[]): string {
  return "#" + rgb.map((c = 0) => Math.round(clamp(c, 0, 255)).toString(16).padStart(2, "0")).join("");
}

const toLinear = (c: number) => {
  const v = c / 255;
  return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
};
const fromLinear = (v: number) => 255 * (v <= 0.0031308 ? 12.92 * v : 1.055 * v ** (1 / 2.4) - 0.055);

export function rgbToOklch([r, g, b]: Rgb): Oklch {
  const [lr, lg, lb] = [toLinear(r), toLinear(g), toLinear(b)];
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  const L = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
  const A = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
  const B = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
  const C = Math.hypot(A, B);
  const H = C < 1e-4 ? 0 : ((Math.atan2(B, A) * 180) / Math.PI + 360) % 360;
  return [L, C, H];
}

/** OKLCH to sRGB, without clipping (values may fall outside 0 to 255). */
function oklchToRgbRaw([L, C, H]: Oklch): Rgb {
  const a = C * Math.cos((H * Math.PI) / 180);
  const b = C * Math.sin((H * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    fromLinear(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
    fromLinear(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
    fromLinear(-0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s),
  ];
}

const inGamut = (rgb: Rgb) => rgb.every((c) => c >= -0.5 && c <= 255.5);

/** Whether a screen can show this colour as it is (sRGB). */
export const displayable = (c: Oklch) => inGamut(oklchToRgbRaw(c));

/** OKLCH to sRGB. Colours outside what a screen shows lose chroma (not hue) until they fit. */
export function oklchToRgb([L, C, H]: Oklch): Rgb {
  let rgb = oklchToRgbRaw([L, C, H]);
  if (inGamut(rgb)) return rgb.map((c) => clamp(c, 0, 255)) as Rgb;
  let lo = 0;
  let hi = C;
  for (let i = 0; i < 20; i++) {
    const mid = (lo + hi) / 2;
    if (inGamut(oklchToRgbRaw([L, mid, H]))) lo = mid;
    else hi = mid;
  }
  rgb = oklchToRgbRaw([L, lo, H]);
  return rgb.map((c) => clamp(c, 0, 255)) as Rgb;
}

export const oklchToHex = (c: Oklch) => toHex(oklchToRgb(c));

/** Relative luminance, 0 for black to 1 for white. */
export function luminance([r, g, b]: Rgb): number {
  return 0.2126 * toLinear(r) + 0.7152 * toLinear(g) + 0.0722 * toLinear(b);
}

/** WCAG contrast ratio between two colours, 1 to 21. */
export function contrast(a: Rgb, b: Rgb): number {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/**
 * `fg` moved in lightness until it has `ratio` against `bg`, towards whichever end (lighter or
 * darker) can get there with the least change. Its hue stays; chroma shrinks only if the
 * screen cannot show it. Returns `fg` itself when it is already readable.
 */
export function ensureContrast(fg: Rgb, bg: Rgb, ratio: number): Rgb {
  if (contrast(fg, bg) >= ratio) return fg;
  const [L, C, H] = rgbToOklch(fg);
  const reach = (target: number): [number, Rgb] | null => {
    // Binary search the smallest move from L towards `target` that is readable.
    const end = oklchToRgb([target, C, H]);
    if (contrast(end, bg) < ratio) return null;
    let near = L;
    let far = target;
    for (let i = 0; i < 24; i++) {
      const mid = (near + far) / 2;
      if (contrast(oklchToRgb([mid, C, H]), bg) >= ratio) far = mid;
      else near = mid;
    }
    return [Math.abs(far - L), oklchToRgb([far, C, H])];
  };
  const options = [reach(1), reach(0)].filter((o): o is [number, Rgb] => o !== null);
  if (!options.length) return luminance(bg) > 0.18 ? [0, 0, 0] : [255, 255, 255];
  options.sort((a, b) => a[0] - b[0]);
  return options[0]![1];
}

/** Text that reads best on `bg`: near-black or white, whichever is clearer. */
export function textOn(bg: Rgb): Rgb {
  return contrast([255, 255, 255], bg) >= contrast([20, 20, 22], bg) ? [255, 255, 255] : [20, 20, 22];
}

/** How a colour reads on a background, for the colour picker. */
export function readability(fg: Rgb, bg: Rgb): "text" | "large" | "poor" {
  const r = contrast(fg, bg);
  return r >= 4.5 ? "text" : r >= 3 ? "large" : "poor";
}

export interface AccentShades {
  accent: string;
  strong: string;
  on: string;
  /** The colour, dim or pale, for backgrounds. */
  glow: string;
}

/**
 * The accent family from one seed colour, for a page background `bg`. The accent has 3:1
 * against the page (it marks controls), the strong shade sits one step further from the page,
 * and `on` is the text on the accent, 4.5:1.
 */
export function accentFrom(seed: Rgb, bg: Rgb): AccentShades {
  const dark = luminance(bg) < 0.18;
  let [L, C, H] = rgbToOklch(seed);
  // A grey seed keeps a little colour, so the accent still reads as one; a loud one is calmed.
  C = clamp(C, 0.06, 0.2);
  L = dark ? clamp(L, 0.68, 0.84) : clamp(L, 0.42, 0.58);
  // Aimed a little above the ratios, so rounding to a hex colour cannot drop below them.
  let accent = ensureContrast(oklchToRgb([L, C, H]), bg, 3.05);
  // Text on the accent needs 4.5:1. Moving the accent away from the page (darker on a light
  // page, lighter on a dark one) helps both, so step that way until both hold.
  // On a light page the text on the accent is white; on a dark page, near-black.
  const onText: Rgb = dark ? [20, 20, 22] : [255, 255, 255];
  let [aL] = rgbToOklch(accent);
  for (let i = 0; i < 100 && contrast(onText, accent) < 4.6; i++) {
    aL = clamp(aL + (dark ? 0.01 : -0.01), 0, 1);
    accent = oklchToRgb([aL, C, H]);
  }
  const strong = oklchToRgb([clamp(dark ? aL + 0.06 : aL - 0.07, 0, 1), C, H]);
  const on = contrast(onText, accent) >= 4.5 ? onText : textOn(accent);
  const glow = oklchToRgb([dark ? 0.3 : 0.93, Math.min(C, 0.09), H]);
  return { accent: toHex(accent), strong: toHex(strong), on: toHex(on), glow: toHex(glow) };
}
