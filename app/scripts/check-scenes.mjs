// Tests the scene physics and the playback clock (src/lib/scene.ts, src/lib/clock.ts).
// Run by `npm run check`.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import assert from "node:assert/strict";
import ts from "typescript";

const load = async (name) =>
  import(
    "data:text/javascript;base64," +
      Buffer.from(
        ts.transpileModule(readFileSync(fileURLToPath(new URL(`../src/lib/${name}`, import.meta.url)), "utf8"), {
          compilerOptions: { module: "ES2022", target: "ES2022" },
        }).outputText,
      ).toString("base64")
  );
const s = await load("scene.ts");
const c = await load("clock.ts");
const near = (a, b, eps = 1e-6) => assert.ok(Math.abs(a - b) < eps, `${a} is not near ${b}`);
let n = 0;
const test = (name, fn) => {
  try {
    fn();
    n++;
  } catch (e) {
    console.error(`scene check failed: ${name}\n${e.message}`);
    process.exit(1);
  }
};

test("easing does not depend on frame rate", () => {
  let a = 0;
  for (let i = 0; i < 60; i++) a = s.easeToward(a, 1, 1000 / 60, 700);
  near(a, s.easeToward(0, 1, 1000, 700), 1e-9);
});
test("easing moves towards the target and never past it", () => {
  assert.ok(s.easeToward(0, 1, 16, 700) > 0);
  assert.ok(s.easeToward(0, 1, 1e9, 700) <= 1);
  assert.equal(s.easeToward(0.3, 1, 0, 700), 0.3);
});
test("the platter spins up, winds down, and stops dead", () => {
  let v = 0;
  for (let i = 0; i < 400; i++) v = s.spinSpeed(v, true, 16);
  near(v, s.DEG_PER_MS, 1e-4);
  for (let i = 0; i < 1000; i++) v = s.spinSpeed(v, false, 16);
  assert.equal(v, 0);
});
test("the arm lies on the outer groove at the start and ends at the label", () => {
  assert.equal(s.armTarget(0, true), s.ARM_START);
  assert.equal(s.armTarget(1, true), s.ARM_END);
  assert.equal(s.armTarget(0.5, false), s.ARM_REST);
  assert.equal(s.armTarget(9, true), s.ARM_END);
});
test("dragging the arm gives back the position it shows", () => {
  for (const p of [0, 0.25, 0.5, 0.9, 1]) near(s.progressFromArm(s.armTarget(p, true)), p);
});
test("progress is clamped and safe without a length", () => {
  assert.equal(s.progressOf(5, 0), 0);
  assert.equal(s.progressOf(50, 10), 1);
  assert.equal(s.progressOf(-4, 10), 0);
});
test("the tape only moves between reels", () => {
  for (const p of [0, 0.3, 0.5, 0.8, 1]) {
    const { left, right } = s.reelRadii(p);
    near(left * left + right * right, 1 + 0.38 * 0.38, 1e-9);
  }
  assert.ok(s.reelRadii(0).left > s.reelRadii(0).right);
  assert.ok(s.reelRadii(1).right > s.reelRadii(1).left);
});
test("album bands fill the record in proportion", () => {
  const b = s.bands([100, 300, 100]);
  assert.equal(b.length, 3);
  near(b[0].from, 0);
  near(b[1].from, 0.2);
  near(b[1].to, 0.8);
  near(b[2].to, 1);
  assert.deepEqual(s.bands([]), []);
  assert.deepEqual(s.bands([0, 0]), []);
});
test("the loop is allowed to stop only when nothing moves", () => {
  assert.equal(s.settled(0, s.ARM_REST, s.ARM_REST, false), true);
  assert.equal(s.settled(0.2, s.ARM_REST, s.ARM_REST, false), false);
  assert.equal(s.settled(0, -10, s.ARM_REST, false), false);
  assert.equal(s.settled(0, s.ARM_START, s.ARM_START, true), false);
});
test("the counter reads like a tape counter", () => {
  assert.equal(s.counter(0), "0:00");
  assert.equal(s.counter(65_900), "1:05");
  assert.equal(s.counter(-5), "0:00");
});
test("the clock moves only while playing", () => {
  let t = 1000;
  const clock = c.createClock(() => t);
  clock.sync(5000, true);
  t += 250;
  assert.equal(clock.now(), 5250);
  clock.sync(5300, false);
  t += 4000;
  assert.equal(clock.now(), 5300);
});
console.log(`scenes: ${n} checks passed`);
