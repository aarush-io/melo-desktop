import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";

import service from "../src/index.js";
import { fakeD1 } from "./fake-d1.js";

const ORIGIN = "https://melo-updates.example.workers.dev";
const BOT = "bot-secret-for-tests";
const ADMIN = "admin-secret-for-tests";
let env;

beforeEach(() => {
  env = {
    DB: fakeD1(),
    BUILDS_REPO: "aarush-io/melo-builds",
    ADMIN_TOKEN: ADMIN,
    BETA_BOT_TOKEN: BOT,
    BETA_LIMIT: "2",
    CODE_EXPIRY_DAYS: "3",
  };
});

async function call(method, path, { body, token = BOT } = {}) {
  const res = await service.fetch(
    new Request(`${ORIGIN}${path}`, {
      method,
      headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    }),
    env,
  );
  return { status: res.status, body: await res.json() };
}

const claim = (id, name = `user${id}`) => call("POST", "/bot/claim", { body: { discord_id: id, name } });
const sweep = () => call("POST", "/bot/sweep");

/** Moves a code's lapse time into the past, as if three days went by. */
function age(code) {
  env.DB.raw.prepare("UPDATE codes SET expires_at = '2000-01-01T00:00:00.000Z' WHERE code = ?").run(code);
}

test("only the bot's token works", async () => {
  assert.equal((await call("POST", "/bot/claim", { body: { discord_id: "11111" }, token: "wrong" })).status, 404);
  assert.equal((await call("POST", "/bot/claim", { body: { discord_id: "11111" }, token: ADMIN })).status, 404);
  assert.equal((await call("POST", "/bot/claim", { body: { discord_id: "nope" } })).status, 400);
});

test("one code per Discord account, given again on asking again", async () => {
  const first = await claim("11111");
  assert.equal(first.body.status, "new");
  assert.match(first.body.code, /^MELO-/);
  assert.ok(Date.parse(first.body.expires_at) > Date.now() + 2.9 * 86_400_000);
  const again = await claim("11111");
  assert.equal(again.body.status, "pending");
  assert.equal(again.body.code, first.body.code);
});

test("a full beta puts people on the waitlist in order", async () => {
  await claim("11111");
  await claim("22222");
  const third = await claim("33333");
  assert.deepEqual(third.body, { status: "waitlisted", position: 1, limit: 2 });
  assert.equal((await claim("44444")).body.position, 2);
  assert.equal((await claim("33333")).body.position, 1, "asking again keeps the place");
  assert.deepEqual((await call("GET", "/bot/status")).body, { taken: 2, limit: 2, waiting: 2 });
});

test("an unused code lapses, loses its role and frees its place for the waitlist", async () => {
  const a = (await claim("11111")).body.code;
  await claim("22222");
  await claim("33333");
  age(a);
  const swept = (await sweep()).body;
  assert.deepEqual(swept.lapsed, [{ code: a, discord_id: "11111" }]);
  assert.deepEqual(swept.remove_role, [{ code: a, discord_id: "11111", revoked: false }]);
  assert.equal(swept.promoted.length, 1);
  assert.equal(swept.promoted[0].discord_id, "33333");
  assert.equal((await claim("33333")).body.status, "pending");
  // The lapsed code can't join or download any more.
  const join = await service.fetch(
    new Request(`${ORIGIN}/beta/activate`, { method: "POST", body: JSON.stringify({ code: a }) }),
    env,
  );
  assert.equal(join.status, 403);
  assert.match((await join.json()).error, /expired/);
  // Its owner asks again and waits like anyone else.
  assert.equal((await claim("11111")).body.status, "waitlisted");
  assert.deepEqual((await sweep()).body, { lapsed: [], remove_role: [], promoted: [] });
});

test("a code used to join keeps its place and never lapses", async () => {
  const a = (await claim("11111")).body.code;
  const join = await service.fetch(
    new Request(`${ORIGIN}/beta/activate`, { method: "POST", body: JSON.stringify({ code: a, system: "windows x86_64" }) }),
    env,
  );
  assert.equal(join.status, 200);
  age(a);
  assert.deepEqual((await sweep()).body.lapsed, []);
  assert.deepEqual((await claim("11111")).body, { status: "joined", code: a, system: "windows x86_64" });
});

test("a code turned off with admin.js takes the role away and can't be claimed again", async () => {
  const a = (await claim("11111")).body.code;
  await call("POST", "/admin/revoke", { body: { code: a }, token: ADMIN });
  assert.deepEqual((await sweep()).body.remove_role, [{ code: a, discord_id: "11111", revoked: true }]);
  assert.deepEqual((await claim("11111")).body, { status: "revoked" });
});

test("codes made with admin.js only take a place once used", async () => {
  await call("POST", "/admin/codes", { body: { count: 5 }, token: ADMIN });
  assert.equal((await claim("11111")).body.status, "new");
  assert.equal((await claim("22222")).body.status, "new");
});
