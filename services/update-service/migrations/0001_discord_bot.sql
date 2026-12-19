-- Run once on a database made before the Discord bot:
--   npx wrangler d1 execute melo-updates --remote --file migrations/0001_discord_bot.sql
ALTER TABLE codes ADD COLUMN discord_id TEXT;
ALTER TABLE codes ADD COLUMN expires_at TEXT;
ALTER TABLE codes ADD COLUMN lapsed_at TEXT;
ALTER TABLE codes ADD COLUMN role_removed_at TEXT;
CREATE INDEX IF NOT EXISTS codes_discord ON codes (discord_id);
CREATE TABLE IF NOT EXISTS waitlist (
  discord_id TEXT PRIMARY KEY,
  name TEXT NOT NULL DEFAULT '',
  joined_at TEXT NOT NULL
);
