-- Preset sources (SDS §6.3, §6.10). Their definitions come from the backend;
-- their tracks are results seen lately, not a mirror of the catalog.

-- Whether the backend still lists a preset, and where it goes among them.
ALTER TABLE sources ADD COLUMN listed INTEGER NOT NULL DEFAULT 1;
ALTER TABLE sources ADD COLUMN sort INTEGER NOT NULL DEFAULT 0;

-- Whether the tier that applies now may explore preset sources.
ALTER TABLE source_access ADD COLUMN presets_unlocked INTEGER NOT NULL DEFAULT 0;

-- Library lists and search leave preset tracks out.
CREATE INDEX idx_tracks_preset ON tracks (pk) WHERE origin = 'preset';

CREATE INDEX idx_source_tracks_first_seen ON source_tracks (first_seen_at);

-- What a preset answered for a popularity or genre listing, in its order.
CREATE TABLE preset_listings (
    source_id  TEXT NOT NULL REFERENCES sources (id) ON DELETE CASCADE,
    listing    TEXT NOT NULL,
    ids_json   TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (source_id, listing)
);
