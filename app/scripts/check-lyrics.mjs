// Tests how lyrics are laid out (src/lib/lyrics-shape.ts): verse breaks, gaps, duets and
// background vocals, and the timing nudge. Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import ts from "typescript";

const src = readFileSync(fileURLToPath(new URL("../src/lib/lyrics-shape.ts", import.meta.url)), "utf8");
const m = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(src, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

let checks = 0;
const eq = (a, b, msg) => {
  assert.deepEqual(a, b, msg);
  checks++;
};
const L = (start_ms, text) => ({ start_ms, text });

// Plain lines stay plain: no singers, no background, one verse.
{
  const s = m.shape([L(5_000, "one two three"), L(8_000, "four five six"), L(11_000, "seven eight")]);
  eq(s.lines.map((l) => [l.singer, l.background, l.verse]), [[0, null, false], [0, null, false], [0, null, false]], "plain lines");
  eq(s.gaps, [{ before: 0, from: 0, to: 5_000 }], "an intro of 5 s gets a countdown");
}

// A blank line breaks the verse and, when long, is a gap.
{
  const s = m.shape([L(1_000, "a b c"), L(4_000, ""), L(12_000, "d e f")]);
  eq(s.lines.length, 2, "the blank line is not drawn");
  eq(s.lines[1].verse, true, "the line after a blank starts a verse");
  eq(s.gaps.find((g) => g.before === 1), { before: 1, from: 4_000, to: 12_000 }, "the blank is a gap");
  eq(s.gaps.some((g) => g.before === 0), false, "a 1 s intro gets no countdown");
}

// A long pause without a blank line still starts a verse.
{
  const s = m.shape([L(1_000, "short"), L(9_000, "after a pause")]);
  eq(s.lines[1].verse, true, "a long pause starts a verse");
  const close = m.shape([L(1_000, "short"), L(3_000, "right after")]);
  eq(close.lines[1].verse, false, "no verse break without a pause");
}

// Duets: v1/v2, or names used for at least three lines.
{
  const s = m.shape([L(1_000, "v1: hello there"), L(3_000, "v2: hi back"), L(5_000, "together now")]);
  eq(s.lines.map((l) => [l.singer, l.text]), [[1, "hello there"], [2, "hi back"], [0, "together now"]], "v1 and v2");
  const named = m.shape([
    L(1_000, "Ana: first"),
    L(3_000, "Leo: second"),
    L(5_000, "Ana: third"),
    L(7_000, "Both: fourth"),
  ]);
  eq(named.lines.map((l) => l.singer), [1, 2, 1, 0], "named singers; anyone else is everyone");
  const once = m.shape([L(1_000, "Note: not a singer"), L(3_000, "just a line")]);
  eq(once.lines[0].text, "Note: not a singer", "one label is not a duet");
}

// Background vocals in brackets at the end, or a whole line in brackets.
{
  const s = m.shape([L(1_000, "on the wind (on the wind)"), L(3_000, "(yeah, yeah)"), L(5_000, "(not) at the end")]);
  eq([s.lines[0].text, s.lines[0].background], ["on the wind", "on the wind"], "a trailing part is background");
  eq([s.lines[1].text, s.lines[1].background], ["", "yeah, yeah"], "a whole line in brackets is background");
  eq(s.lines[2].background, null, "brackets elsewhere stay in the line");
}

// The nudge moves every line and every word, and the active line follows it.
{
  const raw = [{ start_ms: 2_000, text: "a b", words: [{ start_ms: 2_000, text: "a " }, { start_ms: 2_500, text: "b" }] }, L(6_000, "c d")];
  const s = m.shape(raw, 500);
  eq([s.lines[0].start, s.lines[0].words[1].start_ms, s.lines[1].start], [2_500, 3_000, 6_500], "the offset moves lines and words");
  eq([m.lineAt(s.lines, 2_400), m.lineAt(s.lines, 2_500), m.lineAt(s.lines, 7_000)], [-1, 0, 1], "the line playing");
  eq(m.gapAt(s.gaps, 1_000)?.before, 0, "the intro is playing at 1 s");
}

console.log(`Lyrics layout: ${checks} checks passed.`);
