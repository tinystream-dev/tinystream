-- What waits to be handed to extensions: server events, and notifications for their channels.
-- A row is one call, so a batch of events is one row whose `items` grow until its window closes.
-- Times here are in milliseconds.
CREATE TABLE extension_queue (
    id            INTEGER PRIMARY KEY,
    extension_id  TEXT NOT NULL,
    kind          TEXT NOT NULL,             -- 'event' or 'notification'
    batch         TEXT,                      -- the batch's key, while it still takes events
    items         TEXT NOT NULL,             -- a JSON array
    created_at    INTEGER NOT NULL,
    due_at        INTEGER NOT NULL,
    attempts      INTEGER NOT NULL DEFAULT 0,
    failing_since INTEGER,
    error         TEXT,
    failed_at     INTEGER                    -- set once it's on the failed list
);
CREATE INDEX extension_queue_due ON extension_queue(extension_id, due_at) WHERE failed_at IS NULL;
CREATE UNIQUE INDEX extension_queue_batch ON extension_queue(extension_id, batch) WHERE batch IS NOT NULL;

-- The extension notifiers each person turned on: what they filled in for it, and which kinds of
-- notifications it gets, as a JSON array (every kind when NULL).
CREATE TABLE extension_channels (
    extension_id TEXT NOT NULL,
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    recipient    TEXT NOT NULL,
    kinds        TEXT,
    PRIMARY KEY (extension_id, user_id)
);
