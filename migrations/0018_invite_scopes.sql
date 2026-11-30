-- The permission overrides an invited account starts with, as JSON; '{}' follows the defaults.
ALTER TABLE invites ADD COLUMN scope TEXT NOT NULL DEFAULT '{}';
