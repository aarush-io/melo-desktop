// Tests the lyric share card (src/lib/share-card.ts): readable on any cover, how lines are
// picked, and how they wrap. Run by `npm run check`.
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
const m = await import(url("../src/lib/share-card.ts", (s) => s.replace('"./colour"', JSON.stringify(engine))));

const covers = ["#000000", "#ffffff", "#7a7a7a", null];
for (let h = 0; h < 360; h += 10) for (const L of [0.2, 0.5, 0.8, 0.95]) covers.push(c.oklchToHex([L, 0.2, h]));
let checks = 0;
for (const cover of covers) {
  for (const design of ["glow", "glass", "dots", "ink"]) {
    const k = m.cardColours(design, cover);
    for (const word of [k.text, k.soft]) {
      for (const ground of [k.background, k.deep]) {
        const r = c.contrast(c.parseHex(word), c.parseHex(ground));
        assert.ok(r >= 4.5, `${design} on ${cover}: ${word} on ${ground} is ${r.toFixed(2)}:1`);
        checks++;
      }
    }
  }
}
// Glass sits on the cover itself: its veil and panel, over the brightest cover there is.
const veil = [255, 255, 255].map((v, i) => [12, 12, 16][i] * m.GLASS_VEIL + v * (1 - m.GLASS_VEIL)).map((v) => v * 0.93 + 255 * 0.07);
for (const cover of covers) {
  const r = c.contrast(c.parseHex(m.cardColours("glass", cover).soft), veil);
  assert.ok(r >= 4.5, `the artist on glass over white, from ${cover}: ${r.toFixed(2)}`);
}

assert.deepEqual(m.pickRun(null, 5), [5, 5]);
assert.deepEqual(m.pickRun([5, 5], 6), [5, 6]);
assert.deepEqual(m.pickRun([5, 6], 4), [4, 6]);
assert.deepEqual(m.pickRun([4, 7], 8), [8, 8], "never more than four");
assert.deepEqual(m.pickRun([4, 6], 4), [5, 6]);
assert.deepEqual(m.pickRun([4, 6], 5), [5, 5]);
assert.equal(m.pickRun([5, 5], 5), null);

const width = (s) => [...s].length;
assert.deepEqual(m.wrap("one two three", 7, width), ["one two", "three"]);
assert.deepEqual(m.wrap("abcdefghij", 4, width), ["abcd", "efgh", "ij"], "a long word breaks");
console.log(`Share card check passed: ${checks} colour pairs.`);
