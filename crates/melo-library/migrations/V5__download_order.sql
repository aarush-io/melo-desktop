-- Where each song stood in what was downloaded together (an album or a playlist), so saved
-- songs list in that order rather than by id.
ALTER TABLE downloads ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
