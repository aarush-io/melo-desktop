-- Adds download counting for the admin page. Run once on the existing database:
--   npx wrangler d1 execute melo-updates --remote --file migrations/0002_downloads.sql
CREATE TABLE IF NOT EXISTS downloads (
  at TEXT NOT NULL,
  code TEXT NOT NULL,
  os TEXT NOT NULL,
  file TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS downloads_code ON downloads (code);
