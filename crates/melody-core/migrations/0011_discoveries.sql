-- A copy of the signed-in user's discoveries, which the backend holds. They are
-- not tracks: nothing here refers to the library or to a source.
CREATE TABLE discoveries (
    id            TEXT PRIMARY KEY,
    user_id       TEXT NOT NULL,
    title         TEXT NOT NULL,
    artist        TEXT NOT NULL,
    album         TEXT,
    genre         TEXT,
    reference_url TEXT,
    note          TEXT,
    video_id      TEXT,
    status        TEXT NOT NULL CHECK (status IN ('to_listen', 'added', 'dismissed')),
    favorite      INTEGER NOT NULL,
    added_via     TEXT NOT NULL CHECK (added_via IN ('user', 'import', 'assistant')),
    track_key     TEXT,
    created_at    INTEGER NOT NULL
);

CREATE INDEX idx_discoveries_key ON discoveries (user_id, track_key);

-- What the backend has not been told yet: the changed fields by their backend
-- names, one row per discovery. version tells a change made while the row was
-- being sent from the one that was sent.
CREATE TABLE discovery_changes (
    discovery_id TEXT PRIMARY KEY,
    user_id      TEXT NOT NULL,
    is_new       INTEGER NOT NULL,
    fields_json  TEXT NOT NULL,
    version      INTEGER NOT NULL
);

-- newest is the latest updated_at seen, as the backend writes it.
CREATE TABLE discovery_sync (
    user_id   TEXT PRIMARY KEY,
    newest    TEXT,
    pulled_at INTEGER NOT NULL
);
