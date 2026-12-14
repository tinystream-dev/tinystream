ALTER TABLE series ADD COLUMN schedule_failed_at INTEGER;

UPDATE series SET schedule_at = NULL
WHERE schedule_at IS NOT NULL AND status IS NULL AND known_as = '[]'
  AND NOT EXISTS (SELECT 1 FROM series_seasons WHERE series_id = series.id);
