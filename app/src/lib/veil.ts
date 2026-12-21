// How much veil Liquid Glass needs over a cover so the words on it stay readable.
//
// The cover is drawn blurred behind see-through bars and cards. A pale cover under pale
// words, or a dark one under dark words, makes them hard to read, so a veil in the theme's
// own colour sits between the cover and everything else. This works out the thinnest veil
// that still gives every word on every surface enough contrast: a dark cover in a dark theme
// keeps the thinnest veil (the most see-through glass), a pale one gets a thicker one.
//
// Pure arithmetic with no imports, so the build check can run this very file against many
// covers (scripts/check-contrast.mjs) and the app can use it as is.

export type Rgb = [number, number, number];
/** Red, green, blue (0 to 255) and opacity (0 to 1). */
export type Rgba = [number, number, number, number];

/** What the veil has to work with: the colours of the theme in Liquid Glass. */
export interface GlassLook {
  /** The veil's own colour, opaque: dark in dark themes, pale in the light one. */
  veil: Rgb;
  /** The thinnest veil there is, as an opacity: all that is needed over a cover that suits the theme. */
  floor: number;
  /** The bars and cards, from the first layer to rows and chips drawn on it. */
  surfaces: [Rgba, Rgba, Rgba];
  /** Menus, dialogs and other floating things. */
  float: Rgba;
  /** Primary, secondary and muted words. */
  text: [Rgb, Rgb, Rgb];
}

/** The thickest veil ever used; at this the cover is only a faint tint. */
export const MOST_VEIL = 0.92;

/** A little more than the limit, because blur and a cover's bright patches move the real value. */
const SLACK = 0.3;

export function over(top: Rgba, under: Rgb): Rgb {
  const a = top[3];
  return [top[0] * a + under[0] * (1 - a), top[1] * a + under[1] * (1 - a), top[2] * a + under[2] * (1 - a)];
}

export function luminance([r, g, b]: Rgb): number {
  const f = (c: number) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

export function contrast(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

/** Every ground a word can sit on, over a backdrop of this colour. */
function grounds(backdrop: Rgb, look: GlassLook): Rgb[] {
  const [s1, s2, s3] = look.surfaces;
  const card = over(s1, backdrop);
  return [backdrop, card, over(s2, card), over(s3, card), over(look.float, backdrop)];
}

/** The weakest contrast of any word on any ground, with the veil at `alpha` over `cover`. */
export function worstContrast(cover: Rgb, alpha: number, look: GlassLook): number {
  const backdrop = over([...look.veil, alpha], cover);
  let worst = Infinity;
  for (const ground of grounds(backdrop, look)) {
    for (const word of look.text) worst = Math.min(worst, contrast(word, ground));
  }
  return worst;
}

/** The thinnest veil (an opacity) that keeps every word at `needs`:1 or better over `cover`. */
export function veilAlpha(cover: Rgb, look: GlassLook, needs = 4.5): number {
  const target = needs + SLACK;
  if (worstContrast(cover, look.floor, look) >= target) return look.floor;
  if (worstContrast(cover, MOST_VEIL, look) < target) return MOST_VEIL;
  // More veil only ever helps, so the thinnest enough one is found by halving.
  let lo = look.floor;
  let hi = MOST_VEIL;
  for (let i = 0; i < 20; i++) {
    const mid = (lo + hi) / 2;
    if (worstContrast(cover, mid, look) >= target) hi = mid;
    else lo = mid;
  }
  return hi;
}

/** For a cover that is not known: the veil that is enough over both a black and a white one. */
export function safeVeilAlpha(look: GlassLook, needs = 4.5): number {
  return Math.max(veilAlpha([0, 0, 0], look, needs), veilAlpha([255, 255, 255], look, needs));
}
