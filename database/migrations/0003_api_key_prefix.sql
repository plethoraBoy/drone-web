-- API keys become usable credentials: a public prefix identifies the key row
-- so verification only has to run Argon2id against one candidate hash.
ALTER TABLE api_keys ADD COLUMN key_prefix TEXT NOT NULL DEFAULT '';
CREATE UNIQUE INDEX idx_api_keys_prefix ON api_keys(key_prefix) WHERE key_prefix <> '';
