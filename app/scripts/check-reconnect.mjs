// Tests trying again after the network was away (src/lib/reconnect.ts). Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import { mock } from "node:test";
import ts from "typescript";

const src = readFileSync(fileURLToPath(new URL("../src/lib/reconnect.ts", import.meta.url)), "utf8");
globalThis.window = new EventTarget();
mock.timers.enable({ apis: ["setTimeout"] });
const m = await import(
  "data:text/javascript;base64," +
    Buffer.from(ts.transpileModule(src, { compilerOptions: { module: "ES2022", target: "ES2022" } }).outputText).toString("base64")
);

assert.ok(m.unreachable("could not reach YouTube: No such host is known. (os error 11001)"));
assert.ok(m.unreachable("couldn't reach Spotify: network error"));
assert.ok(!m.unreachable("that page is gone"));

// Still offline: 2 s, 4 s, 8 s, 16 s, then every 30 s, and never more often.
let runs = 0;
const r = new m.Reconnect(() => {
  runs++;
  r.wait();
});
r.wait();
for (const ms of [2_000, 4_000, 8_000, 16_000, 30_000, 30_000]) {
  const before = runs;
  mock.timers.tick(ms - 1);
  assert.equal(runs, before, `nothing before ${ms} ms`);
  mock.timers.tick(1);
  assert.equal(runs, before + 1, `one try at ${ms} ms`);
}
// Back online: soon, once.
let before = runs;
window.dispatchEvent(new Event("online"));
mock.timers.tick(1_000);
assert.equal(runs, before + 1, "a try soon after coming online");
// Stopped: nothing more, whatever happens.
r.stop();
before = runs;
window.dispatchEvent(new Event("online"));
mock.timers.tick(100_000);
assert.equal(runs, before, "stopped");
console.log("Reconnect check passed.");
