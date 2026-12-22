-- Finding whether a playlist already holds a track: by its identity, or by the
-- file or source item an entry names. An entry whose reference cannot be read
-- is left out rather than failing the index.
CREATE INDEX idx_playlist_entries_key ON playlist_entries (track_key);
CREATE INDEX idx_playlist_entries_file ON playlist_entries (
    (CASE WHEN json_valid(ref_json) THEN json_extract(ref_json, '$.fileId') END)
);
CREATE INDEX idx_playlist_entries_item ON playlist_entries (
    (CASE WHEN json_valid(ref_json) THEN json_extract(ref_json, '$.itemId') END)
);
