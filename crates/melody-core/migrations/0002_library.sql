-- canonical_path is the '/'-separated identity of a folder or file. Nested scan
-- folders share files through it.
CREATE TABLE scan_folders (
    id             TEXT PRIMARY KEY,
    folder_ref     TEXT NOT NULL,
    canonical_path TEXT NOT NULL UNIQUE,
    display_name   TEXT NOT NULL,
    added_at       INTEGER NOT NULL,
    reachable      INTEGER NOT NULL DEFAULT 1,
    last_scan_at   INTEGER
);

CREATE TABLE files (
    id             TEXT PRIMARY KEY,
    folder_id      TEXT NOT NULL REFERENCES scan_folders (id) ON DELETE CASCADE,
    rel_path       TEXT NOT NULL,
    canonical_path TEXT NOT NULL UNIQUE,
    size           INTEGER NOT NULL,
    mtime          INTEGER NOT NULL,
    -- Identifies the folder image beside the file, so a new cover is noticed.
    cover_stamp    INTEGER NOT NULL DEFAULT 0,
    status         TEXT NOT NULL DEFAULT 'present'
                   CHECK (status IN ('present', 'removed', 'unavailable')),
    indexed_at     INTEGER NOT NULL
);

CREATE TABLE artwork (
    id             TEXT PRIMARY KEY,
    w64_path       TEXT NOT NULL,
    w300_path      TEXT NOT NULL,
    w640_path      TEXT NOT NULL,
    dominant_color TEXT
);

-- pk is the stable rowid the external-content FTS index refers to.
-- The *_fold columns are lowercased and diacritic-free, for sorting and matching.
CREATE TABLE tracks (
    pk              INTEGER PRIMARY KEY,
    id              TEXT NOT NULL UNIQUE,
    file_id         TEXT UNIQUE REFERENCES files (id) ON DELETE CASCADE,
    origin          TEXT NOT NULL CHECK (origin IN ('library', 'catalog', 'preset')),
    title           TEXT NOT NULL,
    artist          TEXT NOT NULL,
    album           TEXT,
    album_artist    TEXT,
    -- The album artist, or else the primary artist: who the library lists.
    listed_artist   TEXT NOT NULL,
    album_id        TEXT NOT NULL,
    artist_id       TEXT NOT NULL,
    title_fold      TEXT NOT NULL,
    artist_fold     TEXT NOT NULL,
    album_fold      TEXT NOT NULL,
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
    tokenize = 'unicode61 remove_diacritics 2',
    prefix = '1 2 3'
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

CREATE TABLE scan_report (
    id     INTEGER PRIMARY KEY,
    path   TEXT NOT NULL,
    reason TEXT NOT NULL,
    at     INTEGER NOT NULL
);

CREATE INDEX idx_tracks_track_key ON tracks (track_key);
CREATE INDEX idx_tracks_mbid ON tracks (mbid);
CREATE INDEX idx_tracks_artist_album ON tracks (artist, album);
CREATE INDEX idx_tracks_album_id ON tracks (album_id);
CREATE INDEX idx_tracks_artist_id ON tracks (artist_id);
CREATE INDEX idx_tracks_by_title ON tracks (title_fold, artist_fold);
CREATE INDEX idx_tracks_by_artist ON tracks (artist_fold, album_fold, disc_no, track_no);
CREATE INDEX idx_tracks_by_album ON tracks (album_fold, album_id, disc_no, track_no);
CREATE INDEX idx_files_folder_path ON files (folder_id, rel_path);
