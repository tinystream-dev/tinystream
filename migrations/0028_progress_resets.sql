CREATE TABLE progress_resets (
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    media_path TEXT NOT NULL,
    reset_at   INTEGER NOT NULL,
    PRIMARY KEY (user_id, media_path)
);
