-- The keys of the signatures the installed .wasm carries, the author's and maintainers', as a JSON
-- array of base64 keys.
ALTER TABLE extensions ADD COLUMN signers TEXT NOT NULL DEFAULT '[]';

-- The author key each extension's updates have to be signed with, pinned when it was first
-- installed signed. Like the extension's data, it outlives the extension, so reinstalling checks
-- against it too.
CREATE TABLE extension_keys (
    extension_id TEXT PRIMARY KEY,
    key          TEXT NOT NULL,
    pinned_at    INTEGER NOT NULL
);
