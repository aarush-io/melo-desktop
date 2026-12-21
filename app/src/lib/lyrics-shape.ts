// Turns a song's timed lines into what the lyrics view draws: verses with room between
// them, the gaps where the music plays alone, two singers on two sides, and background
// vocals under the line they answer. Sources rarely say any of this, so it is read from the
// text and the timings, and a song without these signs is shown plainly.

import type { LyricLine, LyricWord } from "./types";

export interface ShapedLine {
  /** Index into the song's timed lines, for seeking and keys. */
  index: number;
  /** When the line starts, in ms, with the listener's timing nudge applied. */
  start: number;
  /** The words sung, without a singer label or a background part. */
  text: string;
  /** Words sung behind the line, shown smaller under it. */
  background: string | null;
  /** 0 for everyone or the only singer; 1 and 2 for the two singers of a duet. */
  singer: 0 | 1 | 2;
  /** Starts a new verse: a little more room above it. */
  verse: boolean;
  /** Word timings, kept only when the line wasn't split. */
  words: LyricWord[];
}

/** A stretch with no words: the intro (before line 0) or a gap before line `before`. */
export interface Gap {
  before: number;
  from: number;
  to: number;
}

export interface Shape {
  lines: ShapedLine[];
  gaps: Gap[];
}

/** A pause this long after a line has had time to be sung starts a new verse. */
const VERSE_PAUSE_MS = 2_500;
/** Gaps shorter than this get no countdown: it would only flash. */
const GAP_MIN_MS = 4_000;
/** The intro gets its countdown sooner. */
const INTRO_MIN_MS = 2_500;

/** About how long a line takes to sing, from its length. */
function singingTime(text: string): number {
  const words = text.trim().split(/\s+/).filter(Boolean).length;
  // Scripts without spaces between words: count characters instead.
  const units = words > 1 ? words : Math.ceil([...text.trim()].length / 3);
  return Math.min(6_000, Math.max(1_500, 600 + units * 380));
}

const VOICE = /^v([12]):\s*/i;
const NAMED = /^([\p{Lu}][\p{L}\p{N} .'&-]{0,24}):\s+/u;
/** A part in brackets at the end of a line, sung behind it. */
const TRAILING = /^(.*\S)\s*[([]([^()[\]]+)[)\]]\s*$/u;
const WHOLE = /^[([]([^()[\]]+)[)\]]$/u;

/** The singer labels a song uses, when it uses them for at least three lines. */
function voices(lines: LyricLine[]): Map<string, 0 | 1 | 2> {
  const map = new Map<string, 0 | 1 | 2>();
  if (lines.some((l) => VOICE.test(l.text))) {
    map.set("v1", 1);
    map.set("v2", 2);
    return map;
  }
  const named = lines.map((l) => NAMED.exec(l.text)?.[1]).filter((n): n is string => !!n);
  const distinct = [...new Set(named)];
  if (named.length < 3 || distinct.length < 2) return map;
  // The two who sing most are the duet; anyone else (a chorus, "Both") sings for everyone.
  const counts = distinct.map((n) => [n, named.filter((x) => x === n).length] as const);
  counts.sort((a, b) => b[1] - a[1]);
  const [first, second] = [counts[0]![0], counts[1]![0]];
  for (const n of distinct) map.set(n, n === first ? 1 : n === second ? 2 : 0);
  return map;
}

export function shape(raw: LyricLine[], offset = 0): Shape {
  const labels = voices(raw);
  const lines: ShapedLine[] = [];
  const gaps: Gap[] = [];
  let breakNext = false;
  let blankAt: number | null = null;

  for (let i = 0; i < raw.length; i++) {
    const line = raw[i]!;
    const start = line.start_ms + offset;
    let text = line.text.trim();

    // A line with no words is a break, and the music playing alone until the next line.
    if (text === "" || text === "♪") {
      breakNext = true;
      blankAt ??= start;
      continue;
    }

    let singer: 0 | 1 | 2 = 0;
    let split = false;
    const voice = VOICE.exec(text);
    const named = voice ? null : NAMED.exec(text);
    if (voice) {
      singer = voice[1] === "2" ? 2 : 1;
      text = text.slice(voice[0].length);
      split = true;
    } else if (named && labels.has(named[1]!)) {
      singer = labels.get(named[1]!)!;
      text = text.slice(named[0].length);
      split = true;
    }

    let background: string | null = null;
    const whole = WHOLE.exec(text);
    const trailing = whole ? null : TRAILING.exec(text);
    if (whole) {
      background = whole[1]!.trim();
      text = "";
      split = true;
    } else if (trailing) {
      text = trailing[1]!.trim();
      background = trailing[2]!.trim();
      split = true;
    }

    const prev = lines.at(-1);
    const prevEnd = prev ? prev.start + singingTime(`${prev.text} ${prev.background ?? ""}`) : null;
    const pause = prevEnd === null ? 0 : start - prevEnd;
    const verse = prev !== undefined && (breakNext || pause >= VERSE_PAUSE_MS);

    // The intro, or a long stretch without words before this line.
    const gapFrom = prev === undefined ? 0 : (blankAt ?? prevEnd!);
    const needed = prev === undefined ? INTRO_MIN_MS : GAP_MIN_MS;
    if (start - gapFrom >= needed) gaps.push({ before: lines.length, from: gapFrom, to: start });

    lines.push({
      index: i,
      start,
      text,
      background,
      singer,
      verse,
      words: split ? [] : (line.words ?? []).map((w) => ({ ...w, start_ms: w.start_ms + offset })),
    });
    breakNext = false;
    blankAt = null;
  }
  return { lines, gaps };
}

/** The line being sung at `position`, or -1 before the first. */
export function lineAt(lines: ShapedLine[], position: number): number {
  let lo = 0;
  let hi = lines.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid]!.start <= position) lo = mid + 1;
    else hi = mid;
  }
  return lo - 1;
}

/** The gap playing at `position`, if any. */
export function gapAt(gaps: Gap[], position: number): Gap | null {
  return gaps.find((g) => position >= g.from && position < g.to) ?? null;
}

/** A word (or part of one) and when it is sung, for filling it as it goes. */
export interface TimedWord {
  text: string;
  from: number;
  to: number;
}

/** A word is never held longer than this, so one before a pause doesn't crawl. */
const WORD_MAX_MS = 2_000;
const CJK = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u;
const RTL = /[\u0590-\u08ff\ufb1d-\ufdff\ufe70-\ufeff]/;

/** Whether the line is written right to left, so it fills that way too. */
export const isRtl = (text: string) => RTL.test(text);

/**
 * When each word of a line is sung. With word timings from the source, those; without, the
 * line's time shared out by the length of its words, which is close enough for a soft fill.
 * `next` is when the following line starts.
 */
export function wordTimes(line: ShapedLine, next: number | null): TimedWord[] {
  const end = next !== null && next > line.start ? next : Infinity;
  if (line.words.length > 0) {
    return line.words.map((w, i) => {
      const after = line.words[i + 1]?.start_ms;
      const own = 250 + [...w.text.trim()].length * 90;
      const to = after ?? Math.min(end, w.start_ms + own);
      return { text: w.text, from: w.start_ms, to: Math.max(w.start_ms, Math.min(to, w.start_ms + WORD_MAX_MS)) };
    });
  }
  // Words keep the space after them. Chinese and Japanese have none, so they go by character.
  const parts = CJK.test(line.text) ? [...line.text] : (line.text.match(/\S+\s*/gu) ?? []);
  const total = Math.min(singingTime(line.text), (end - line.start) * 0.92);
  const weight = (s: string) => [...s.trim()].length + 1;
  const sum = parts.reduce((n, p) => n + weight(p), 0);
  let at = line.start;
  return parts.map((text) => {
    const from = at;
    at += (total * weight(text)) / sum;
    return { text, from, to: at };
  });
}

/** How much of a word has been sung at `now`, 0 to 1. */
export function sungPart(w: TimedWord, now: number): number {
  if (now >= w.to) return 1;
  return now <= w.from ? 0 : (now - w.from) / (w.to - w.from);
}
