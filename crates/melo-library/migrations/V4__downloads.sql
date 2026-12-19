-- Songs saved to play without the network. `id` is the song's Melo id (`ytm:track:<video
-- id>` or `spotify:track:<id>`), the same id Melo for Android and Melo Together use.
-- `state` is 'queued', 'done' or 'failed'. Times are Unix seconds.
CREATE TABLE downloads (
    id          TEXT    PRIMARY KEY,
    video_id    TEXT,
    spotify_uri TEXT,
    title       TEXT    NOT NULL,
    artist      TEXT    NOT NULL,
    album       TEXT,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    art_url     TEXT,
    art         TEXT,
    path        TEXT,
    size_bytes  INTEGER NOT NULL DEFAULT 0,
    lyrics      TEXT,
    gain_db     REAL,
    state       TEXT    NOT NULL DEFAULT 'queued',
    error       TEXT,
    added_at    INTEGER NOT NULL
) WITHOUT ROWID;

CREATE INDEX downloads_video ON downloads (video_id);
