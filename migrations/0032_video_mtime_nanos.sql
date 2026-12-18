-- NULL marks revisions whose subsecond timestamp has yet to be captured by a scan.
ALTER TABLE media ADD COLUMN mtime_nanos INTEGER;
