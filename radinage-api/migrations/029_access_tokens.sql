-- Long-lived tokens a user creates to reach the API without the webapp, from a script or an
-- MCP client. Like sessions, only the SHA-256 of the token is stored; `prefix` is its first
-- characters, kept to tell tokens apart.
CREATE TABLE access_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    token_hash BYTEA NOT NULL UNIQUE,
    prefix TEXT NOT NULL,
    access TEXT NOT NULL CHECK (access IN ('read', 'readWrite')),
    expires_at TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX access_tokens_user_id_idx ON access_tokens (user_id);
