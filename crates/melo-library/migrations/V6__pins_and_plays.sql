-- Pins: the playlists, albums, artists and mixes the listener keeps at hand in the sidebar
-- and at the front of Home's Speed Dial, in their own order. `item` is what the UI needs to
-- show and open one, as JSON, so new kinds of item need no schema change.
CREATE TABLE pins (
    key TEXT PRIMARY KEY,
    position INTEGER NOT NULL,
    item TEXT NOT NULL,
    pinned_at INTEGER NOT NULL
);

-- Every song started, newest last, for Recents, History and the most played artists.
-- `key` names the song across sources (a YouTube video, a Spotify URI, a file).
CREATE TABLE plays (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    key TEXT NOT NULL,
    item TEXT NOT NULL,
    played_at INTEGER NOT NULL
);
CREATE INDEX plays_by_key ON plays (key);
