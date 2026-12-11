CREATE TABLE scan_folders (
    id           TEXT PRIMARY KEY,
    folder_ref   TEXT NOT NULL UNIQUE,
    display_name TEXT NOT NULL,
    added_at     INTEGER NOT NULL,
    reachable    INTEGER NOT NULL DEFAULT 1,
    last_scan_at INTEGER
);

CREATE TABLE files (
    id         TEXT PRIMARY KEY,
    folder_id  TEXT NOT NULL REFERENCES scan_folders (id) ON DELETE CASCADE,
    rel_path   TEXT NOT NULL,
    size       INTEGER NOT NULL,
    mtime      INTEGER NOT NULL,
    status     TEXT NOT NULL DEFAULT 'present'
               CHECK (status IN ('present', 'removed', 'unavailable')),
    indexed_at INTEGER NOT NULL
);

CREATE TABLE artwork (
    id             TEXT PRIMARY KEY,
    w64_path       TEXT NOT NULL,
    w300_path      TEXT NOT NULL,
    w640_path      TEXT NOT NULL,
    dominant_color TEXT
);

CREATE TABLE sources (
    id                TEXT PRIMARY KEY,
    kind              TEXT NOT NULL
                      CHECK (kind IN ('manifest', 'subsonic', 'jamendo', 'internet_archive')),
    name              TEXT NOT NULL,
    url               TEXT NOT NULL,
    is_preset         INTEGER NOT NULL DEFAULT 0,
    enabled           INTEGER NOT NULL DEFAULT 1,
    config_json       TEXT NOT NULL DEFAULT '{}',
    status            TEXT NOT NULL DEFAULT 'online',
    sync_token        TEXT,
    last_refreshed_at INTEGER
);

-- pk is the stable rowid the external-content FTS index refers to.
CREATE TABLE tracks (
    pk              INTEGER PRIMARY KEY,
    id              TEXT NOT NULL UNIQUE,
    file_id         TEXT REFERENCES files (id) ON DELETE CASCADE,
    source_id       TEXT REFERENCES sources (id) ON DELETE CASCADE,
    item_id         TEXT,
    origin          TEXT NOT NULL CHECK (origin IN ('library', 'catalog', 'preset')),
    title           TEXT NOT NULL,
    artist          TEXT NOT NULL,
    album           TEXT,
    album_artist    TEXT,
    track_no        INTEGER,
    disc_no         INTEGER,
    year            INTEGER,
    genres_json     TEXT NOT NULL DEFAULT '[]',
    genre           TEXT,
    path_tail       TEXT,
    duration_ms     INTEGER,
    mbid            TEXT,
    track_key       TEXT NOT NULL,
    artwork_id      TEXT REFERENCES artwork (id) ON DELETE SET NULL,
    replaygain_json TEXT
);

CREATE VIRTUAL TABLE tracks_fts USING fts5 (
    title, artist, album, album_artist, genre, path_tail,
    content = 'tracks',
    content_rowid = 'pk',
    tokenize = 'unicode61 remove_diacritics 2'
);

CREATE TRIGGER tracks_fts_insert AFTER INSERT ON tracks BEGIN
    INSERT INTO tracks_fts (rowid, title, artist, album, album_artist, genre, path_tail)
    VALUES (new.pk, new.title, new.artist, new.album, new.album_artist, new.genre, new.path_tail);
END;

CREATE TRIGGER tracks_fts_delete AFTER DELETE ON tracks BEGIN
    INSERT INTO tracks_fts (tracks_fts, rowid, title, artist, album, album_artist, genre, path_tail)
    VALUES ('delete', old.pk, old.title, old.artist, old.album, old.album_artist, old.genre, old.path_tail);
END;

CREATE TRIGGER tracks_fts_update AFTER UPDATE ON tracks BEGIN
    INSERT INTO tracks_fts (tracks_fts, rowid, title, artist, album, album_artist, genre, path_tail)
    VALUES ('delete', old.pk, old.title, old.artist, old.album, old.album_artist, old.genre, old.path_tail);
    INSERT INTO tracks_fts (rowid, title, artist, album, album_artist, genre, path_tail)
    VALUES (new.pk, new.title, new.artist, new.album, new.album_artist, new.genre, new.path_tail);
END;

CREATE TABLE source_tracks (
    track_id      TEXT PRIMARY KEY REFERENCES tracks (id) ON DELETE CASCADE,
    source_id     TEXT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    item_id       TEXT NOT NULL,
    first_seen_at INTEGER NOT NULL,
    last_seen_at  INTEGER NOT NULL,
    lyrics_url    TEXT,
    stream_hint   TEXT,
    UNIQUE (source_id, item_id)
);

CREATE TABLE playlists (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN ('user', 'favorites', 'most_played')),
    name        TEXT NOT NULL,
    description TEXT,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL
);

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
    snapshot_json TEXT NOT NULL
);

CREATE TABLE queue_entries (
    entry_id TEXT PRIMARY KEY,
    ref_json TEXT NOT NULL,
    idx      INTEGER NOT NULL,
    added_at INTEGER NOT NULL
);

CREATE TABLE player_state (
    id                 INTEGER PRIMARY KEY CHECK (id = 1),
    current_index      INTEGER NOT NULL DEFAULT 0,
    shuffle            INTEGER NOT NULL DEFAULT 0,
    shuffle_order_json TEXT,
    repeat             TEXT NOT NULL DEFAULT 'off' CHECK (repeat IN ('off', 'all', 'one')),
    position_ms        INTEGER NOT NULL DEFAULT 0,
    mode               TEXT NOT NULL DEFAULT 'queue'
                       CHECK (mode IN ('queue', 'radio', 'jam_host')),
    saved_queue_json   TEXT
);

INSERT INTO player_state (id) VALUES (1);

CREATE TABLE play_history (
    id        INTEGER PRIMARY KEY,
    track_key TEXT NOT NULL,
    ref_json  TEXT NOT NULL,
    played_at INTEGER NOT NULL,
    ms_played INTEGER NOT NULL,
    completed INTEGER NOT NULL
);

CREATE TABLE offline_cache (
    ref_key        TEXT PRIMARY KEY,
    path           TEXT NOT NULL,
    size           INTEGER NOT NULL DEFAULT 0,
    pinned         INTEGER NOT NULL DEFAULT 0,
    complete       INTEGER NOT NULL DEFAULT 0,
    last_played_at INTEGER
);

CREATE TABLE lyrics_cache (
    track_key  TEXT PRIMARY KEY,
    kind       TEXT NOT NULL CHECK (kind IN ('synced', 'static', 'none')),
    body       TEXT,
    source     TEXT,
    fetched_at INTEGER NOT NULL
);

CREATE TABLE similarity_cache (
    request_hash  TEXT PRIMARY KEY,
    response_json TEXT NOT NULL,
    fetched_at    INTEGER NOT NULL
);

CREATE TABLE radio_favorites (
    station_id    TEXT PRIMARY KEY,
    snapshot_json TEXT NOT NULL,
    added_at      INTEGER NOT NULL
);

CREATE TABLE scan_report (
    id     INTEGER PRIMARY KEY,
    path   TEXT NOT NULL,
    reason TEXT NOT NULL,
    at     INTEGER NOT NULL
);

CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE gates_cache (
    feature    TEXT PRIMARY KEY,
    min_tier   TEXT NOT NULL,
    fetched_at INTEGER NOT NULL
);

CREATE INDEX idx_tracks_track_key ON tracks (track_key);
CREATE INDEX idx_tracks_mbid ON tracks (mbid);
CREATE INDEX idx_tracks_artist_album ON tracks (artist, album);
CREATE INDEX idx_files_folder_path ON files (folder_id, rel_path);
CREATE INDEX idx_playlist_entries_position ON playlist_entries (playlist_id, position);
CREATE INDEX idx_play_history_track_key ON play_history (track_key);
CREATE INDEX idx_play_history_played_at ON play_history (played_at);
