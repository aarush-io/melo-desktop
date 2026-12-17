-- Local music library: the folders the user added, the files found in them, and albums
-- grouped from their tags.

CREATE TABLE folders (
    id       INTEGER PRIMARY KEY,
    path     TEXT    NOT NULL UNIQUE,
    added_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

CREATE TABLE albums (
    id     INTEGER PRIMARY KEY,
    title  TEXT    NOT NULL,
    -- Album artist when tagged, else the track artist.
    artist TEXT    NOT NULL,
    year   INTEGER,
    -- File name in the art cache.
    art    TEXT,
    UNIQUE (title, artist)
) STRICT;

CREATE TABLE tracks (
    id            INTEGER PRIMARY KEY,
    folder_id     INTEGER NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
    path          TEXT    NOT NULL UNIQUE,
    -- Size and modification time tell a rescan which files changed.
    size          INTEGER NOT NULL,
    mtime         INTEGER NOT NULL,
    title         TEXT    NOT NULL,
    artist        TEXT    NOT NULL,
    album_id      INTEGER REFERENCES albums (id) ON DELETE SET NULL,
    album_artist  TEXT,
    track_no      INTEGER,
    disc_no       INTEGER,
    year          INTEGER,
    duration_ms   INTEGER NOT NULL,
    art           TEXT,
    -- From ReplayGain tags, in dB and linear peak.
    rg_track_gain REAL,
    rg_track_peak REAL,
    -- Measured by Melo when there are no ReplayGain tags.
    loudness_lufs REAL,
    peak          REAL,
    added_at      INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

CREATE INDEX tracks_by_album ON tracks (album_id, disc_no, track_no);
CREATE INDEX tracks_by_folder ON tracks (folder_id);
