// The Melo update service: a Cloudflare Worker that hands Melo Desktop's private betas to
// computers that joined with a code.
//
// Betas are releases in a private GitHub repository (BUILDS_REPO). The Worker holds a token
// that can read it and never gives that token out. For each download it checks the
// computer's device token, then sends it to GitHub's own download link, which works for a
// few minutes, so the file comes straight from GitHub. Stable updates don't come through
// here: stable copies of Melo read melo-desktop's public Releases page.
//
//   POST /beta/activate                 a code in, a device token out (each code works once)
//   GET  /beta/latest.json              the newest beta's update file, for a device token
//   GET  /beta/download/<tag>/<file>    a beta file, for a device token
//   GET  /  and  POST /                 a page where a tester enters their code to download
//   POST /get                           a download from that page
//   GET|POST /admin/codes, POST /admin/note, POST /admin/revoke   for ADMIN_TOKEN only
//   GET  /admin  and  POST /admin/page/...   Aarush's beta dashboard, signed in with ADMIN_TOKEN
//   POST /bot/claim, POST /bot/sweep, GET /bot/status   for the Discord bot (BETA_BOT_TOKEN)
//
// Bindings (see wrangler.toml): DB (D1, schema.sql), BUILDS_REPO, BETA_LIMIT,
// CODE_EXPIRY_DAYS, and the secrets GITHUB_TOKEN, ADMIN_TOKEN and BETA_BOT_TOKEN.

import { MARK_PATH, WORDMARK_PATH } from "./brand.js";
import { bot } from "./bot.js";
import { adminPage } from "./admin-page.js";

/** Letters and digits that can't be mistaken for one another: no I, L, O, U, 0 or 1. */
const ALPHABET = "ABCDEFGHJKMNPQRSTVWXYZ23456789";
const CODE_LENGTH = 12;
/** How long a looked-up release is reused before asking GitHub again, in milliseconds. */
const RELEASE_TTL = 60_000;
const MAX_CODES_AT_ONCE = 500;
/** What a tester can install by hand, as opposed to update packages and signatures. */
const INSTALLERS = [
  { test: /-setup\.exe$/i, label: "Windows installer", os: "windows", updates: true },
  { test: /\.dmg$/i, label: "macOS disk image", os: "mac", updates: true },
  { test: /\.AppImage$/, label: "Linux AppImage", os: "linux", updates: true },
  { test: /\.deb$/, label: "Linux .deb package", os: "linux", updates: false },
  { test: /\.rpm$/, label: "Linux .rpm package", os: "linux", updates: false },
];
/** Where GitHub's short-lived release file links point. */
const FILE_HOSTS = "https://*.githubusercontent.com";
const OS_NAMES = { windows: "Windows", mac: "macOS", linux: "Linux" };

export default {
  async fetch(request, env) {
    try {
      return await route(request, env);
    } catch (e) {
      console.error("request failed", e);
      return json({ error: "something went wrong in the update service" }, 500);
    }
  },
};

async function route(request, env) {
  const url = new URL(request.url);
  const path = url.pathname.replace(/\/+$/, "") || "/";
  const method = request.method;

  if (path === "/health") return new Response("ok");
  if (path === "/beta/activate" && method === "POST") return activate(request, env);
  if (path === "/beta/latest.json" && method === "GET") return betaManifest(request, env, url);
  if (path.startsWith("/beta/download/") && method === "GET") {
    return betaDownload(request, env, path.slice("/beta/download/".length));
  }
  if (path === "/" && method === "GET") return page(codeForm());
  if (path === "/" && method === "POST") return downloadPage(request, env);
  if (path === "/get" && method === "POST") return pageDownload(request, env);
  if (path === "/admin" || path.startsWith("/admin/page")) return adminPage(request, env, path, method);
  if (path.startsWith("/admin/")) return admin(request, env, path, method);
  if (path.startsWith("/bot/")) return bot(request, env, path, method);
  return json({ error: "not found" }, 404);
}

// Codes and device tokens

/** A code as typed, tidied to MELO-XXXX-XXXX-XXXX, or null if it can't be one. */
export function normalizeCode(input) {
  if (typeof input !== "string") return null;
  let raw = input.toUpperCase().replace(/[^A-Z0-9]/g, "");
  if (raw.length === CODE_LENGTH + 4 && raw.startsWith("MELO")) raw = raw.slice(4);
  if (raw.length !== CODE_LENGTH || [...raw].some((c) => !ALPHABET.includes(c))) return null;
  return `MELO-${raw.slice(0, 4)}-${raw.slice(4, 8)}-${raw.slice(8)}`;
}

/** A new random code. Bytes that would favour some letters are thrown away. */
export function newCode() {
  let raw = "";
  const limit = 256 - (256 % ALPHABET.length);
  while (raw.length < CODE_LENGTH) {
    for (const byte of crypto.getRandomValues(new Uint8Array(16))) {
      if (byte < limit && raw.length < CODE_LENGTH) raw += ALPHABET[byte % ALPHABET.length];
    }
  }
  return normalizeCode(raw);
}

function newToken() {
  const bytes = crypto.getRandomValues(new Uint8Array(32));
  return btoa(String.fromCharCode(...bytes))
    .replaceAll("+", "-")
    .replaceAll("/", "_")
    .replace(/=+$/, "");
}

export async function sha256(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export function now() {
  return new Date().toISOString();
}

export function bearer(request) {
  const header = request.headers.get("Authorization") ?? "";
  const match = /^Bearer\s+(\S+)$/i.exec(header);
  return match ? match[1] : null;
}

async function activate(request, env) {
  const body = await request.json().catch(() => null);
  const code = normalizeCode(body?.code);
  if (!code) return json({ error: "that isn't a beta code" }, 400);
  const system = typeof body?.system === "string" ? body.system.slice(0, 40) : null;
  const token = newToken();
  const at = now();
  // One statement, so two computers using the same code at once can't both win.
  const won = await env.DB.prepare(
    `UPDATE codes SET used_at = ?1, token_hash = ?2, system = ?3, last_seen = ?1
     WHERE code = ?4 AND used_at IS NULL AND revoked_at IS NULL
       AND (expires_at IS NULL OR expires_at > ?1) RETURNING code`,
  )
    .bind(at, await sha256(token), system, code)
    .first();
  if (won) return json({ token });
  const row = await env.DB.prepare(
    "SELECT used_at, revoked_at, expires_at FROM codes WHERE code = ?1",
  )
    .bind(code)
    .first();
  if (!row) return json({ error: "there is no such code" }, 404);
  if (row.revoked_at) return json({ error: "that code has been turned off" }, 403);
  if (!row.used_at && row.expires_at && row.expires_at <= at) {
    return json({ error: "that code has expired; ask the Melo bot for a new one" }, 403);
  }
  return json({ error: "that code has already been used" }, 409);
}

/** The code a device token belongs to, if it may still have betas. Notes when it was seen. */
async function device(request, env) {
  const token = bearer(request);
  if (!token) return null;
  const row = await env.DB.prepare(
    `UPDATE codes SET last_seen = ?1
     WHERE token_hash = ?2 AND revoked_at IS NULL RETURNING code`,
  )
    .bind(now(), await sha256(token))
    .first();
  return row?.code ?? null;
}

/** The code typed on the download page, if it is one that hasn't been turned off. */
async function liveCode(env, input) {
  const code = normalizeCode(input);
  if (!code) return null;
  const row = await env.DB.prepare(
    `SELECT code FROM codes WHERE code = ?1 AND revoked_at IS NULL
       AND (used_at IS NOT NULL OR expires_at IS NULL OR expires_at > ?2)`,
  )
    .bind(code, now())
    .first();
  return row ? code : null;
}

function noAccess() {
  return json({ error: "this computer isn't on the beta" }, 401, {
    "WWW-Authenticate": 'Bearer realm="Melo beta"',
  });
}

// GitHub

function github(env, path, init = {}) {
  return fetch(`https://api.github.com${path}`, {
    ...init,
    headers: {
      Authorization: `Bearer ${env.GITHUB_TOKEN}`,
      Accept: "application/vnd.github+json",
      "User-Agent": "melo-update-service",
      "X-GitHub-Api-Version": "2022-11-28",
      ...init.headers,
    },
  });
}

const releases = new Map();

/** Forgets the releases looked up so far. For tests. */
export function forgetReleases() {
  releases.clear();
}

/**
 * A release of the builds repository: the newest (`null` tag) or the one with that tag.
 * Null when there is none.
 */
async function release(env, tag = null) {
  const key = `${env.BUILDS_REPO}@${tag ?? ""}`;
  const kept = releases.get(key);
  if (kept && Date.now() - kept.at < RELEASE_TTL) return kept.release;
  const path = tag
    ? `/repos/${env.BUILDS_REPO}/releases/tags/${encodeURIComponent(tag)}`
    : `/repos/${env.BUILDS_REPO}/releases/latest`;
  const res = await github(env, path);
  if (res.status === 404) {
    releases.set(key, { at: Date.now(), release: null });
    return null;
  }
  if (!res.ok) throw new Error(`GitHub answered ${res.status} for ${path}`);
  const found = await res.json();
  releases.set(key, { at: Date.now(), release: found });
  return found;
}

/** GitHub's own short-lived link to a release file. */
async function assetLink(env, asset) {
  const res = await github(env, `/repos/${env.BUILDS_REPO}/releases/assets/${asset.id}`, {
    headers: { Accept: "application/octet-stream" },
    redirect: "manual",
  });
  const location = res.headers.get("Location");
  if (res.status >= 300 && res.status < 400 && location) return location;
  throw new Error(`GitHub answered ${res.status} for file ${asset.name}`);
}

function asset(found, name) {
  return found?.assets?.find((a) => a.name === name) ?? null;
}

// Updates

/**
 * The beta's update file, with each download pointed at this service instead of the
 * private repository, which Melo can't reach.
 */
export function rewriteManifest(manifest, origin, tag) {
  const platforms = {};
  for (const [key, platform] of Object.entries(manifest.platforms ?? {})) {
    const name = decodeURIComponent(new URL(platform.url).pathname.split("/").pop());
    platforms[key] = {
      ...platform,
      url: `${origin}/beta/download/${encodeURIComponent(tag)}/${encodeURIComponent(name)}`,
    };
  }
  return { ...manifest, platforms };
}

async function betaManifest(request, env, url) {
  if (!(await device(request, env))) return noAccess();
  const newest = await release(env);
  const file = asset(newest, "latest.json");
  // No beta out yet: Tauri's updater reads 204 as "nothing new".
  if (!file) return new Response(null, { status: 204 });
  const res = await fetch(await assetLink(env, file));
  if (!res.ok) throw new Error(`GitHub answered ${res.status} for latest.json`);
  const manifest = rewriteManifest(await res.json(), url.origin, newest.tag_name);
  return json(manifest, 200, { "Cache-Control": "no-store" });
}

async function betaDownload(request, env, rest) {
  if (!(await device(request, env))) return noAccess();
  const [tag, name, extra] = rest.split("/").map((part) => decodeURIComponent(part));
  if (!tag || !name || extra !== undefined) return json({ error: "not found" }, 404);
  const file = asset(await release(env, tag), name);
  if (!file) return json({ error: "there is no such beta file" }, 404);
  return Response.redirect(await assetLink(env, file), 302);
}

// The download page

async function form(request) {
  const data = await request.formData().catch(() => null);
  return {
    code: data?.get("code")?.toString() ?? "",
    name: data?.get("name")?.toString() ?? "",
  };
}

async function downloadPage(request, env) {
  const { code: typed } = await form(request);
  const code = await liveCode(env, typed);
  if (!code) return page(codeForm("That code isn't right, has expired or has been turned off."), 403);
  const newest = await release(env);
  if (!newest) {
    return page(`
      ${intro("Private beta", "You're in. The first beta is almost here.")}
      <p>No beta is out yet. Look again after the next announcement in the Melo Discord.</p>`);
  }
  const files = (newest.assets ?? [])
    .map((a) => ({ asset: a, kind: INSTALLERS.find((k) => k.test.test(a.name)) }))
    .filter((r) => r.kind);
  if (!files.length) {
    return page(`
      ${intro(`Private beta · ${newest.tag_name}`, "You're in. Thanks for testing!")}
      <p>This beta has no installers yet. Look again in a few minutes.</p>`);
  }
  const os = systemOf(request);
  const main = files.find((f) => f.kind.os === os && f.kind.updates);
  const others = files.filter((f) => f !== main);
  const handMade = others.some((f) => !f.kind.updates);
  return page(`
    ${intro(`Private beta · ${newest.tag_name}`, "You're in. Thanks for testing!")}
    <p>If something breaks or feels off, tell us in the Melo Discord. Every report helps make
    Melo better.</p>
    <div class="card">
      ${
        main
          ? `${download(code, main.asset, `Download for ${OS_NAMES[os]}`, "big", main.kind.label)}
      <p class="meta">${escape(main.asset.name)} · ${size(main.asset)}</p>`
          : ""
      }
      <div class="others">
        ${others.map((f) => download(code, f.asset, f.kind.label, "chip", `${f.asset.name}, ${size(f.asset)}`)).join("")}
      </div>
      ${
        handMade
          ? `<p class="small">The .deb and .rpm packages don't update themselves. Use the AppImage to get updates.</p>`
          : ""
      }
    </div>
    <div class="card">
      <h2>After installing</h2>
      <ol>
        <li><span>Open Melo and go to <b>Settings, About</b>.</span></li>
        <li><span>Click <b>Join the private beta</b> and enter the same code.</span></li>
        <li><span>That's it. Melo updates itself whenever a new beta is out.</span></li>
      </ol>
      <p class="small">Your code works on one computer. Please don't share it.</p>
    </div>
    ${betaWarning()}`);
}

/** A button that downloads one installer from the newest beta. */
function download(code, file, label, style, title) {
  return `
    <form method="post" action="/get">
      <input type="hidden" name="code" value="${escape(code)}">
      <input type="hidden" name="name" value="${escape(file.name)}">
      <button type="submit" class="${style}" title="${escape(title)}">${
        style === "big" ? windowsIcon(label) : ""
      }${escape(label)}</button>
    </form>`;
}

function windowsIcon(label) {
  if (!label.endsWith("Windows")) return "";
  return `<svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M3 5.5 10.5 4.4v7.1H3zm8.5-1.2L21 3v8.5h-9.5zM3 12.5h7.5v7.1L3 18.5zm8.5 0H21V21l-9.5-1.3z"/></svg>`;
}

function size(file) {
  const mb = file.size / 1_048_576;
  return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
}

/** The visitor's system, from their browser's own description of itself. */
export function systemOf(request) {
  const hint = (request.headers.get("Sec-CH-UA-Platform") ?? "").replaceAll('"', "");
  const agent = request.headers.get("User-Agent") ?? "";
  if (/windows/i.test(hint) || /Windows NT/.test(agent)) return "windows";
  if (/mac/i.test(hint) || /Macintosh|Mac OS X/.test(agent)) {
    return /iPhone|iPad/.test(agent) ? null : "mac";
  }
  if (/linux/i.test(hint) || (/Linux|X11/.test(agent) && !/Android/.test(agent))) {
    return /android/i.test(hint) ? null : "linux";
  }
  return null;
}

async function pageDownload(request, env) {
  const { code: typed, name } = await form(request);
  const code = await liveCode(env, typed);
  if (!code) return page(codeForm("That code isn't right, has expired or has been turned off."), 403);
  const file = asset(await release(env), name);
  if (!file || !INSTALLERS.some((k) => k.test.test(file.name))) {
    return page(`
      ${intro("Private beta", "That file isn't here.")}
      <p>That file isn't in the newest beta. Go back and pick one from the list.</p>`, 404);
  }
  // Counted for the admin page, so it can show who downloaded but never joined.
  const kind = INSTALLERS.find((k) => k.test.test(file.name));
  await env.DB.prepare("INSERT INTO downloads (at, code, os, file) VALUES (?1, ?2, ?3, ?4)")
    .bind(now(), code, kind.os, file.name)
    .run()
    .catch((e) => console.error("could not count a download", e));
  return Response.redirect(await assetLink(env, file), 302);
}

function intro(label, heading) {
  return `<p class="pill">${escape(label)}</p>
    <h1>${escape(heading)}</h1>`;
}

function betaWarning() {
  return `
    <div class="warn">
      <h2>Heads up: this is a beta</h2>
      <p>Melo is still being tested, so you may run into bugs, crashes or features that aren't
      finished. Please keep a backup of anything important.</p>
    </div>`;
}

function codeForm(problem = "") {
  return `
    ${intro("Private beta", "Help test Melo before everyone else.")}
    <p>Thanks for helping test Melo before it's out for everyone. Enter the code you were
    given to download the beta.</p>
    <div class="card">
      ${problem ? `<p class="problem" role="alert">${escape(problem)}</p>` : ""}
      <form method="post" action="/" class="code">
        <input name="code" placeholder="MELO-XXXX-XXXX-XXXX" aria-label="Beta code"
               autocomplete="off" autocapitalize="characters" spellcheck="false" required>
        <button type="submit">Show downloads</button>
      </form>
      <p class="small">Your code was sent to you in the Melo Discord.</p>
    </div>
    ${betaWarning()}`;
}

export const STYLE = `
  * { box-sizing: border-box; }
  html { background: #0d0d0f; color-scheme: dark; }
  body { margin: 0; min-height: 100vh; color: #fafafa;
         font: 15px/1.55 Inter, "Segoe UI Variable", "Segoe UI", system-ui, -apple-system, sans-serif;
         background:
           radial-gradient(40rem 28rem at 15% -5%, rgb(143 227 188 / 16%), transparent 70%),
           radial-gradient(36rem 26rem at 95% 15%, rgb(156 132 255 / 12%), transparent 70%),
           radial-gradient(40rem 26rem at 50% 110%, rgb(229 120 80 / 8%), transparent 70%),
           #0d0d0f; }
  main { max-width: 34rem; margin: 0 auto; padding: 3.5rem 1.25rem 3rem; }
  .brand { display: flex; align-items: center; gap: 10px; margin-bottom: 2.5rem; }
  .pill { display: inline-block; margin: 0 0 1rem; padding: 4px 10px; border-radius: 999px;
          font-size: 12px; font-weight: 600; letter-spacing: .04em; text-transform: uppercase;
          color: #8fe3bc; background: rgb(143 227 188 / 10%); border: 1px solid rgb(143 227 188 / 25%); }
  h1 { font-size: clamp(1.9rem, 6vw, 2.4rem); line-height: 1.1; letter-spacing: -.02em; margin: 0 0 .9rem; }
  h2 { font-size: 14px; margin: 0 0 .35rem; }
  p { color: #a4a4aa; margin: 0 0 .9rem; }
  b { color: #fafafa; font-weight: 600; }
  .card { margin-top: 1.5rem; padding: 1.4rem; border-radius: 16px; border: 1px solid #2c2c2e;
          background: rgb(20 20 22 / 82%); }
  .card > :last-child { margin-bottom: 0; }
  form { margin: 0; }
  .code { display: flex; flex-wrap: wrap; gap: 10px; }
  input { flex: 1 1 14rem; min-width: 0; padding: 13px 16px; border-radius: 10px; border: 1px solid #2c2c2e;
          background: #1e1e20; color: #fafafa; letter-spacing: .06em;
          font: 15px "JetBrains Mono", "Cascadia Code", Consolas, ui-monospace, monospace; }
  input::placeholder { color: #6f6f75; }
  input:focus, button:focus-visible { outline: 2px solid #8fe3bc; outline-offset: 2px; }
  button { font: inherit; font-weight: 600; cursor: pointer; border: 0; border-radius: 999px;
           background: #fafafa; color: #000; padding: 12px 22px; display: inline-flex;
           align-items: center; justify-content: center; gap: 10px; }
  button:hover { background: #fff; }
  button.big { width: 100%; padding: 15px; font-size: 16px; }
  .meta { text-align: center; font-size: 13px; color: #86868c; margin: .6rem 0 1.1rem; }
  .others { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
  button.chip { background: #1e1e20; color: #d4d4d8; border: 1px solid #2c2c2e; padding: 7px 13px;
                font-size: 13px; font-weight: 500; }
  button.chip:hover { background: #29292c; color: #fafafa; }
  .small { font-size: 13px; color: #86868c; margin-top: .8rem; }
  .problem { color: #ff8a80; margin-bottom: .8rem; }
  ol { list-style: none; margin: .4rem 0 0; padding: 0; counter-reset: step; }
  li { counter-increment: step; display: flex; gap: 12px; margin: .7rem 0; color: #d4d4d8; font-size: 14px; }
  li::before { content: counter(step); flex: none; width: 24px; height: 24px; border-radius: 50%;
               background: #29292c; color: #fafafa; font-size: 12px; font-weight: 700;
               display: flex; align-items: center; justify-content: center; }
  .warn { margin-top: 1.4rem; padding: 1rem 1.1rem; border-radius: 12px;
          background: rgb(245 165 36 / 8%); border: 1px solid rgb(245 165 36 / 30%); }
  .warn h2 { color: #f5c26b; }
  .warn p { color: #c9c3b6; font-size: 14px; margin: 0; }
  footer { margin-top: 1.8rem; text-align: center; font-size: 13px; color: #86868c; }
  footer span { color: #8fe3bc; }
`;

// The browser tab icon: the app icon's mint M on near-black, inlined so the page loads nothing else.
export const FAVICON = `data:image/svg+xml,${encodeURIComponent(
  `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><defs><linearGradient id="m" x1="0" y1="60.72" x2="0" y2="195.28" gradientUnits="userSpaceOnUse"><stop offset="0" stop-color="#cbe4d8"/><stop offset="1" stop-color="#8fe3bc"/></linearGradient></defs><rect width="256" height="256" rx="56" fill="#05060a"/><path fill="url(#m)" transform="translate(28 28) scale(0.78)" d="${MARK_PATH}"/></svg>`,
)}`;

function page(body, status = 200) {
  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<meta name="theme-color" content="#0d0d0f">
<title>Melo private beta</title>
<link rel="icon" href="${FAVICON}">
<style>${STYLE}</style>
</head>
<body>
<main>
<div class="brand" role="img" aria-label="Melo">
  <svg width="34" height="34" viewBox="0 0 256 256" aria-hidden="true">
    <defs><linearGradient id="m" x1="0" y1="60.72" x2="0" y2="195.28" gradientUnits="userSpaceOnUse">
      <stop offset="0" stop-color="#cbe4d8"/><stop offset="1" stop-color="#8fe3bc"/></linearGradient></defs>
    <path fill="url(#m)" d="${MARK_PATH}"/>
  </svg>
  <svg height="24" width="77" viewBox="0 240 2300 720" aria-hidden="true"><path fill="#fafafa" d="${WORDMARK_PATH}"/></svg>
</div>
${body}
<footer>Thank you for being one of Melo's first testers. <span>♥</span></footer>
</main>
</body>
</html>`;
  return new Response(html, {
    status,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      // A download is a form sent here that answers with a redirect to GitHub's own link;
      // browsers check form-action against every hop of that redirect, so GitHub's file
      // host has to be allowed too, or the button silently does nothing.
      "Content-Security-Policy": `default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'self' ${FILE_HOSTS}`,
      "X-Frame-Options": "DENY",
      "Referrer-Policy": "no-referrer",
      "Cache-Control": "no-store",
      "Accept-CH": "Sec-CH-UA-Platform",
      Vary: "User-Agent, Sec-CH-UA-Platform",
    },
  });
}

export function escape(text) {
  return String(text).replace(
    /[&<>"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
}

// Admin

function isAdmin(request, env) {
  return holdsSecret(request, env.ADMIN_TOKEN);
}

/** Whether the request's bearer token is this secret. */
export async function holdsSecret(request, secret) {
  const given = bearer(request);
  if (!secret || !given) return false;
  // Compare hashes, so the time taken says nothing about the token.
  const [a, b] = await Promise.all([sha256(given), sha256(secret)]);
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

async function admin(request, env, path, method) {
  if (!(await isAdmin(request, env))) return json({ error: "not found" }, 404);
  const body = method === "POST" ? await request.json().catch(() => ({})) : {};

  if (path === "/admin/codes" && method === "GET") {
    const { results } = await env.DB.prepare(
      `SELECT code, note, created_at, used_at, system, last_seen, revoked_at, discord_id,
              expires_at, lapsed_at
       FROM codes ORDER BY created_at, code`,
    ).all();
    return json({ codes: results });
  }

  if (path === "/admin/codes" && method === "POST") {
    const count = Number(body.count ?? 1);
    if (!Number.isInteger(count) || count < 1 || count > MAX_CODES_AT_ONCE) {
      return json({ error: `make between 1 and ${MAX_CODES_AT_ONCE} codes at a time` }, 400);
    }
    const note = typeof body.note === "string" ? body.note.slice(0, 100) : "";
    const at = now();
    const codes = Array.from({ length: count }, newCode);
    await env.DB.batch(
      codes.map((code) =>
        env.DB.prepare("INSERT INTO codes (code, note, created_at) VALUES (?1, ?2, ?3)").bind(
          code,
          note,
          at,
        ),
      ),
    );
    return json({ codes });
  }

  if (path === "/admin/note" && method === "POST") {
    const code = normalizeCode(body.code);
    const note = typeof body.note === "string" ? body.note.slice(0, 100) : "";
    const row = code
      ? await env.DB.prepare("UPDATE codes SET note = ?1 WHERE code = ?2 RETURNING code")
          .bind(note, code)
          .first()
      : null;
    return row ? json({ code, note }) : json({ error: "there is no such code" }, 404);
  }

  if (path === "/admin/revoke" && method === "POST") {
    const code = normalizeCode(body.code);
    const row = code
      ? await env.DB.prepare(
          "UPDATE codes SET revoked_at = COALESCE(revoked_at, ?1) WHERE code = ?2 RETURNING code",
        )
          .bind(now(), code)
          .first()
      : null;
    return row ? json({ code, revoked: true }) : json({ error: "there is no such code" }, 404);
  }

  return json({ error: "not found" }, 404);
}

export function json(value, status = 200, headers = {}) {
  return new Response(JSON.stringify(value), {
    status,
    headers: { "Content-Type": "application/json", ...headers },
  });
}
