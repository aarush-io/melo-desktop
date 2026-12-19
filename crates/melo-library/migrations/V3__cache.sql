-- Things fetched from the web and kept so they need not be fetched again: lyrics, cover
-- colours and Spotify-to-YouTube matches. `value` is JSON; `stored_at` is in Unix seconds.
CREATE TABLE cache (
    kind      TEXT    NOT NULL,
    key       TEXT    NOT NULL,
    value     TEXT    NOT NULL,
    stored_at INTEGER NOT NULL,
    PRIMARY KEY (kind, key)
) WITHOUT ROWID;
