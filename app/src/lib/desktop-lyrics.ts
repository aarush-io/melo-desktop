// The desktop lyrics' look: one colour for the words and an outline that suits it, since
// anything at all can be behind them. Imports only the colour engine, so the check can run it.

import { oklchToRgb, parseHex, rgbToOklch, textOn, toHex, type Rgb } from "./colour";
import { LARGE, over, readableOn } from "./lyric-colours";

export interface DesktopLyrics {
  on: boolean;
  locked: boolean;
  /** Percent of the usual size, 60 to 200. */
  size: number;
  /** `#rrggbb`, or "" to follow the cover. */
  colour: string;
}

export const DESKTOP_LYRICS: DesktopLyrics = { on: false, locked: false, size: 100, colour: "" };

export interface DesktopShades {
  sung: string;
  /** Words still to come. */
  soon: string;
  /** The outline and shadow round every letter. */
  edge: string;
}

/** The colour used when none is picked: the cover's, light enough for a dark outline. */
export function automaticColour(cover: string | null): Rgb {
  const rgb = cover ? parseHex(cover) : null;
  if (!rgb) return [255, 255, 255];
  const [L, C, H] = rgbToOklch(rgb);
  return oklchToRgb([Math.max(L, 0.84), Math.min(C, 0.13), H]);
}

export function desktopShades(colour: string, cover: string | null): DesktopShades {
  const sung = parseHex(colour) ?? automaticColour(cover);
  const edge = textOn(sung);
  // A quieter shade of the same colour, still clear of the outline.
  const soon = readableOn(over(sung, 0.62, edge), [edge], LARGE);
  return { sung: toHex(sung), soon: toHex(soon), edge: toHex(edge) };
}
