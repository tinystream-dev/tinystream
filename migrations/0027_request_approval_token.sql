-- A deleted request's SQLite row ID can be reused while approval prepares metadata.
ALTER TABLE requests ADD COLUMN approval_token BLOB;
