-- Installed extensions. The .wasm itself lives in the data directory, under extensions/.
-- Builds without the `extensions` feature share the same tables and just never run anything.
CREATE TABLE extensions (
    id           TEXT PRIMARY KEY,
    manifest     TEXT NOT NULL,
    approved     TEXT NOT NULL,              -- the capabilities the admin approved, as JSON
    hash         TEXT NOT NULL,              -- SHA-256 of the .wasm, in hex
    enabled      INTEGER NOT NULL DEFAULT 1,
    installed_at INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);

-- An extension's data outlives it, so reinstalling it brings everything back; none of these
-- reference `extensions`.

-- A setting is either a JSON value or a secret sealed with the key encryption key.
CREATE TABLE extension_settings (
    extension_id TEXT NOT NULL,
    name         TEXT NOT NULL,
    value        TEXT,
    secret       BLOB,
    key_id       TEXT,
    PRIMARY KEY (extension_id, name),
    CHECK ((value IS NULL) <> (secret IS NULL))
);

CREATE TABLE extension_store (
    extension_id TEXT NOT NULL,
    key          TEXT NOT NULL,
    value        BLOB NOT NULL,
    PRIMARY KEY (extension_id, key)
) WITHOUT ROWID;

CREATE TABLE extension_logs (
    id           INTEGER PRIMARY KEY,
    extension_id TEXT NOT NULL,
    at           INTEGER NOT NULL,
    level        TEXT NOT NULL,
    message      TEXT NOT NULL
);
CREATE INDEX extension_logs_extension ON extension_logs(extension_id, id);

CREATE TABLE extension_link_codes (
    code_hash    TEXT PRIMARY KEY,
    extension_id TEXT NOT NULL,
    identity     TEXT NOT NULL,
    name         TEXT NOT NULL,
    expires_at   INTEGER NOT NULL
);

CREATE TABLE extension_links (
    extension_id TEXT NOT NULL,
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    identity     TEXT NOT NULL,
    name         TEXT NOT NULL,
    linked_at    INTEGER NOT NULL,
    PRIMARY KEY (extension_id, user_id),
    UNIQUE (extension_id, identity)
);
