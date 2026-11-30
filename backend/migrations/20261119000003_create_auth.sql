-- Pactora: wallet-based authentication.
--
-- Users are identified by their Stellar G... account address. The current
-- authentication flow does not support C... contract wallets. Authentication
-- is challenge-response: the backend issues a one-time nonce; the wallet signs
-- it with SEP-53; the backend verifies the signature and issues a session token.
-- Only a SHA-256 hash of the session token is stored.

CREATE TABLE users (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    -- Checksum-valid Stellar address; the current auth flow requires G....
    address      TEXT NOT NULL UNIQUE CHECK (char_length(address) = 56),
    display_name TEXT CHECK (display_name IS NULL OR char_length(display_name) BETWEEN 1 AND 80),
    role         TEXT NOT NULL DEFAULT 'trader'
                 CHECK (role IN ('trader', 'admin')),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE auth_challenges (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    address     TEXT NOT NULL,
    -- One-time nonce embedded in the challenge message.
    nonce       TEXT NOT NULL UNIQUE,
    expires_at  TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX auth_challenges_address_idx ON auth_challenges (address);

CREATE TABLE sessions (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    -- SHA-256 hex of the bearer token given to the client.
    token_hash  TEXT NOT NULL UNIQUE,
    expires_at  TIMESTAMPTZ NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX sessions_user_idx ON sessions (user_id);
