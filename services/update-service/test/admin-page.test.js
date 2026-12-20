import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";

import service, { forgetReleases } from "../src/index.js";
import { fakeD1 } from "./fake-d1.js";

const ORIGIN = "https://melo-updates.example.workers.dev";
const REPO = "aarush-io/melo-builds";
const ADMIN = "admin-secret-for-tests";
const BOT = "bot-secret-for-tests";
const ASSETS = [{ id: 2, name: "Melo_1.0.0-beta.2_x64-setup.exe", size: 9_000_000 }];

let env;

beforeEach(() => {
  forgetReleases();
  env = { DB: fakeD1(), BUILDS_REPO: REPO, GITHUB_TOKEN: "gh", ADMIN_TOKEN: ADMIN, BETA_BOT_TOKEN: BOT, BETA_LIMIT: "200" };
  globalThis.fetch = async (input) => {
    const url = String(input);
    if (url.endsWith("/releases/latest")) return Response.json({ tag_name: "v1.0.0-beta.2", assets: ASSETS });
    if (url.endsWith("/releases/assets/2")) {
      return new Response(null, { status: 302, headers: { Location: "https://objects.example/2" } });
    }
    return new Response("unexpected", { status: 500 });
  };
});

function call(method, path, { form, cookie, token, body, origin, site } = {}) {
  const headers = {};
  if (site) headers["Sec-Fetch-Site"] = site;
  if (cookie) headers.Cookie = cookie;
  if (token) headers.Authorization = `Bearer ${token}`;
  if (origin) headers.Origin = origin;
  let payload;
  if (form) payload = new URLSearchParams(form);
  else if (body !== undefined) {
    headers["Content-Type"] = "application/json";
    payload = JSON.stringify(body);
  }
  return service.fetch(new Request(`${ORIGIN}${path}`, { method, headers, body: payload, redirect: "manual" }), env);
}

async function signIn() {
  const res = await call("POST", "/admin/page/login", { form: { token: ADMIN }, origin: ORIGIN });
  assert.equal(res.status, 303);
  const cookie = res.headers.get("Set-Cookie");
  assert.match(cookie, /HttpOnly/);
  assert.match(cookie, /Path=\/admin/);
  assert.match(cookie, /SameSite=Strict/);
  assert.ok(!cookie.includes(ADMIN), "the token itself is never in the cookie");
  return cookie.split(";")[0];
}

test("the dashboard needs the admin token", async () => {
  const page = await (await call("GET", "/admin")).text();
  assert.match(page, /Sign in/);
  assert.doesNotMatch(page, /Codes claimed/);

  const wrong = await call("POST", "/admin/page/login", { form: { token: "nope" } });
  assert.equal(wrong.status, 403);
  assert.equal(wrong.headers.get("Set-Cookie"), null);

  const forged = await call("GET", "/admin", { cookie: `melo_admin=${Date.now() + 1e9}.abcdef` });
  assert.doesNotMatch(await forged.text(), /Codes claimed/);

  const cookie = await signIn();
  assert.match(await (await call("GET", "/admin", { cookie })).text(), /Codes claimed/);
});

test("signing in from another site is refused", async () => {
  const res = await call("POST", "/admin/page/login", { form: { token: ADMIN }, origin: "https://evil.example" });
  assert.equal(res.status, 403);
  const site = await call("POST", "/admin/page/login", { form: { token: ADMIN }, site: "cross-site" });
  assert.equal(site.status, 403);
});

test("a browser's own form post signs in, even when it sends Origin: null", async () => {
  const res = await call("POST", "/admin/page/login", { form: { token: ADMIN }, origin: "null", site: "same-origin" });
  assert.equal(res.status, 303);
  assert.match(res.headers.get("Set-Cookie"), /^melo_admin=/);
});

test("the dashboard counts claims, downloads, joins and the waitlist", async () => {
  const claim = await call("POST", "/bot/claim", { token: BOT, body: { discord_id: "111111", name: "tester-one" } });
  const { code } = await claim.json();
  await call("POST", "/bot/claim", { token: BOT, body: { discord_id: "222222", name: "tester-two" } });

  const dl = await call("POST", "/get", { form: { code, name: ASSETS[0].name } });
  assert.equal(dl.status, 302);
  const joined = await call("POST", "/beta/activate", { body: { code, system: "windows x86_64" } });
  assert.equal(joined.status, 200);

  const cookie = await signIn();
  const html = await (await call("GET", "/admin", { cookie })).text();
  const tile = (label) => new RegExp(`${label}</p><p class="value">([^<]+)<`).exec(html)?.[1];
  assert.equal(tile("Codes claimed"), "2");
  assert.equal(tile("Downloaded"), "1");
  assert.equal(tile("Joined"), "1");
  assert.equal(tile("Active today"), "1");
  assert.equal(tile("Waiting to join"), "1");
  assert.equal(tile("Places taken"), "2 / 200");
  assert.match(html, /tester-one/);
  assert.match(html, /Windows/);
});

test("names from Discord can't put markup on the page", async () => {
  await call("POST", "/bot/claim", { token: BOT, body: { discord_id: "333333", name: "<script>x</script>" } });
  const cookie = await signIn();
  const html = await (await call("GET", "/admin", { cookie })).text();
  assert.doesNotMatch(html, /<script>x/);
  assert.match(html, /&lt;script&gt;x/);
});

test("a code can be turned off from the dashboard", async () => {
  const { code } = await (await call("POST", "/bot/claim", { token: BOT, body: { discord_id: "444444", name: "t" } })).json();
  assert.equal((await call("POST", "/admin/page/revoke", { form: { code } })).status, 403, "not signed in");
  const cookie = await signIn();
  const res = await call("POST", "/admin/page/revoke", { form: { code }, cookie, origin: ORIGIN });
  assert.equal(res.status, 303);
  const row = env.DB.raw.prepare("SELECT revoked_at FROM codes WHERE code = ?").get(code);
  assert.ok(row.revoked_at);
});

test("signing out forgets the cookie", async () => {
  const res = await call("POST", "/admin/page/logout");
  assert.match(res.headers.get("Set-Cookie"), /Max-Age=0/);
});
