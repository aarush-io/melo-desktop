// Tests the desktop lyrics' colours (src/lib/desktop-lyrics.ts): anything can be behind them, so
// every colour, picked or from a cover, must stand out from its own outline. Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import ts from "typescript";

const url = (file, imports = {}) => {
  let code = ts.transpileModule(readFileSync(fileURLToPath(new URL(file, import.meta.url)), "utf8"), {
    compilerOptions: { module: "ES2022", target: "ES2022" },
  }).outputText;
  for (const [from, to] of Object.entries(imports)) code = code.replace(JSON.stringify(from), JSON.stringify(to));
  return "data:text/javascript;base64," + Buffer.from(code).toString("base64");
};
const engine = url("../src/lib/colour.ts");
const lyric = url("../src/lib/lyric-colours.ts", { "./colour": engine });
const c = await import(engine);
const m = await import(url("../src/lib/desktop-lyrics.ts", { "./colour": engine, "./lyric-colours": lyric }));

const colours = ["#000000", "#ffffff", "#7a7a7a", "#808080"];
for (let h = 0; h < 360; h += 10) for (const L of [0.2, 0.4, 0.5, 0.6, 0.7, 0.9]) colours.push(c.oklchToHex([L, 0.2, h]));

let checks = 0;
const reads = (word, edge, ratio, msg) => {
  const r = c.contrast(c.parseHex(word), c.parseHex(edge));
  assert.ok(r >= ratio, `${msg}: ${word} on ${edge} is ${r.toFixed(2)}:1, needs ${ratio}`);
  checks++;
};
for (const x of colours) {
  const picked = m.desktopShades(x, null);
  assert.equal(picked.sung, x, "a picked colour is used as it is");
  reads(picked.sung, picked.edge, 4, `picked ${x}`);
  reads(picked.soon, picked.edge, 2.95, `still to come, picked ${x}`);
  const own = m.desktopShades("", x);
  reads(own.sung, own.edge, 7, `from the cover ${x}`);
  reads(own.soon, own.edge, 2.95, `still to come, from the cover ${x}`);
}
assert.equal(m.desktopShades("", null).sung, "#ffffff", "white without a cover");
console.log(`Desktop lyrics check passed: ${checks} colour pairs.`);
