-- Android remembers the last delivered ID even after the inbox is cleared.
ALTER TABLE notifications RENAME TO old_notifications;
DROP INDEX notifications_user;

CREATE TABLE notifications (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL,                  -- aired | ready | invite | request | requestApproved | requestDeclined
    priority   INTEGER NOT NULL DEFAULT 0,     -- 1 shows in the pill until it's dealt with
    title      TEXT NOT NULL,
    body       TEXT,
    image      TEXT,                           -- a URL
    link       TEXT,                           -- a path in the web UI
    actor_id   INTEGER REFERENCES users(id) ON DELETE SET NULL, -- whoever caused it, for their picture
    created_at INTEGER NOT NULL,
    expires_at INTEGER,                        -- invitations stop mattering
    read_at    INTEGER
);
CREATE INDEX notifications_user ON notifications(user_id, created_at DESC);

INSERT INTO notifications (id, user_id, kind, priority, title, body, image, link, actor_id, created_at, expires_at, read_at)
SELECT id, user_id, kind, priority, title, body, image, link, actor_id, created_at, expires_at, read_at FROM old_notifications;
DROP TABLE old_notifications;
