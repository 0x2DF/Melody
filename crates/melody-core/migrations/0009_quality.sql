-- A local track's codec and bitrate are filled in by the next scan, which reads
-- again any file without them. A source track starts with what its address says.
ALTER TABLE tracks ADD COLUMN codec TEXT;
ALTER TABLE tracks ADD COLUMN bitrate_kbps INTEGER;

UPDATE tracks SET codec = (
    SELECT CASE s.extension
        WHEN 'mp3' THEN 'MP3'
        WHEN 'flac' THEN 'FLAC'
        WHEN 'alac' THEN 'ALAC'
        WHEN 'aac' THEN 'AAC'
        WHEN 'm4a' THEN 'M4A'
        WHEN 'mp4' THEN 'M4A'
        WHEN 'ogg' THEN 'OGG'
        WHEN 'oga' THEN 'OGG'
        WHEN 'opus' THEN 'Opus'
        WHEN 'wav' THEN 'WAV'
        WHEN 'aif' THEN 'AIFF'
        WHEN 'aiff' THEN 'AIFF'
        WHEN 'ape' THEN 'APE'
        WHEN 'wma' THEN 'WMA'
    END
    FROM source_tracks s WHERE s.track_id = tracks.id
)
WHERE source_id IS NOT NULL;
