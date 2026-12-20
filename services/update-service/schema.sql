-- One row per beta code. A code is used once: the computer that uses it gets a device
-- token, and only the token's SHA-256 hash is kept here.
CREATE TABLE IF NOT EXISTS codes (
  code TEXT PRIMARY KEY,
  -- Who the code was given to, such as their Discord name. Only Aarush sees it.
  note TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL,
  used_at TEXT,
  token_hash TEXT UNIQUE,
  -- The kind of computer that used it, such as "windows x86_64".
  system TEXT,
  -- When that computer last looked for a beta.
  last_seen TEXT,
  revoked_at TEXT,
  -- Codes the Discord bot hands out: who asked, and when the code lapses if it isn't used
  -- to join by then. Codes made with admin.js have neither and never lapse.
  discord_id TEXT,
  expires_at TEXT,
  -- When a bot code lapsed unused, and when the bot was told to take the tester role away.
  lapsed_at TEXT,
  role_removed_at TEXT
);

CREATE INDEX IF NOT EXISTS codes_discord ON codes (discord_id);

-- People who asked the bot for a code while all the beta's places were taken.
CREATE TABLE IF NOT EXISTS waitlist (
  discord_id TEXT PRIMARY KEY,
  name TEXT NOT NULL DEFAULT '',
  joined_at TEXT NOT NULL
);

-- Each installer downloaded from the download page, so the admin page can tell downloads
-- from joins.
CREATE TABLE IF NOT EXISTS downloads (
  at TEXT NOT NULL,
  code TEXT NOT NULL,
  os TEXT NOT NULL,
  file TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS downloads_code ON downloads (code);
