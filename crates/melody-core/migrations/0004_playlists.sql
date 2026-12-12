-- entry_count and duration_ms are kept in step with the entries, so listing
-- every playlist reads one row each. Most Played is computed from the play
-- history and has no row.
CREATE TABLE playlists (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN ('user', 'favorites')),
    name        TEXT NOT NULL,
    description TEXT,
    entry_count INTEGER NOT NULL DEFAULT 0,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

CREATE UNIQUE INDEX idx_playlists_favorites ON playlists (kind) WHERE kind = 'favorites';

-- ref_json says what the entry is and where to find it; snapshot_json keeps it
-- displayable when that can no longer be found. position is fractional, so a
-- move writes one row.
CREATE TABLE playlist_entries (
    id            TEXT PRIMARY KEY,
    playlist_id   TEXT NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
    ref_json      TEXT NOT NULL,
    track_key     TEXT NOT NULL,
    mbid          TEXT,
    position      REAL NOT NULL,
    origin        TEXT NOT NULL CHECK (origin IN ('library', 'catalog', 'preset')),
    added_by      TEXT NOT NULL CHECK (added_by IN ('user', 'autofill')),
    added_at      INTEGER NOT NULL,
    duration_ms   INTEGER,
    snapshot_json TEXT NOT NULL
);

CREATE INDEX idx_playlist_entries_order ON playlist_entries (playlist_id, position);

CREATE TABLE lyrics_cache (
    track_key  TEXT NOT NULL,
    duration_s INTEGER NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('synced', 'static', 'none')),
    body       TEXT,
    source     TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (track_key, duration_s)
);

INSERT INTO playlists (id, kind, name, created_at, updated_at)
VALUES ('favorites', 'favorites', 'Favorites',
        CAST(strftime('%s', 'now') AS INTEGER) * 1000,
        CAST(strftime('%s', 'now') AS INTEGER) * 1000);
