// Lyric share cards: one to four lines of a song on a picture, drawn on a canvas so what is
// shown is exactly what is copied or saved. Four designs, one for each of Melo's looks. Their
// colours come from the cover and go through the contrast check like everything else. Imports
// only the colour engine, so the check can load it.

import { ensureContrast, oklchToRgb, parseHex, rgbToOklch, toHex, type Rgb } from "./colour";

export type CardDesign = "glow" | "glass" | "dots" | "ink";
export type CardShape = "portrait" | "square";

/** At most this many lines, so a card quotes a song rather than copying it. */
export const MOST_LINES = 4;
/** The dark over the glass design's cover: dense enough that words read on a white one. */
export const GLASS_VEIL = 0.76;
export const WIDTH = 1080;
export const heightOf = (shape: CardShape) => (shape === "square" ? 1080 : 1350);

export interface CardColours {
  background: string;
  /** A second background colour, for a gradient. */
  deep: string;
  text: string;
  soft: string;
  accent: string;
}

const WHITE: Rgb = [255, 255, 255];

/** A design's colours for a cover's main colour. Words have 4.5:1 on every part of it. */
export function cardColours(design: CardDesign, cover: string | null): CardColours {
  if (design === "dots") return { background: "#000000", deep: "#000000", text: "#ffffff", soft: "#a8a8ad", accent: "#e5262e" };
  if (design === "ink") return { background: "#ffd84d", deep: "#ffd84d", text: "#1a1714", soft: "#4a4438", accent: "#2f5bff" };
  const [L, C, H] = rgbToOklch((cover && parseHex(cover)) || [60, 70, 80]);
  // Mid-dark and still colourful; then darker if white needs it.
  const base = ensureContrast(oklchToRgb([Math.min(Math.max(L, 0.36), 0.5), Math.min(C, 0.15), H]), WHITE, 5.6);
  const [bL, bC, bH] = rgbToOklch(base);
  const deep = oklchToRgb([bL * 0.45, bC * 0.8, bH]);
  const soft = ensureContrast(oklchToRgb([0.86, Math.min(C, 0.05), H]), base, 4.6);
  return { background: toHex(base), deep: toHex(deep), text: "#ffffff", soft: toHex(soft), accent: toHex(soft) };
}

/** The lines picked after a click on line `i`: a run of neighbours, at most four long. */
export function pickRun(run: [number, number] | null, i: number): [number, number] | null {
  if (!run) return [i, i];
  const [a, b] = run;
  if (i >= a && i <= b) {
    // An end lets go; the middle starts again from there.
    if (a === b) return null;
    return i === a ? [a + 1, b] : i === b ? [a, b - 1] : [i, i];
  }
  const next: [number, number] = i === a - 1 ? [i, b] : i === b + 1 ? [a, i] : [i, i];
  return next[1] - next[0] < MOST_LINES ? next : [i, i];
}

/** Breaks a line into rows no wider than `width`. Text without spaces breaks anywhere. */
export function wrap(text: string, width: number, measure: (s: string) => number): string[] {
  const rows: string[] = [];
  let row = "";
  for (const word of text.trim().split(/\s+/)) {
    const joined = row ? `${row} ${word}` : word;
    if (measure(joined) <= width) {
      row = joined;
      continue;
    }
    if (row) rows.push(row);
    row = "";
    for (const ch of word) {
      if (row && measure(row + ch) > width) {
        rows.push(row);
        row = "";
      }
      row += ch;
    }
  }
  if (row) rows.push(row);
  return rows;
}

export interface Card {
  lines: string[];
  title: string;
  artist: string;
  design: CardDesign;
  shape: CardShape;
  /** The cover's main colour. */
  colour: string | null;
  cover: CanvasImageSource | null;
  coverSize: [number, number];
  /** Font families, as CSS writes them. */
  display: string;
  sans: string;
}

const MARGIN = 88;

function box(g: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  g.beginPath();
  g.roundRect(x, y, w, h, r);
}

/** The cover, cropped to fill a rectangle. */
function drawCover(g: CanvasRenderingContext2D, c: Card, x: number, y: number, w: number, h: number) {
  if (!c.cover) return;
  const [cw, ch] = c.coverSize;
  const scale = Math.max(w / cw, h / ch);
  const [sw, sh] = [w / scale, h / scale];
  g.drawImage(c.cover, (cw - sw) / 2, (ch - sh) / 2, sw, sh, x, y, w, h);
}

function shorten(g: CanvasRenderingContext2D, text: string, width: number): string {
  if (g.measureText(text).width <= width) return text;
  let s = text;
  while (s && g.measureText(s + "…").width > width) s = s.slice(0, -1);
  return s.trimEnd() + "…";
}

export function drawCard(canvas: HTMLCanvasElement, c: Card): void {
  const h = heightOf(c.shape);
  canvas.width = WIDTH;
  canvas.height = h;
  const g = canvas.getContext("2d");
  if (!g) return;
  const k = cardColours(c.design, c.colour);
  g.textBaseline = "alphabetic";

  // Behind
  if (c.design === "glow") {
    const fill = g.createLinearGradient(0, 0, WIDTH * 0.4, h);
    fill.addColorStop(0, k.background);
    fill.addColorStop(1, k.deep);
    g.fillStyle = fill;
    g.fillRect(0, 0, WIDTH, h);
  } else if (c.design === "glass") {
    g.fillStyle = k.deep;
    g.fillRect(0, 0, WIDTH, h);
    g.filter = "blur(60px) saturate(1.3)";
    drawCover(g, c, -140, -140, WIDTH + 280, h + 280);
    g.filter = "none";
    g.fillStyle = `rgb(12 12 16 / ${GLASS_VEIL})`;
    g.fillRect(0, 0, WIDTH, h);
    box(g, 44, 44, WIDTH - 88, h - 88, 48);
    g.fillStyle = "rgb(255 255 255 / 7%)";
    g.fill();
    g.strokeStyle = "rgb(255 255 255 / 22%)";
    g.lineWidth = 2;
    g.stroke();
  } else {
    g.fillStyle = k.background;
    g.fillRect(0, 0, WIDTH, h);
  }
  if (c.design === "dots") {
    g.fillStyle = "rgb(255 255 255 / 9%)";
    for (let y = 20; y < h; y += 24) {
      for (let x = 20; x < WIDTH; x += 24) {
        g.beginPath();
        g.arc(x, y, 2.4, 0, Math.PI * 2);
        g.fill();
      }
    }
  }

  // The song, at the top
  const art = 132;
  const radius = { glow: 20, glass: 24, dots: 66, ink: 6 }[c.design];
  let textX = MARGIN;
  if (c.cover) {
    if (c.design === "ink") {
      g.fillStyle = k.text;
      box(g, MARGIN + 10, MARGIN + 10, art, art, radius);
      g.fill();
    }
    g.save();
    box(g, MARGIN, MARGIN, art, art, radius);
    g.clip();
    drawCover(g, c, MARGIN, MARGIN, art, art);
    g.restore();
    if (c.design === "ink") {
      box(g, MARGIN, MARGIN, art, art, radius);
      g.strokeStyle = k.text;
      g.lineWidth = 6;
      g.stroke();
    }
    textX += art + 34;
  }
  const room = WIDTH - MARGIN - textX;
  g.fillStyle = k.text;
  g.font = `700 42px ${c.sans}`;
  g.fillText(shorten(g, c.title, room), textX, MARGIN + 60);
  g.fillStyle = k.soft;
  g.font = `500 34px ${c.sans}`;
  g.fillText(shorten(g, c.artist, room), textX, MARGIN + 108);

  // The lines, as large as fits
  const top = MARGIN + art + 70;
  const bottom = h - MARGIN - 70;
  const width = WIDTH - MARGIN * 2;
  let size = 96;
  let rows: string[][] = [];
  const tall = () => rows.reduce((n, r) => n + r.length * size * 1.18, 0) + (rows.length - 1) * size * 0.34;
  for (; size > 30; size -= 4) {
    g.font = `800 ${size}px ${c.display}`;
    rows = c.lines.map((l) => wrap(l, width, (s) => g.measureText(s).width));
    if (tall() <= bottom - top) break;
  }
  let y = top + (bottom - top - tall()) / 2 + size * 0.92;
  for (const line of rows) {
    for (const row of line) {
      if (c.design === "glow") {
        g.shadowColor = k.accent;
        g.shadowBlur = size * 0.35;
      }
      if (c.design === "ink") {
        g.fillStyle = k.accent;
        g.fillText(row, MARGIN + size * 0.06, y + size * 0.06);
      }
      g.fillStyle = k.text;
      g.fillText(row, MARGIN, y);
      g.shadowBlur = 0;
      y += size * 1.18;
    }
    y += size * 0.34;
  }

  // Melo, small, at the bottom
  if (c.design === "dots") {
    g.fillStyle = k.accent;
    g.beginPath();
    g.arc(MARGIN + 9, h - MARGIN - 9, 9, 0, Math.PI * 2);
    g.fill();
  }
  g.fillStyle = k.soft;
  g.font = `700 30px ${c.sans}`;
  g.fillText("Melo", MARGIN + (c.design === "dots" ? 34 : 0), h - MARGIN);
}
