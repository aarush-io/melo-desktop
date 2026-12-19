#!/usr/bin/env node
// Makes and manages Melo beta codes from your own computer. Needs Node.js 18 or newer and
// nothing else.
//
//   MELO_UPDATES_URL   the update service, such as https://melo-updates.you.workers.dev
//   MELO_ADMIN_TOKEN   the ADMIN_TOKEN secret you gave the service
//
//   node admin.js make 20                   make 20 codes
//   node admin.js make 1 --note "sam#1234"  make one code and note who it's for
//   node admin.js list                      every code, who it's for, and whether it's used
//   node admin.js list --unused             only codes nobody has used yet
//   node admin.js note MELO-XXXX-XXXX-XXXX "sam#1234"
//   node admin.js revoke MELO-XXXX-XXXX-XXXX
//                                           turn a code off: it can't join, and the computer
//                                           that used it stops getting betas

const base = (process.env.MELO_UPDATES_URL ?? "").replace(/\/+$/, "");
const token = process.env.MELO_ADMIN_TOKEN ?? "";

const [command, ...args] = process.argv.slice(2);

function usage() {
  console.log(`Usage:
  node admin.js make <count> [--note "who it's for"]
  node admin.js list [--unused]
  node admin.js note <code> "who it's for"
  node admin.js revoke <code>

Set MELO_UPDATES_URL and MELO_ADMIN_TOKEN first.`);
  process.exit(1);
}

function option(name) {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
}

async function call(method, path, body) {
  const res = await fetch(`${base}${path}`, {
    method,
    headers: {
      Authorization: `Bearer ${token}`,
      ...(body ? { "Content-Type": "application/json" } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  const reply = await res.json().catch(() => ({}));
  if (!res.ok) {
    const why = res.status === 404 && !reply.error ? "not found" : reply.error;
    console.error(`The update service said no (${res.status}): ${why ?? "no reason given"}.`);
    if (res.status === 404 && path.startsWith("/admin/codes")) {
      console.error("Check MELO_UPDATES_URL and MELO_ADMIN_TOKEN.");
    }
    process.exit(1);
  }
  return reply;
}

function day(iso) {
  return iso ? iso.slice(0, 16).replace("T", " ") : "";
}

// http only for a copy of the service running on this computer (npx wrangler dev).
const local = /^http:\/\/(localhost|127\.0\.0\.1)(:\d+)?$/.test(base);
if (!command || !(base.startsWith("https://") || local) || !token) usage();

switch (command) {
  case "make": {
    const count = Number(args[0]);
    if (!Number.isInteger(count) || count < 1) usage();
    const { codes } = await call("POST", "/admin/codes", { count, note: option("--note") ?? "" });
    for (const code of codes) console.log(code);
    break;
  }
  case "list": {
    const { codes } = await call("GET", "/admin/codes");
    const expired = (c) => !c.used_at && (c.lapsed_at || (c.expires_at && c.expires_at <= new Date().toISOString()));
    const state = (c) => (c.revoked_at ? "turned off" : c.used_at ? "used" : expired(c) ? "expired" : "unused");
    const shown = args.includes("--unused") ? codes.filter((c) => state(c) === "unused") : codes;
    const rows = shown.map((c) => [
      c.code,
      state(c),
      c.note,
      c.system ?? "",
      day(c.last_seen),
    ]);
    const head = ["Code", "State", "For", "Computer", "Last looked for a beta (UTC)"];
    const widths = head.map((h, i) => Math.max(h.length, ...rows.map((r) => String(r[i]).length)));
    const line = (r) => r.map((cell, i) => String(cell).padEnd(widths[i])).join("  ").trimEnd();
    console.log(line(head));
    for (const r of rows) console.log(line(r));
    const used = codes.filter((c) => c.used_at && !c.revoked_at).length;
    console.log(`\n${codes.length} codes, ${used} in use.`);
    break;
  }
  case "note": {
    if (!args[0] || args[1] === undefined) usage();
    await call("POST", "/admin/note", { code: args[0], note: args[1] });
    console.log(`Noted ${args[0]}.`);
    break;
  }
  case "revoke": {
    if (!args[0]) usage();
    await call("POST", "/admin/revoke", { code: args[0] });
    console.log(`Turned off ${args[0]}.`);
    break;
  }
  default:
    usage();
}
