// Checks Melo's springs (src/lib/spring.ts) and that the spring easings written in tokens.css
// are the ones the springs make. `node scripts/check-motion.mjs --write` rewrites them.
// Run by `npm run check`.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import ts from "typescript";

const src = readFileSync(fileURLToPath(new URL("../src/lib/spring.ts", import.meta.url)), "utf8");
const m = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(src, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

for (const [name, s] of Object.entries(m.SPRINGS)) {
  assert.ok(Math.abs(m.springAt(0, s)) < 1e-9, `${name} starts at 0`);
  assert.ok(Math.abs(1 - m.springAt(5, s)) < 1e-4, `${name} ends at 1`);
  const ms = m.settleMs(s);
  assert.ok(ms > 100 && ms < 1500, `${name} settles in a sensible time (${ms} ms)`);
}
let peak = 0;
for (let t = 0; t < 2; t += 0.001) peak = Math.max(peak, m.springAt(t, m.SPRINGS.snappy));
assert.ok(peak <= 1.005, "snappy does not overshoot");
peak = 0;
for (let t = 0; t < 2; t += 0.001) peak = Math.max(peak, m.springAt(t, m.SPRINGS.bouncy));
assert.ok(peak > 1.03 && peak < 1.2, `bouncy overshoots a little (${peak.toFixed(3)})`);

// The easings as tokens.css should have them.
const block = Object.entries(m.SPRINGS)
  .map(([name, s]) => `  --spring-${name}: ${m.linearEasing(s)};\n  --spring-${name}-ms: ${m.settleMs(s)}ms;\n`)
  .join("");
const begin = "  /* Springs (written by scripts/check-motion.mjs --write) */\n";
const end = "  /* End of springs */\n";
const path = fileURLToPath(new URL("../src/styles/tokens.css", import.meta.url));
const raw = readFileSync(path, "utf8");
const crlf = raw.includes("\r\n");
const css = raw.replace(/\r\n/g, "\n");
const a = css.indexOf(begin);
const b = css.indexOf(end);
if (process.argv.includes("--write")) {
  assert.ok(a >= 0 && b > a, "tokens.css has the springs markers");
  const next = css.slice(0, a + begin.length) + block + css.slice(b);
  writeFileSync(path, crlf ? next.replace(/\n/g, "\r\n") : next);
  console.log("Springs written to tokens.css.");
} else if (a < 0 || css.slice(a + begin.length, b) !== block) {
  console.error("The springs in tokens.css are out of date: run node scripts/check-motion.mjs --write");
  process.exit(1);
} else {
  console.log(`Motion check passed: ${Object.keys(m.SPRINGS).length} springs.`);
}
