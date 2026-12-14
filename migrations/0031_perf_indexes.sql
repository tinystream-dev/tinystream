CREATE INDEX IF NOT EXISTS items_provider ON items(provider, kind, provider_id);
CREATE INDEX IF NOT EXISTS media_item_added ON media(item_id, added_at DESC);
CREATE INDEX IF NOT EXISTS progress_user_path_finished ON progress(user_id, media_path, finished, updated_at DESC);
CREATE INDEX IF NOT EXISTS albums_library_sort ON albums(library, sort_title);
CREATE INDEX IF NOT EXISTS albums_library_dir ON albums(library, dir);
CREATE INDEX IF NOT EXISTS artists_library_sort ON artists(library, sort_name);
CREATE INDEX IF NOT EXISTS tracks_library_path ON tracks(library, path);
