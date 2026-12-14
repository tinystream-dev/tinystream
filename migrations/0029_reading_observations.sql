ALTER TABLE reading ADD COLUMN observed_ms INTEGER NOT NULL DEFAULT 0;
UPDATE reading SET observed_ms = updated_at * 1000;

-- Keep the observation time when marking a book not started, so older saves cannot restore it.
ALTER TABLE reading ADD COLUMN cleared INTEGER NOT NULL DEFAULT 0;
