// Tests Melo's colour engine (src/lib/colour.ts): conversions, the contrast fixer, and that an
// accent made from any colour is readable on every theme's page. Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import ts from "typescript";

const src = readFileSync(fileURLToPath(new URL("../src/lib/colour.ts", import.meta.url)), "utf8");
const c = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(src, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

let checks = 0;
const ok = (cond, msg) => {
  assert.ok(cond, msg);
  checks++;
};

// Round trips through OKLCH stay within a step.
for (const hex of ["#000000", "#ffffff", "#ff0000", "#00ff00", "#0000ff", "#8fe3bc", "#2f5bff", "#ffd84d", "#7a7a7a"]) {
  const rgb = c.parseHex(hex);
  const back = c.oklchToRgb(c.rgbToOklch(rgb));
  ok(back.every((v, i) => Math.abs(v - rgb[i]) <= 1), `${hex} survives OKLCH (${c.toHex(back)})`);
}
ok(c.parseHex("#abc") && c.toHex(c.parseHex("#abc")) === "#aabbcc", "short hex");
ok(c.parseHex("nope") === null, "bad hex is refused");
ok(Math.abs(c.contrast([0, 0, 0], [255, 255, 255]) - 21) < 0.01, "black on white is 21:1");

// The fixer reaches the ratio and keeps the hue.
const pages = { light: c.parseHex("#f7f6f2"), dark: c.parseHex("#0d0d0f"), black: c.parseHex("#000000") };
for (let hue = 0; hue < 360; hue += 15) {
  for (const [L, C] of [[0.5, 0.15], [0.85, 0.1], [0.25, 0.08], [0.7, 0.3]]) {
    const seed = c.oklchToRgb([L, C, hue]);
    for (const [theme, bg] of Object.entries(pages)) {
      const fixed = c.ensureContrast(seed, bg, 4.5);
      ok(c.contrast(fixed, bg) >= 4.5 - 1e-6, `hue ${hue} on ${theme} reaches 4.5:1`);
      const [, fc, fh] = c.rgbToOklch(fixed);
      const drift = Math.min(Math.abs(fh - hue), 360 - Math.abs(fh - hue));
      ok(fc < 0.02 || drift < 12, `hue ${hue} on ${theme} keeps its hue (moved ${drift.toFixed(1)}°)`);
      const a = c.accentFrom(seed, bg);
      ok(c.contrast(c.parseHex(a.accent), bg) >= 3 - 1e-6, `accent from hue ${hue} marks controls on ${theme}`);
      ok(c.contrast(c.parseHex(a.on), c.parseHex(a.accent)) >= 4.5 - 1e-6, `text on the accent from hue ${hue} on ${theme}`);
    }
  }
}
console.log(`Colour check passed: ${checks} checks.`);
