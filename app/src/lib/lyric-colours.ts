// The colours lyrics are drawn in. Each is automatic (from the cover and the style) or picked
// by the listener, and every one is moved in lightness, keeping its hue, until it reads on
// everything that can be behind the words. Imports only the colour engine, so the check can
// run this very code over many covers.

import { contrast, oklchToRgb, rgbToOklch, type Rgb } from "./colour";

/** Lines on the song view are large, bold text: 3:1 is the floor. A picked colour gets 4.5. */
export const LARGE = 3;
export const TEXT = 4.5;
/** How far a picked background stays from the song view's words, so its faint ones read too. */
export const GROUND = 15;

/** `top` at `alpha` over `under`. */
export function over(top: Rgb, alpha: number, under: Rgb): Rgb {
  return top.map((c, i) => c * alpha + under[i]! * (1 - alpha)) as Rgb;
}

const worst = (fg: Rgb, grounds: Rgb[]) => Math.min(...grounds.map((g) => contrast(fg, g)));

/** `fg` with the smallest change of lightness that reads at `ratio` on every ground. */
export function readableOn(fg: Rgb, grounds: Rgb[], ratio: number): Rgb {
  if (worst(fg, grounds) >= ratio) return fg;
  const [L, C, H] = rgbToOklch(fg);
  for (let step = 0.005; step <= 1; step += 0.005) {
    for (const l of [L + step, L - step]) {
      if (l < 0 || l > 1) continue;
      const c = oklchToRgb([l, C, H]);
      if (worst(c.map(Math.round) as Rgb, grounds) >= ratio) return c;
    }
  }
  // Nothing in this hue reads on all of them: whichever of white and black does best.
  const ends: Rgb[] = [
    [255, 255, 255],
    [0, 0, 0],
  ];
  return worst(ends[0]!, grounds) >= worst(ends[1]!, grounds) ? ends[0]! : ends[1]!;
}

/** A picked background for the song view, far enough from its words (`fg`). */
export const readableGround = (pick: Rgb, fg: Rgb) => readableOn(pick, [fg], GROUND);

export interface LyricShades {
  /** The words sung in the line playing. */
  sung: Rgb;
  /** The words still to come in the line playing, and the next lines. Null: the style's own. */
  soon: Rgb | null;
  /** Lines further on. */
  idle: Rgb | null;
  /** Lines already sung. */
  past: Rgb | null;
}

/** The shades to draw with. `auto` is the sung colour when none is picked. */
export function lyricShades(
  picks: { sung: Rgb | null; upcoming: Rgb | null; past: Rgb | null },
  auto: Rgb,
  grounds: Rgb[],
  autoRatio = LARGE,
): LyricShades {
  const { sung, upcoming, past } = picks;
  return {
    sung: sung ? readableOn(sung, grounds, TEXT) : readableOn(auto, grounds, autoRatio),
    soon: upcoming && readableOn(upcoming, grounds, TEXT),
    // Quieter than the next lines, but still there to read.
    idle: upcoming && readableOn(over(upcoming, 0.62, grounds[0]!), grounds, LARGE),
    past: past && readableOn(past, grounds, LARGE),
  };
}
