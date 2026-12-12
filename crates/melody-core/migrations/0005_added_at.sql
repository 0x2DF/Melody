-- When a file first entered the library; a later change to it leaves this
-- alone. Files indexed before take the closest time on record.
ALTER TABLE files ADD COLUMN added_at INTEGER NOT NULL DEFAULT 0;
UPDATE files SET added_at = indexed_at;
