ALTER TABLE plays ADD COLUMN submission_key TEXT;
CREATE UNIQUE INDEX plays_submission_key ON plays(user_id, track_path, submission_key)
    WHERE submission_key IS NOT NULL;
