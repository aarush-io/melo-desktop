import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";

import service, { forgetReleases, newCode, normalizeCode, rewriteManifest, systemOf } from "../src/index.js";
import { fakeD1 } from "./fake-d1.js";

const ORIGIN = "https://melo-updates.example.workers.dev";
const REPO = "aarush-io/melo-builds";
const ADMIN = "admin-secret-for-tests";
const TAG = "v1.0.0-beta.2";

const ASSETS = [
  { id: 1, name: "latest.json", size: 900 },
  { id: 2, name: "Melo_1.0.0-beta.2_x64-setup.exe", size: 9_000_000 },
  { id: 3, name: "Melo_1.0.0-beta.2_x64-setup.exe.sig", size: 400 },
  { id: 4, name: "Melo_1.0.0-beta.2_amd64.AppImage", size: 90_000_000 },
  { id: 5, name: "Melo_1.0.0-beta.2_amd64.deb", size: 12_000_000 },
  { id: 6, name: "Melo_1.0.0-beta.2_universal.app.tar.gz", size: 14_000_000 },
];

const MANIFEST = {
  version: "1.0.0-beta.2",
  notes: "Fixes",
  pub_date: "2026-12-20T10:00:00Z",
  platforms: {
    "windows-x86_64": {
      signature: "sig-win",
      url: `https://github.com/${REPO}/releases/download/${TAG}/Melo_1.0.0-beta.2_x64-setup.exe`,
    },
    "linux-x86_64": {
      signature: "sig-linux",
      url: `https://github.com/${REPO}/releases/download/${TAG}/Melo_1.0.0-beta.2_amd64.AppImage`,
    },
  },
};

let env;
let calls;
let published;

beforeEach(() => {
  forgetReleases();
  env = { DB: fakeD1(), BUILDS_REPO: REPO, GITHUB_TOKEN: "github-secret", ADMIN_TOKEN: ADMIN };
  calls = [];
  published = true;
  globalThis.fetch = async (input, init = {}) => {
    const url = String(input);
    const headers = new Headers(init.headers);
    calls.push({ url, auth: headers.get("Authorization") });
    const release = { tag_name: TAG, assets: ASSETS };
    if (url === `https://api.github.com/repos/${REPO}/releases/latest`) {
      return published ? Response.json(release) : new Response("", { status: 404 });
    }
    if (url === `https://api.github.com/repos/${REPO}/releases/tags/${encodeURIComponent(TAG)}`) {
      return Response.json(release);
    }
    const file = /\/releases\/assets\/(\d+)$/.exec(url);
    if (file) {
      assert.equal(headers.get("Accept"), "application/octet-stream");
      assert.equal(init.redirect, "manual");
      return new Response(null, {
        status: 302,
        headers: { Location: `https://objects.example/${file[1]}?signed=1` },
      });
    }
    if (url === "https://objects.example/1?signed=1") return Response.json(MANIFEST);
    return new Response("unexpected", { status: 500 });
  };
});

function call(method, path, { body, token, form, agent } = {}) {
  const headers = {};
  if (agent) headers["User-Agent"] = agent;
  let payload;
  if (token) headers.Authorization = `Bearer ${token}`;
  if (form) {
    payload = new URLSearchParams(form);
  } else if (body !== undefined) {
    headers["Content-Type"] = "application/json";
    payload = JSON.stringify(body);
  }
  return service.fetch(new Request(`${ORIGIN}${path}`, { method, headers, body: payload }), env);
}

async function makeCodes(count, note) {
  const res = await call("POST", "/admin/codes", { token: ADMIN, body: { count, note } });
  assert.equal(res.status, 200);
  return (await res.json()).codes;
}

async function join(code) {
  const res = await call("POST", "/beta/activate", { body: { code, system: "linux x86_64" } });
  return { status: res.status, body: await res.json() };
}

test("codes are tidied however they are typed", () => {
  assert.equal(normalizeCode("melo-abcd-efgh-jkmn"), "MELO-ABCD-EFGH-JKMN");
  assert.equal(normalizeCode(" abcd efgh jkmn "), "MELO-ABCD-EFGH-JKMN");
  assert.equal(normalizeCode("MELOABCDEFGHJKMN"), "MELO-ABCD-EFGH-JKMN");
  assert.equal(normalizeCode("MELO-ABCD-EFGH-JKM"), null, "too short");
  assert.equal(normalizeCode("MELO-ABCD-EFGH-JKM0"), null, "0 is never used");
  assert.equal(normalizeCode(42), null);
});

test("new codes are well formed and different", () => {
  const codes = new Set(Array.from({ length: 200 }, newCode));
  assert.equal(codes.size, 200);
  for (const code of codes) assert.match(code, /^MELO-[A-HJKMNP-TV-Z2-9]{4}(-[A-HJKMNP-TV-Z2-9]{4}){2}$/);
});

test("the admin side is hidden without the admin token", async () => {
  assert.equal((await call("GET", "/admin/codes")).status, 404);
  assert.equal((await call("GET", "/admin/codes", { token: "wrong" })).status, 404);
  delete env.ADMIN_TOKEN;
  assert.equal((await call("GET", "/admin/codes", { token: ADMIN })).status, 404);
});

test("codes are made, noted and listed", async () => {
  const codes = await makeCodes(3, "batch one");
  assert.equal(codes.length, 3);
  const noted = await call("POST", "/admin/note", { token: ADMIN, body: { code: codes[0], note: "sam#1" } });
  assert.equal(noted.status, 200);
  const list = await (await call("GET", "/admin/codes", { token: ADMIN })).json();
  assert.equal(list.codes.length, 3);
  assert.equal(list.codes.find((c) => c.code === codes[0]).note, "sam#1");
  assert.ok(list.codes.every((c) => c.used_at === null));
  assert.ok(list.codes.every((c) => !("token_hash" in c)), "token hashes never leave");
  const tooMany = await call("POST", "/admin/codes", { token: ADMIN, body: { count: 501 } });
  assert.equal(tooMany.status, 400);
});

test("each code joins one computer", async () => {
  const [code] = await makeCodes(1);
  const first = await join(code.toLowerCase());
  assert.equal(first.status, 200);
  assert.match(first.body.token, /^[A-Za-z0-9_-]{43}$/);
  assert.equal((await join(code)).status, 409);
  assert.equal((await join("MELO-ABCD-EFGH-JKMN")).status, 404);
  assert.equal((await join("not a code")).status, 400);
  const row = env.DB.raw.prepare("SELECT token_hash, system FROM codes WHERE code = ?").get(code);
  assert.notEqual(row.token_hash, first.body.token, "only a hash of the token is kept");
  assert.equal(row.system, "linux x86_64");
});

test("two computers racing for one code can't both win", async () => {
  const [code] = await makeCodes(1);
  const results = await Promise.all([join(code), join(code), join(code)]);
  assert.deepEqual(results.map((r) => r.status).sort(), [200, 409, 409]);
});

test("a turned-off code can't join", async () => {
  const [code] = await makeCodes(1);
  await call("POST", "/admin/revoke", { token: ADMIN, body: { code } });
  assert.equal((await join(code)).status, 403);
});

test("the beta update file needs a device token and points downloads here", async () => {
  assert.equal((await call("GET", "/beta/latest.json")).status, 401);
  assert.equal((await call("GET", "/beta/latest.json", { token: "made-up" })).status, 401);
  const [code] = await makeCodes(1);
  const { body } = await join(code);
  const res = await call("GET", "/beta/latest.json", { token: body.token });
  assert.equal(res.status, 200);
  const manifest = await res.json();
  assert.equal(manifest.version, "1.0.0-beta.2");
  assert.equal(manifest.platforms["windows-x86_64"].signature, "sig-win");
  assert.equal(
    manifest.platforms["windows-x86_64"].url,
    `${ORIGIN}/beta/download/v1.0.0-beta.2/Melo_1.0.0-beta.2_x64-setup.exe`,
  );
  // The GitHub token goes to GitHub's API only, never to the file host.
  for (const c of calls) {
    if (c.url.startsWith("https://api.github.com/")) assert.equal(c.auth, "Bearer github-secret");
    else assert.equal(c.auth, null);
  }
  const seen = env.DB.raw.prepare("SELECT last_seen FROM codes WHERE code = ?").get(code);
  assert.ok(seen.last_seen);
});

test("with no beta out yet, the update file says there is nothing new", async () => {
  published = false;
  const [code] = await makeCodes(1);
  const { body } = await join(code);
  assert.equal((await call("GET", "/beta/latest.json", { token: body.token })).status, 204);
});

test("downloads go to GitHub's short-lived link", async () => {
  const [code] = await makeCodes(1);
  const { body } = await join(code);
  const res = await call("GET", `/beta/download/${TAG}/Melo_1.0.0-beta.2_amd64.AppImage`, {
    token: body.token,
  });
  assert.equal(res.status, 302);
  assert.equal(res.headers.get("Location"), "https://objects.example/4?signed=1");
  const missing = await call("GET", `/beta/download/${TAG}/other.exe`, { token: body.token });
  assert.equal(missing.status, 404);
  assert.equal((await call("GET", `/beta/download/${TAG}/Melo_1.0.0-beta.2_amd64.AppImage`)).status, 401);
});

test("a removed computer stops getting betas", async () => {
  const [code] = await makeCodes(1);
  const { body } = await join(code);
  await call("POST", "/admin/revoke", { token: ADMIN, body: { code } });
  assert.equal((await call("GET", "/beta/latest.json", { token: body.token })).status, 401);
});

test("the download page lists installers for a good code", async () => {
  const home = await call("GET", "/");
  assert.equal(home.status, 200);
  assert.match(await home.text(), /Enter the code/);
  const [code] = await makeCodes(1);
  const res = await call("POST", "/", { form: { code } });
  assert.equal(res.status, 200);
  const html = await res.text();
  assert.match(html, /Windows installer/);
  assert.match(html, /Linux AppImage/);
  assert.match(html, /don't update themselves/);
  assert.doesNotMatch(html, /\.sig/);
  assert.doesNotMatch(html, /latest\.json/);
  assert.doesNotMatch(html, /app\.tar\.gz/);
  const bad = await call("POST", "/", { form: { code: "MELO-ABCD-EFGH-JKMN" } });
  assert.equal(bad.status, 403);
});

const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/140 Safari/537.36";

test("the download page puts the visitor's own system first", async () => {
  const [code] = await makeCodes(1);
  const html = await (await call("POST", "/", { form: { code }, agent: WINDOWS })).text();
  assert.match(html, /Download for Windows/);
  assert.match(html, /Melo_1\.0\.0-beta\.2_x64-setup\.exe · 8\.6 MB/);
  assert.match(html, /After installing/);
  assert.match(html, /this is a beta/);
  const unknown = await (await call("POST", "/", { form: { code } })).text();
  assert.doesNotMatch(unknown, /Download for/);
  assert.match(unknown, /Windows installer/);
});

test("the visitor's system is read from the browser", () => {
  const ask = (headers) => systemOf(new Request(ORIGIN, { headers }));
  assert.equal(ask({ "User-Agent": WINDOWS }), "windows");
  assert.equal(ask({ "User-Agent": "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_2)" }), "mac");
  assert.equal(ask({ "User-Agent": "Mozilla/5.0 (X11; Linux x86_64)" }), "linux");
  assert.equal(ask({ "User-Agent": "Mozilla/5.0 (Linux; Android 15)" }), null);
  assert.equal(ask({ "User-Agent": "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)" }), null);
  assert.equal(ask({ "Sec-CH-UA-Platform": '"Windows"' }), "windows");
  assert.equal(ask({}), null);
});

test("the page lets its download forms follow the redirect to GitHub", async () => {
  const csp = (await call("GET", "/")).headers.get("Content-Security-Policy");
  assert.match(csp, /form-action 'self' https:\/\/\*\.githubusercontent\.com/);
  assert.match(csp, /default-src 'none'/);
});

test("the download page hands out installers only", async () => {
  const [code] = await makeCodes(1);
  const good = await call("POST", "/get", { form: { code, name: "Melo_1.0.0-beta.2_x64-setup.exe" } });
  assert.equal(good.status, 302);
  assert.equal(good.headers.get("Location"), "https://objects.example/2?signed=1");
  const sig = await call("POST", "/get", { form: { code, name: "latest.json" } });
  assert.equal(sig.status, 404);
  const noCode = await call("POST", "/get", { form: { code: "x", name: "Melo_1.0.0-beta.2_x64-setup.exe" } });
  assert.equal(noCode.status, 403);
});

test("rewriting keeps everything but the addresses", () => {
  const out = rewriteManifest(MANIFEST, ORIGIN, TAG);
  assert.equal(out.notes, "Fixes");
  assert.equal(out.platforms["linux-x86_64"].signature, "sig-linux");
  assert.ok(out.platforms["linux-x86_64"].url.startsWith(`${ORIGIN}/beta/download/`));
});
