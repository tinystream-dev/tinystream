ALTER TABLE downloads ADD COLUMN target_library TEXT;
ALTER TABLE downloads ADD COLUMN media_kind TEXT CHECK (media_kind IS NULL OR media_kind IN ('show', 'movie', 'book', 'music'));
ALTER TABLE downloads ADD COLUMN media_title TEXT;
ALTER TABLE downloads ADD COLUMN media_poster TEXT;
