// Tests the lyric colours (src/lib/lyric-colours.ts) with the code that ships: over a spread
// of covers, picks and song-view grounds, every colour must read. Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import ts from "typescript";

const url = (file, swap = (s) => s) =>
  "data:text/javascript;base64," +
  Buffer.from(
    swap(
      ts.transpileModule(readFileSync(fileURLToPath(new URL(file, import.meta.url)), "utf8"), {
        compilerOptions: { module: "ES2022", target: "ES2022" },
      }).outputText,
    ),
  ).toString("base64");
const engine = url("../src/lib/colour.ts");
const c = await import(engine);
const m = await import(url("../src/lib/lyric-colours.ts", (s) => s.replace('"./colour"', JSON.stringify(engine))));

let checks = 0;
const reads = (fg, grounds, ratio, msg) => {
  const got = Math.min(...grounds.map((g) => c.contrast(fg.map(Math.round), g)));
  assert.ok(got >= ratio - 0.02, `${msg}: ${got.toFixed(2)}:1, needs ${ratio}`);
  checks++;
};

const covers = ["#000000", "#ffffff", "#7a7a7a"].map(c.parseHex);
for (let h = 0; h < 360; h += 30) for (const L of [0.3, 0.6, 0.9]) covers.push(c.oklchToRgb([L, 0.16, h]));
const stages = { melo: ["#101012", "#ffffff"], dot: ["#000000", "#ffffff"], "dot light": ["#ecece8", "#111111"] };

for (const [name, [bg, fg]] of Object.entries(stages)) {
  const base = c.parseHex(bg);
  const words = c.parseHex(fg);
  for (const cover of covers) {
    const grounds = [base, m.over(cover, name === "melo" ? 0.275 : 0, base)];
    for (const pick of covers) {
      const label = `${name}, cover ${c.toHex(cover)}, pick ${c.toHex(pick)}`;
      const s = m.lyricShades({ sung: pick, upcoming: pick, past: pick }, cover, grounds);
      reads(s.sung, grounds, 4.5, `sung, ${label}`);
      reads(s.soon, grounds, 4.5, `upcoming, ${label}`);
      reads(s.idle, grounds, 3, `further lines, ${label}`);
      reads(s.past, grounds, 3, `past, ${label}`);
    }
    reads(m.lyricShades({ sung: null, upcoming: null, past: null }, cover, grounds).sung, grounds, 3, `automatic, ${name}, ${c.toHex(cover)}`);
    // On a picked background the style's own faintest words still read.
    const ground = m.readableGround(cover, words);
    const [faint, idle] = name === "dot light" ? [0.66, 0.52] : [0.55, 0.38];
    reads(m.over(words, faint, ground), [ground], 4.5, `faint words on background ${c.toHex(cover)}, ${name}`);
    reads(m.over(words, idle, ground), [ground], 3, `idle lines on background ${c.toHex(cover)}, ${name}`);
  }
}
console.log(`Lyric colours check passed: ${checks} checks.`);
