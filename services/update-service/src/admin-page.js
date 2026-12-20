// Aarush's beta dashboard at /admin: how many people claimed a code, downloaded, joined and
// are still using the beta, and who they are. Signing in takes ADMIN_TOKEN once; the page
// then keeps a signed cookie for a week, scoped to /admin, so the token isn't stored in
// the browser.
//
//   GET  /admin               the dashboard, or the sign-in form
//   POST /admin/page/login    ADMIN_TOKEN in, the cookie out
//   POST /admin/page/logout   forgets the cookie
//   POST /admin/page/revoke   turns a code off

import { FAVICON, STYLE, escape, normalizeCode, now, sha256 } from "./index.js";
import { status } from "./bot.js";

const COOKIE = "melo_admin";
const SESSION_DAYS = 7;
const DAY = 86_400_000;
const TIME_ZONE = "Asia/Kolkata";
const MAX_ROWS = 500;

export async function adminPage(request, env, path, method) {
  if (path === "/admin/page/login" && method === "POST") return login(request, env);
  if (path === "/admin/page/logout" && method === "POST") return signedOut();

  const signedIn = await hasSession(request, env);
  if (path === "/admin" && method === "GET") {
    return signedIn ? shell(await dashboard(env)) : shell(loginForm(), 200);
  }
  if (path === "/admin/page/revoke" && method === "POST") {
    if (!signedIn || !sameOrigin(request)) return shell(loginForm(), 403);
    const data = await request.formData().catch(() => null);
    const code = normalizeCode(data?.get("code")?.toString());
    if (code) {
      await env.DB.prepare("UPDATE codes SET revoked_at = COALESCE(revoked_at, ?1) WHERE code = ?2")
        .bind(now(), code)
        .run();
    }
    return back();
  }
  return shell(loginForm(), 404);
}

// Signing in

async function login(request, env) {
  if (!sameOrigin(request)) return shell(loginForm("Sign in from this page."), 403);
  const data = await request.formData().catch(() => null);
  const given = data?.get("token")?.toString() ?? "";
  if (!env.ADMIN_TOKEN || !(await same(given, env.ADMIN_TOKEN))) {
    return shell(loginForm("That isn't the admin token."), 403);
  }
  const expires = Date.now() + SESSION_DAYS * DAY;
  const value = `${expires}.${await sign(env.ADMIN_TOKEN, expires)}`;
  return back(
    `${COOKIE}=${value}; Path=/admin; Max-Age=${SESSION_DAYS * 86_400}; HttpOnly; Secure; SameSite=Strict`,
  );
}

function signedOut() {
  return back(`${COOKIE}=; Path=/admin; Max-Age=0; HttpOnly; Secure; SameSite=Strict`);
}

export async function hasSession(request, env) {
  if (!env.ADMIN_TOKEN) return false;
  const cookie = (request.headers.get("Cookie") ?? "")
    .split(";")
    .map((c) => c.trim())
    .find((c) => c.startsWith(`${COOKIE}=`));
  const [expires, signature] = (cookie?.slice(COOKIE.length + 1) ?? "").split(".");
  if (!expires || !signature || !(Number(expires) > Date.now())) return false;
  return same(signature, await sign(env.ADMIN_TOKEN, expires));
}

export async function sign(secret, expires) {
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"],
  );
  const mac = await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(`melo-admin:${expires}`));
  return [...new Uint8Array(mac)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** Compares hashes, so the time taken says nothing about either value. */
async function same(a, b) {
  const [x, y] = await Promise.all([sha256(a), sha256(b)]);
  let diff = 0;
  for (let i = 0; i < x.length; i++) diff |= x.charCodeAt(i) ^ y.charCodeAt(i);
  return diff === 0;
}

/**
 * A form post must come from this page, not from another site. Browsers say so in
 * Sec-Fetch-Site; older ones send Origin, which is "null" under a no-referrer policy, so
 * these pages use same-origin instead.
 */
function sameOrigin(request) {
  const site = request.headers.get("Sec-Fetch-Site");
  if (site) return site === "same-origin" || site === "none";
  const origin = request.headers.get("Origin");
  return !origin || origin === new URL(request.url).origin;
}

function back(cookie) {
  const headers = { Location: "/admin", "Cache-Control": "no-store" };
  if (cookie) headers["Set-Cookie"] = cookie;
  return new Response(null, { status: 303, headers });
}

function loginForm(problem = "") {
  return `
    <p class="pill">Admin</p>
    <h1>Melo beta dashboard</h1>
    <div class="card">
      ${problem ? `<p class="problem" role="alert">${escape(problem)}</p>` : ""}
      <form method="post" action="/admin/page/login" class="code">
        <input name="token" type="password" placeholder="Admin token" aria-label="Admin token"
               autocomplete="current-password" required>
        <button type="submit">Sign in</button>
      </form>
      <p class="small">The ADMIN_TOKEN you set on the update service. This browser stays
      signed in for ${SESSION_DAYS} days.</p>
    </div>`;
}

// The dashboard

async function dashboard(env) {
  const at = now();
  const day = new Date(Date.now() - DAY).toISOString();
  const week = new Date(Date.now() - 7 * DAY).toISOString();
  const fortnight = new Date(Date.now() - 13 * DAY).toISOString().slice(0, 10);

  const [counts, places, downloads, systems, joinsByDay, testers, waitlist] = await Promise.all([
    env.DB.prepare(
      `SELECT
         SUM(discord_id IS NOT NULL AND discord_id NOT LIKE 'reserved:%') AS claimed,
         SUM(used_at IS NOT NULL) AS joined,
         SUM(used_at IS NOT NULL AND revoked_at IS NULL AND last_seen > ?2) AS active_day,
         SUM(used_at IS NOT NULL AND revoked_at IS NULL AND last_seen > ?3) AS active_week,
         SUM(used_at IS NULL AND revoked_at IS NULL AND lapsed_at IS NULL AND expires_at > ?1) AS pending,
         SUM(used_at IS NULL AND (lapsed_at IS NOT NULL OR expires_at <= ?1)) AS expired,
         SUM(discord_id IS NULL AND used_at IS NULL AND revoked_at IS NULL) AS spare,
         SUM(revoked_at IS NOT NULL) AS revoked
       FROM codes`,
    )
      .bind(at, day, week)
      .first(),
    status(env),
    env.DB.prepare(
      `SELECT COUNT(*) AS files, COUNT(DISTINCT d.code) AS people,
              COUNT(DISTINCT CASE WHEN c.used_at IS NULL THEN d.code END) AS not_joined
       FROM downloads d LEFT JOIN codes c ON c.code = d.code`,
    ).first(),
    env.DB.prepare(
      `SELECT system, COUNT(*) AS n, SUM(last_seen > ?1) AS active
       FROM codes WHERE used_at IS NOT NULL AND revoked_at IS NULL GROUP BY system`,
    )
      .bind(week)
      .all(),
    env.DB.prepare(
      `SELECT substr(used_at, 1, 10) AS day, COUNT(*) AS n FROM codes
       WHERE used_at >= ?1 GROUP BY day`,
    )
      .bind(fortnight)
      .all(),
    env.DB.prepare(
      `SELECT c.code, c.note, c.discord_id, c.created_at, c.used_at, c.system, c.last_seen,
              c.revoked_at, c.expires_at, c.lapsed_at,
              (SELECT COUNT(*) FROM downloads d WHERE d.code = c.code) AS downloads
       FROM codes c
       WHERE c.discord_id IS NOT NULL OR c.used_at IS NOT NULL OR c.revoked_at IS NOT NULL
          OR EXISTS (SELECT 1 FROM downloads d WHERE d.code = c.code)
       ORDER BY COALESCE(c.used_at, c.created_at) DESC
       LIMIT ${MAX_ROWS}`,
    ).all(),
    env.DB.prepare("SELECT discord_id, name, joined_at FROM waitlist ORDER BY joined_at, rowid").all(),
  ]);

  const n = (v) => Number(v ?? 0);
  const tiles = [
    ["Places taken", `${places.taken} / ${places.limit}`, `${Math.max(places.limit - places.taken, 0)} free`],
    ["Codes claimed", n(counts.claimed), "through the Discord bot"],
    ["Downloaded", n(downloads.people), `${n(downloads.files)} installers in all`],
    ["Joined", n(counts.joined), "entered their code in Melo"],
    ["Active today", n(counts.active_day), "Melo checked in, last 24 hours"],
    ["Active this week", n(counts.active_week), "last 7 days"],
    ["Waiting to join", n(counts.pending), `${n(downloads.not_joined)} downloaded but haven't joined`],
    ["Expired", n(counts.expired), "codes not used in time"],
    ["Waitlist", places.waiting, "waiting for a place"],
  ];

  return `
    <div class="head">
      <div>
        <p class="pill">Admin</p>
        <h1>Melo beta dashboard</h1>
        <p>As of ${escape(when(at))} India time.</p>
      </div>
      <form method="post" action="/admin/page/logout"><button class="chip" type="submit">Sign out</button></form>
    </div>
    <div class="tiles">
      ${tiles
        .map(
          ([label, value, hint]) => `
        <div class="tile"><p class="label">${escape(label)}</p><p class="value">${escape(value)}</p>
        <p class="hint">${escape(hint)}</p></div>`,
        )
        .join("")}
    </div>
    <div class="row">
      <div class="card">
        <h2>Joined by system</h2>
        ${systemTable(systems.results)}
      </div>
      <div class="card">
        <h2>Joins, last 14 days</h2>
        ${joinChart(joinsByDay.results)}
      </div>
    </div>
    <div class="card">
      <h2>Testers</h2>
      <p class="small">Everyone who claimed, downloaded with or joined with a code, newest first.
      ${n(counts.spare)} codes made by hand are still unused and not shown.
      ${n(counts.revoked)} turned off.</p>
      ${testerTable(testers.results, at)}
    </div>
    <div class="card">
      <h2>Waitlist</h2>
      ${waitlistTable(waitlist.results)}
    </div>`;
}

function systemTable(rows) {
  if (!rows.length) return `<p class="small">Nobody has joined yet.</p>`;
  const groups = new Map();
  for (const r of rows) {
    const os = osName(r.system);
    const g = groups.get(os) ?? { n: 0, active: 0 };
    g.n += Number(r.n);
    g.active += Number(r.active ?? 0);
    groups.set(os, g);
  }
  return `<table><thead><tr><th>System</th><th>Joined</th><th>Active this week</th></tr></thead><tbody>
    ${[...groups]
      .sort((a, b) => b[1].n - a[1].n)
      .map(([os, g]) => `<tr><td>${escape(os)}</td><td>${g.n}</td><td>${g.active}</td></tr>`)
      .join("")}
  </tbody></table>`;
}

function joinChart(rows) {
  const counts = new Map(rows.map((r) => [r.day, Number(r.n)]));
  const days = Array.from({ length: 14 }, (_, i) =>
    new Date(Date.now() - (13 - i) * DAY).toISOString().slice(0, 10),
  );
  const most = Math.max(1, ...days.map((d) => counts.get(d) ?? 0));
  return `<div class="chart" role="img" aria-label="Joins per day for the last 14 days">
    ${days
      .map((d) => {
        const v = counts.get(d) ?? 0;
        const label = new Date(`${d}T12:00:00Z`).toLocaleDateString("en-GB", { day: "numeric", month: "short", timeZone: "UTC" });
        return `<div class="bar" title="${escape(label)}: ${v}"><span class="n">${v || ""}</span>
          <span class="fill" style="height:${Math.round((v / most) * 100)}%"></span>
          <span class="d">${escape(label.split(" ")[0])}</span></div>`;
      })
      .join("")}
  </div>`;
}

function testerTable(rows, at) {
  if (!rows.length) return `<p class="small">No testers yet.</p>`;
  return `<div class="scroll"><table><thead><tr>
      <th>Name</th><th>Code</th><th>State</th><th>System</th><th>Claimed</th><th>Joined</th>
      <th>Last seen</th><th>Downloads</th><th></th></tr></thead><tbody>
    ${rows
      .map((r) => {
        const [state, tone] = stateOf(r, at);
        const reserved = r.discord_id?.startsWith("reserved:");
        const who = r.note || (reserved ? "Handed out by hand" : "");
        return `<tr>
          <td>${escape(who || "—")}${r.discord_id && !reserved ? `<br><span class="sub">${escape(r.discord_id)}</span>` : ""}</td>
          <td class="mono">${escape(r.code)}</td>
          <td><span class="state ${tone}">${escape(state)}</span></td>
          <td>${escape(r.system ? osName(r.system) : "—")}</td>
          <td>${escape(when(r.created_at))}</td>
          <td>${escape(r.used_at ? when(r.used_at) : "—")}</td>
          <td>${escape(r.last_seen ? ago(r.last_seen, at) : "—")}</td>
          <td>${Number(r.downloads)}</td>
          <td>${
            r.revoked_at
              ? ""
              : `<form method="post" action="/admin/page/revoke">
                   <input type="hidden" name="code" value="${escape(r.code)}">
                   <button class="chip danger" type="submit" title="Turn this code off">Turn off</button></form>`
          }</td>
        </tr>`;
      })
      .join("")}
  </tbody></table></div>`;
}

function waitlistTable(rows) {
  if (!rows.length) return `<p class="small">Nobody is waiting.</p>`;
  return `<table><thead><tr><th>#</th><th>Name</th><th>Discord id</th><th>Since</th></tr></thead><tbody>
    ${rows
      .map(
        (r, i) => `<tr><td>${i + 1}</td><td>${escape(r.name || "—")}</td>
        <td class="mono">${escape(r.discord_id)}</td><td>${escape(when(r.joined_at))}</td></tr>`,
      )
      .join("")}
  </tbody></table>`;
}

function stateOf(r, at) {
  if (r.revoked_at) return ["Turned off", "off"];
  if (r.used_at) return ["Joined", "ok"];
  if (r.lapsed_at || (r.expires_at && r.expires_at <= at)) return ["Expired", "off"];
  if (r.expires_at) return [`Not joined, ${left(r.expires_at, at)} left`, "wait"];
  return ["Not joined", "wait"];
}

function osName(system) {
  const s = String(system ?? "").toLowerCase();
  if (s.startsWith("windows")) return "Windows";
  if (s.startsWith("mac") || s.startsWith("darwin")) return "macOS";
  if (s.startsWith("linux")) return "Linux";
  return system || "Unknown";
}

function when(iso) {
  return new Date(iso).toLocaleString("en-GB", {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
    timeZone: TIME_ZONE,
  });
}

function ago(iso, at) {
  const minutes = Math.max(0, Math.round((Date.parse(at) - Date.parse(iso)) / 60_000));
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 48 * 60) return `${Math.round(minutes / 60)} h ago`;
  return `${Math.round(minutes / 1440)} days ago`;
}

function left(iso, at) {
  const hours = Math.max(0, Math.round((Date.parse(iso) - Date.parse(at)) / 3_600_000));
  return hours < 48 ? `${hours} h` : `${Math.round(hours / 24)} days`;
}

const ADMIN_STYLE = `
  main.admin { max-width: 72rem; }
  .head { display: flex; justify-content: space-between; align-items: flex-start; gap: 1rem; }
  .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(12.5rem, 1fr)); gap: 12px; margin-top: 1rem; }
  .tile { padding: 1rem 1.1rem; border-radius: 14px; border: 1px solid #2c2c2e; background: rgb(20 20 22 / 82%); }
  .tile p { margin: 0; }
  .tile .label { font-size: 13px; color: #a4a4aa; }
  .tile .value { font-size: 28px; font-weight: 650; color: #fafafa; letter-spacing: -.02em; margin: .15rem 0; }
  .tile .hint { font-size: 12px; color: #86868c; }
  .row { display: grid; grid-template-columns: repeat(auto-fit, minmax(20rem, 1fr)); gap: 12px; }
  .row .card { margin-top: 12px; }
  .scroll { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; margin-top: .6rem; }
  th { text-align: left; font-weight: 600; color: #a4a4aa; padding: 8px 10px; border-bottom: 1px solid #2c2c2e; white-space: nowrap; }
  td { padding: 8px 10px; border-bottom: 1px solid #1f1f21; color: #d4d4d8; vertical-align: top; white-space: nowrap; }
  .mono { font-family: "JetBrains Mono", "Cascadia Code", Consolas, ui-monospace, monospace; font-size: 12px; }
  .sub { color: #6f6f75; font-size: 11px; }
  .state { padding: 2px 8px; border-radius: 999px; font-size: 12px; }
  .state.ok { color: #8fe3bc; background: rgb(143 227 188 / 10%); }
  .state.wait { color: #f5c26b; background: rgb(245 165 36 / 10%); }
  .state.off { color: #a4a4aa; background: #1e1e20; }
  button.chip.danger:hover { color: #ff8a80; }
  .chart { display: flex; align-items: flex-end; gap: 6px; height: 9rem; margin-top: .8rem; }
  .bar { flex: 1; height: 100%; display: flex; flex-direction: column; justify-content: flex-end; align-items: center; gap: 4px; }
  .bar .fill { width: 100%; min-height: 2px; border-radius: 4px 4px 0 0; background: #8fe3bc; }
  .bar .n { font-size: 11px; color: #d4d4d8; }
  .bar .d { font-size: 11px; color: #6f6f75; }
`;

function shell(body, status = 200) {
  const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<meta name="theme-color" content="#0d0d0f">
<title>Melo beta dashboard</title>
<link rel="icon" href="${FAVICON}">
<style>${STYLE}${ADMIN_STYLE}</style>
</head>
<body>
<main class="admin">
${body}
</main>
</body>
</html>`;
  return new Response(html, {
    status,
    headers: {
      "Content-Type": "text/html; charset=utf-8",
      "Content-Security-Policy": "default-src 'none'; style-src 'unsafe-inline'; img-src data:; form-action 'self'; frame-ancestors 'none'",
      "X-Frame-Options": "DENY",
      "Referrer-Policy": "same-origin",
      "Cache-Control": "no-store",
    },
  });
}
