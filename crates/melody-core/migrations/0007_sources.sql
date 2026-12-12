-- Catalog and preset sources (SDS §6.3). Credentials are in the credential
-- store, never here.
CREATE TABLE sources (
    id                TEXT PRIMARY KEY,
    kind              TEXT NOT NULL
                      CHECK (kind IN ('manifest', 'subsonic', 'jamendo', 'internet_archive')),
    name              TEXT NOT NULL,
    url               TEXT NOT NULL,
    is_preset         INTEGER NOT NULL DEFAULT 0,
    enabled           INTEGER NOT NULL DEFAULT 1,
    config_json       TEXT NOT NULL DEFAULT '{}',
    status            TEXT NOT NULL DEFAULT 'online'
                      CHECK (status IN ('online', 'unreachable', 'auth_failed', 'invalid')),
    -- Why the status is not online, or what a refresh had to leave out.
    message           TEXT,
    sync_token        TEXT,
    last_refreshed_at INTEGER
);

ALTER TABLE tracks ADD COLUMN source_id TEXT REFERENCES sources (id) ON DELETE CASCADE;
ALTER TABLE tracks ADD COLUMN item_id TEXT;

CREATE INDEX idx_tracks_source_id ON tracks (source_id);

CREATE TABLE source_tracks (
    track_id       TEXT PRIMARY KEY REFERENCES tracks (id) ON DELETE CASCADE,
    source_id      TEXT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    item_id        TEXT NOT NULL,
    first_seen_at  INTEGER NOT NULL,
    last_seen_at   INTEGER NOT NULL,
    -- The source no longer lists it; it is kept for its cached copy.
    missing        INTEGER NOT NULL DEFAULT 0,
    stream_url     TEXT NOT NULL,
    artwork_url    TEXT,
    lyrics_url     TEXT,
    extension      TEXT,
    UNIQUE (source_id, item_id)
);

-- One row per cached or pinned track. It outlives the track and the source, so
-- a copy stays until the user removes it.
CREATE TABLE offline_cache (
    ref_key        TEXT PRIMARY KEY,
    source_id      TEXT NOT NULL,
    -- Where the file is, or will be.
    path           TEXT NOT NULL,
    size           INTEGER NOT NULL DEFAULT 0,
    pinned         INTEGER NOT NULL DEFAULT 0,
    complete       INTEGER NOT NULL DEFAULT 0,
    last_played_at INTEGER NOT NULL DEFAULT 0
);

-- What the user marked "Available offline". The tracks these stand for are the
-- pinned ones, so a playlist's new entries follow it.
CREATE TABLE offline_pins (
    kind TEXT NOT NULL CHECK (kind IN ('track', 'album', 'playlist')),
    id   TEXT NOT NULL,
    PRIMARY KEY (kind, id)
);

-- Whether the tier that applies now may use catalog sources. The accounts
-- service writes it, so every query answers the same way.
CREATE TABLE source_access (
    id       INTEGER PRIMARY KEY CHECK (id = 1),
    unlocked INTEGER NOT NULL
);

INSERT INTO source_access (id, unlocked) VALUES (1, 0);
