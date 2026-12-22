// Works out the CSS variables lyrics are coloured with, from the listener's picks, the cover
// and the style in use, and again whenever the look changes. See lib/lyric-colours.ts.

import { oklchToRgb, parseCssColour, parseHex, rgbToOklch, toHex, type Rgb } from "./colour";
import { LARGE, lyricShades, over, readableGround, TEXT } from "./lyric-colours";
import type { Backdrop, LyricsColours } from "./types";

let version = $state(0);
if (typeof document !== "undefined") {
  // Theme, style, glass and pack are all attributes of the root element.
  new MutationObserver(() => version++).observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["data-theme", "data-style", "data-glass", "data-pack"],
  });
}

const alphaOf = (css: string): number => {
  const m = css.match(/\/\s*([\d.]+)(%?)\s*\)/) ?? css.match(/rgba\([^)]*,\s*([\d.]+)(%?)\s*\)/);
  return m ? Number(m[1]) / (m[2] ? 100 : 1) : 1;
};

const NONE: LyricsColours = { sung: "", upcoming: "", past: "", background: "" };
const BLACK: Rgb = [0, 0, 0];

function tokens() {
  void version;
  const css = getComputedStyle(document.documentElement);
  const text = (name: string) => css.getPropertyValue(name).trim();
  const colour = (name: string) => parseCssColour(text(name));
  return { text, colour, percent: (name: string) => (parseFloat(text(name)) || 0) / 100 };
}

const picked = (picks: LyricsColours) => ({
  sung: parseHex(picks.sung),
  upcoming: parseHex(picks.upcoming),
  past: parseHex(picks.past),
});

function toVars(s: ReturnType<typeof lyricShades>): string {
  const names = { sung: "--ly-sung", soon: "--ly-soon", idle: "--ly-idle", past: "--ly-past" } as const;
  return (Object.keys(names) as (keyof typeof names)[]).map((k) => (s[k] ? `${names[k]}: ${toHex(s[k])};` : "")).join("");
}

/** What the song view's words can sit on: its background, alone and under the cover's colours. */
export function stageColours(cover: string | null, colours: string[], backdrop: Backdrop, picks: LyricsColours = NONE) {
  const { text, colour, percent } = tokens();
  const fg = colour("--stage-fg") ?? ([250, 250, 250] as Rgb);
  const raw = colour("--stage-bg") ?? ([16, 16, 18] as Rgb);
  const alpha = alphaOf(text("--stage-bg"));
  const tint = cover ? parseHex(cover) : null;
  const own = parseHex(picks.background);

  const ground = own ? readableGround(own, fg) : null;
  let grounds: Rgb[];
  if (ground) grounds = [ground];
  else {
    // See-through in Liquid Glass: the page under it, plain and lit by the cover.
    const page = colour("--glass-base") ?? colour("--bg") ?? BLACK;
    const base = alpha < 1 ? over(raw, alpha, page) : raw;
    grounds = [base];
    if (tint && alpha < 1) grounds.push(over(raw, alpha, over(tint, 0.5, page)));
    const mix = percent("--stage-tint-mix");
    if (backdrop === "glow") {
      // The glow sits behind the cover; about half of it reaches the words.
      if (tint) grounds.push(over(tint, mix / 2, base));
    } else if (backdrop !== "plain") {
      for (const hex of colours.length ? colours : tint ? [toHex(tint)] : []) {
        const c = parseHex(hex);
        if (c) grounds.push(over(c, mix, base));
      }
    }
  }
  const sungBase = colour("--stage-sung-base") ?? ([143, 227, 188] as Rgb);
  const auto = tint ? over(tint, percent("--stage-sung-tint"), sungBase) : sungBase;
  const shades = lyricShades(picked(picks), auto, grounds, LARGE);
  const vars = toVars(shades) + (ground ? `--stage-bg: ${toHex(ground)}; --stage-tint-mix: 0%;` : "");
  return { vars, shades, ground: grounds[0]!, grounds, fg, auto: { ...automatic(text, grounds[0]!), sung: toHex(shades.sung) } };
}

/** What each colour is when nothing is picked, to start a picker from. */
function automatic(text: (name: string) => string, ground: Rgb) {
  const flat = (name: string) => {
    const css = text(name);
    const c = parseCssColour(css);
    return c ? toHex(over(c, alphaOf(css), ground)) : "#ffffff";
  };
  // The background starts a little coloured, so moving the hue shows at once.
  const [L, , H] = rgbToOklch(ground);
  return {
    upcoming: flat("--stage-line-soon"),
    past: flat("--stage-line-idle"),
    background: toHex(L < 0.5 ? oklchToRgb([0.26, 0.06, H || 260]) : ground),
  };
}

/** The side panel's lyrics: the style's own text colours, unless some are picked. */
export function panelColours(picks: LyricsColours = NONE): string {
  if (!picks.sung && !picks.upcoming && !picks.past) return "";
  const { text, colour } = tokens();
  const page = colour("--glass-base") ?? colour("--bg") ?? BLACK;
  const surface = colour("--surface-1") ?? page;
  const ground = over(surface, alphaOf(text("--surface-1")), page);
  const shades = lyricShades(picked(picks), colour("--text-primary") ?? [128, 128, 128], [ground, page], TEXT);
  // Nothing picked for the sung words: they stay the panel's text colour.
  return toVars(shades);
}
