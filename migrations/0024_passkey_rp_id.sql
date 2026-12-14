ALTER TABLE passkeys ADD COLUMN rp_id TEXT;

CREATE INDEX passkeys_user_rp_id ON passkeys (user_id, rp_id);
