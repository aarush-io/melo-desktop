-- The queue as it was last heard, so Melo opens where it was closed. One row at most. The
-- songs and the place in them are apart, so the place can be saved often and cheaply.
CREATE TABLE queue_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    tracks TEXT NOT NULL,
    original TEXT NOT NULL,
    shuffle INTEGER NOT NULL,
    place INTEGER,
    position_ms INTEGER NOT NULL
);

-- How long each song was really heard. NULL for plays from before this was kept.
ALTER TABLE plays ADD COLUMN heard_ms INTEGER;
