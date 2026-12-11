-- idx is an entry's place in the unshuffled order. ref_json says what to play;
-- snapshot_json keeps it listable when that can no longer be found.
CREATE TABLE queue_entries (
    entry_id      TEXT PRIMARY KEY,
    ref_json      TEXT NOT NULL,
    snapshot_json TEXT NOT NULL,
    idx           INTEGER NOT NULL,
    added_at      INTEGER NOT NULL
);

-- current_index counts in play order, which shuffle_order_json holds while
-- shuffle is on.
CREATE TABLE player_state (
    id                 INTEGER PRIMARY KEY CHECK (id = 1),
    current_index      INTEGER NOT NULL DEFAULT 0,
    shuffle            INTEGER NOT NULL DEFAULT 0,
    shuffle_order_json TEXT,
    repeat             TEXT NOT NULL DEFAULT 'off' CHECK (repeat IN ('off', 'all', 'one')),
    position_ms        INTEGER NOT NULL DEFAULT 0,
    mode               TEXT NOT NULL DEFAULT 'queue' CHECK (mode IN ('queue', 'radio', 'jam_host')),
    saved_queue_json   TEXT,
    volume             REAL NOT NULL DEFAULT 1,
    muted              INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE play_history (
    id        INTEGER PRIMARY KEY,
    track_key TEXT NOT NULL,
    ref_json  TEXT NOT NULL,
    played_at INTEGER NOT NULL,
    ms_played INTEGER NOT NULL,
    completed INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX idx_play_history_track_key ON play_history (track_key);
CREATE INDEX idx_play_history_played_at ON play_history (played_at);
