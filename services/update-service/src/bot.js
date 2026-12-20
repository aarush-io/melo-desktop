// What the Melo Discord bot asks of the update service. The bot holds BETA_BOT_TOKEN and
// does everything on Discord's side (roles, messages); this side decides who gets a code.
//
//   POST /bot/claim  {discord_id, name}  a code for that Discord account, an old one again,
//                                        or a place on the waitlist when the beta is full
//   POST /bot/sweep                      lapses bot codes nobody joined with in time, says
//                                        whose tester role to take away, and hands free
//                                        places to the waitlist in order
//   GET  /bot/status                     how full the beta is
//
// A place is taken by every computer that joined and by every bot code that hasn't lapsed
// yet. Codes made with admin.js take a place only once they are used.

import { holdsSecret, json, newCode, now } from "./index.js";

const DAY = 24 * 60 * 60 * 1000;

function limit(env) {
  const n = Number(env.BETA_LIMIT ?? 200);
  return Number.isInteger(n) && n >= 0 ? n : 200;
}

function expiryDays(env) {
  const n = Number(env.CODE_EXPIRY_DAYS ?? 3);
  return n > 0 ? n : 3;
}

const TAKEN = `SELECT COUNT(*) FROM codes WHERE revoked_at IS NULL
  AND (used_at IS NOT NULL OR (discord_id IS NOT NULL AND lapsed_at IS NULL AND expires_at > ?1))`;

export async function bot(request, env, path, method) {
  if (!(await holdsSecret(request, env.BETA_BOT_TOKEN))) return json({ error: "not found" }, 404);
  const body = method === "POST" ? await request.json().catch(() => ({})) : {};
  if (path === "/bot/claim" && method === "POST") return claim(env, body);
  if (path === "/bot/sweep" && method === "POST") return json(await sweep(env));
  if (path === "/bot/status" && method === "GET") return json(await status(env));
  return json({ error: "not found" }, 404);
}

async function claim(env, body) {
  const id = typeof body.discord_id === "string" && /^\d{5,25}$/.test(body.discord_id) ? body.discord_id : null;
  if (!id) return json({ error: "discord_id must be a Discord user id" }, 400);
  const name = typeof body.name === "string" ? body.name.slice(0, 100) : "";
  const at = now();

  const latest = await env.DB.prepare(
    `SELECT code, used_at, revoked_at, expires_at, lapsed_at, system FROM codes
     WHERE discord_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT 1`,
  )
    .bind(id)
    .first();
  if (latest?.revoked_at) return json({ status: "revoked" });
  if (latest?.used_at) return json({ status: "joined", code: latest.code, system: latest.system });
  if (latest && !latest.lapsed_at && latest.expires_at > at) {
    return json({ status: "pending", code: latest.code, expires_at: latest.expires_at });
  }

  // Someone already waiting goes first; a free place only goes to whoever heads the line.
  const head = await env.DB.prepare("SELECT discord_id FROM waitlist ORDER BY joined_at, rowid LIMIT 1").first();
  if (!head || head.discord_id === id) {
    const issued = await issue(env, id, name, at);
    if (issued) return json({ status: "new", ...issued });
  }

  await env.DB.prepare("INSERT OR IGNORE INTO waitlist (discord_id, name, joined_at) VALUES (?1, ?2, ?3)")
    .bind(id, name, at)
    .run();
  return json({ status: "waitlisted", position: await position(env, id), limit: limit(env) });
}

/** A new code for this account if a place is free, taken in one statement so two can't race. */
async function issue(env, id, name, at) {
  const code = newCode();
  const expires = new Date(Date.parse(at) + expiryDays(env) * DAY).toISOString();
  const row = await env.DB.prepare(
    `INSERT INTO codes (code, note, created_at, discord_id, expires_at)
     SELECT ?2, ?3, ?1, ?4, ?5 WHERE (${TAKEN}) < ?6 RETURNING code`,
  )
    .bind(at, code, name, id, expires, limit(env))
    .first();
  if (!row) return null;
  await env.DB.prepare("DELETE FROM waitlist WHERE discord_id = ?1").bind(id).run();
  return { code, expires_at: expires };
}

async function position(env, id) {
  const row = await env.DB.prepare(
    `SELECT COUNT(*) AS n FROM waitlist
     WHERE rowid <= (SELECT rowid FROM waitlist WHERE discord_id = ?1)`,
  )
    .bind(id)
    .first();
  return Number(row?.n ?? 0);
}

async function sweep(env) {
  const at = now();
  const { results: lapsed } = await env.DB.prepare(
    `UPDATE codes SET lapsed_at = ?1
     WHERE discord_id IS NOT NULL AND used_at IS NULL AND revoked_at IS NULL
       AND lapsed_at IS NULL AND expires_at <= ?1
     RETURNING code, discord_id`,
  )
    .bind(at)
    .all();

  // Lapsed or turned-off codes lose the role, unless the same person has a live code since.
  const { results: removeRole } = await env.DB.prepare(
    `UPDATE codes SET role_removed_at = ?1
     WHERE discord_id IS NOT NULL AND role_removed_at IS NULL
       AND (lapsed_at IS NOT NULL OR revoked_at IS NOT NULL)
       AND NOT EXISTS (
         SELECT 1 FROM codes AS live WHERE live.discord_id = codes.discord_id
           AND live.revoked_at IS NULL
           AND (live.used_at IS NOT NULL OR (live.lapsed_at IS NULL AND live.expires_at > ?1)))
     RETURNING code, discord_id, revoked_at IS NOT NULL AS revoked`,
  )
    .bind(at)
    .all();

  const promoted = [];
  for (;;) {
    const next = await env.DB.prepare(
      "SELECT discord_id, name FROM waitlist ORDER BY joined_at, rowid LIMIT 1",
    ).first();
    if (!next) break;
    const issued = await issue(env, next.discord_id, next.name, at);
    if (!issued) break;
    promoted.push({ discord_id: next.discord_id, name: next.name, ...issued });
  }

  return {
    lapsed,
    remove_role: [...new Map(removeRole.map((r) => [r.discord_id, { ...r, revoked: Boolean(r.revoked) }])).values()],
    promoted,
  };
}

export async function status(env) {
  const at = now();
  const [taken, waiting] = await Promise.all([
    env.DB.prepare(`${TAKEN.replace("COUNT(*)", "COUNT(*) AS n")}`).bind(at).first(),
    env.DB.prepare("SELECT COUNT(*) AS n FROM waitlist").first(),
  ]);
  return { taken: Number(taken?.n ?? 0), limit: limit(env), waiting: Number(waiting?.n ?? 0) };
}
