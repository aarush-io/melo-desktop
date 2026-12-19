// The Melo update service: a Cloudflare Worker that hands Melo Desktop's private betas to
// computers that joined with a code.
//
// Betas are releases in a private GitHub repository (BUILDS_REPO). The Worker holds a token
// that can read it and never gives that token out. For each download it checks the
// computer's device token, then sends it to GitHub's own download link, which works for a
// few minutes, so the file comes straight from GitHub. Stable updates don't come through
// here: stable copies of Melo read the public melo-releases repository's Releases page.
//
//   POST /beta/activate                 a code in, a device token out (each code works once)
//   GET  /beta/latest.json              the newest beta's update file, for a device token
//   GET  /beta/download/<tag>/<file>    a beta file, for a device token
//   GET  /  and  POST /                 a page where a tester enters their code to download
//   POST /get                           a download from that page
//   GET|POST /admin/codes, POST /admin/note, POST /admin/revoke   for ADMIN_TOKEN only
//
// Bindings (see wrangler.toml): DB (D1, schema.sql), BUILDS_REPO, and the secrets
// GITHUB_TOKEN and ADMIN_TOKEN.

/** Letters and digits that can't be mistaken for one another: no I, L, O, U, 0 or 1. */
const ALPHABET = "ABCDEFGHJKMNPQRSTVWXYZ23456789";
const CODE_LENGTH = 12;
/** How long a looked-up release is reused before asking GitHub again, in milliseconds. */
const RELEASE_TTL = 60_000;
const MAX_CODES_AT_ONCE = 500;
/** What a tester can install by hand, as opposed to update packages and signatures. */
const INSTALLERS = [
  { test: /-setup\.exe$/i, label: "Windows installer", updates: true },
  { test: /\.dmg$/i, label: "macOS disk image", updates: true },
  { test: /\.AppImage$/, label: "Linux AppImage", updates: true },
  { test: /\.deb$/, label: "Linux .deb package", updates: false },
  { test: /\.rpm$/, label: "Linux .rpm package", updates: false },
];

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
  if (path.startsWith("/admin/")) return admin(request, env, path, method);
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

async function sha256(text) {
  const digest = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text));
  return [...new Uint8Array(digest)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

function now() {
  return new Date().toISOString();
}

function bearer(request) {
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
     WHERE code = ?4 AND used_at IS NULL AND revoked_at IS NULL RETURNING code`,
  )
    .bind(at, await sha256(token), system, code)
    .first();
  if (won) return json({ token });
  const row = await env.DB.prepare("SELECT used_at, revoked_at FROM codes WHERE code = ?1")
    .bind(code)
    .first();
  if (!row) return json({ error: "there is no such code" }, 404);
  if (row.revoked_at) return json({ error: "that code has been turned off" }, 403);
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
  const row = await env.DB.prepare("SELECT code FROM codes WHERE code = ?1 AND revoked_at IS NULL")
    .bind(code)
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
  if (!code) return page(codeForm("That code isn't right, or it has been turned off."), 403);
  const newest = await release(env);
  if (!newest) return page("<p>No beta is out yet. Look again after the next announcement.</p>");
  const rows = (newest.assets ?? [])
    .map((a) => ({ asset: a, kind: INSTALLERS.find((k) => k.test.test(a.name)) }))
    .filter((r) => r.kind)
    .map(
      ({ asset: a, kind }) => `
      <form method="post" action="/get">
        <input type="hidden" name="code" value="${escape(code)}">
        <input type="hidden" name="name" value="${escape(a.name)}">
        <button type="submit">${escape(kind.label)}</button>
        <span>${escape(a.name)}, ${Math.round(a.size / 1_048_576)} MB${
          kind.updates ? "" : ". Doesn't update itself; use the AppImage for updates"
        }</span>
      </form>`,
    )
    .join("");
  return page(`
    <p>Melo ${escape(newest.tag_name)}. Install it, then open Settings, About and join the
    beta with the same code so Melo brings you each new beta.</p>
    ${rows || "<p>This beta has no installers yet.</p>"}`);
}

async function pageDownload(request, env) {
  const { code: typed, name } = await form(request);
  const code = await liveCode(env, typed);
  if (!code) return page(codeForm("That code isn't right, or it has been turned off."), 403);
  const file = asset(await release(env), name);
  if (!file || !INSTALLERS.some((k) => k.test.test(file.name))) {
    return page("<p>That file isn't in the newest beta.</p>", 404);
  }
  return Response.redirect(await assetLink(env, file), 302);
}

function codeForm(problem = "") {
  return `
    ${problem ? `<p class="problem">${escape(problem)}</p>` : ""}
    <p>Enter the code you were given in the Melo Discord to download the newest beta.</p>
    <form method="post" action="/">
      <input name="code" placeholder="MELO-XXXX-XXXX-XXXX" autocomplete="off" required>
      <button type="submit">Show downloads</button>
    </form>`;
}

function page(body, status = 200) {
  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>Melo beta</title>
<style>
  body { font: 16px/1.5 system-ui, sans-serif; background: #000; color: #fafafa;
         max-width: 40rem; margin: 3rem auto; padding: 0 1rem; }
  h1 { font-size: 1.5rem; }
  form { display: flex; flex-wrap: wrap; gap: .5rem; align-items: center; margin: .75rem 0; }
  input { font: inherit; padding: .4rem .6rem; border-radius: .5rem; border: 1px solid #444;
          background: #111; color: inherit; min-width: 16rem; }
  button { font: inherit; padding: .4rem .9rem; border-radius: 999px; border: 0;
           background: #fafafa; color: #000; cursor: pointer; }
  span { color: #aaa; font-size: .9rem; }
  .problem { color: #ff8a80; }
</style>
</head>
<body>
<h1>Melo private beta</h1>
${body}
</body>
</html>`;
  return new Response(html, {
    status,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'",
      "X-Frame-Options": "DENY",
      "Referrer-Policy": "no-referrer",
      "Cache-Control": "no-store",
    },
  });
}

function escape(text) {
  return String(text).replace(
    /[&<>"']/g,
    (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c],
  );
}

// Admin

async function isAdmin(request, env) {
  const given = bearer(request);
  if (!env.ADMIN_TOKEN || !given) return false;
  // Compare hashes, so the time taken says nothing about the token.
  const [a, b] = await Promise.all([sha256(given), sha256(env.ADMIN_TOKEN)]);
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

async function admin(request, env, path, method) {
  if (!(await isAdmin(request, env))) return json({ error: "not found" }, 404);
  const body = method === "POST" ? await request.json().catch(() => ({})) : {};

  if (path === "/admin/codes" && method === "GET") {
    const { results } = await env.DB.prepare(
      `SELECT code, note, created_at, used_at, system, last_seen, revoked_at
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

function json(value, status = 200, headers = {}) {
  return new Response(JSON.stringify(value), {
    status,
    headers: { "Content-Type": "application/json", ...headers },
  });
}
