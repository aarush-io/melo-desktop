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
  revoked_at TEXT
);
