-- Settings are stored one row per top-level field, with the value as JSON.
-- Rows for fields this build does not know about are kept untouched, so a
-- newer build's settings survive a downgrade.
CREATE TABLE settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value      TEXT NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
