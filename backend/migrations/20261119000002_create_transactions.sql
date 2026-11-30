-- Pactora: on-chain transaction tracking table.
--
-- Transactions represent Stellar network operations that advance a trade's lifecycle.
-- The backend records these after observing them on-chain or when preparing unsigned
-- XDRs for user wallet signing. Status is updated when the backend confirms
-- the transaction was included in a ledger.
--
-- A transaction record is created when:
--   1. The backend prepares an unsigned XDR for the user to sign (status: PENDING).
--   2. The user submits the signed transaction (status updated to CONFIRMED/FAILED).
--   3. The backend directly observes a contract event (status: CONFIRMED).

CREATE TYPE transaction_kind AS ENUM (
    'ESCROW_FUNDING',
    'PAYMENT_RELEASE',
    'REFUND',
    'ACCEPTANCE',
    'SHIPMENT',
    'DELIVERY_CONFIRMATION',
    'DISPUTE',
    'CANCELLATION'
);

CREATE TYPE transaction_status AS ENUM (
    'PENDING',
    'CONFIRMED',
    'FAILED'
);

CREATE TABLE transactions (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    trade_id    UUID NOT NULL REFERENCES trades (id) ON DELETE RESTRICT,
    kind        transaction_kind NOT NULL,
    amount      NUMERIC(20, 7),  -- NULL for non-payment transitions
    asset       TEXT,
    network     TEXT NOT NULL,
    -- Stellar transaction hash (64 hex chars) or NULL if still unsigned / not submitted.
    tx_hash     TEXT CHECK (tx_hash IS NULL OR char_length(tx_hash) = 64),
    -- The unsigned XDR the user must sign, base64-encoded. NULL once confirmed.
    unsigned_xdr TEXT,
    status      transaction_status NOT NULL DEFAULT 'PENDING',
    -- The Stellar address that signed this transaction (from wallet auth).
    signer_id   TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT transactions_hash_unique UNIQUE (tx_hash)
        DEFERRABLE INITIALLY DEFERRED
);

CREATE INDEX transactions_trade_idx ON transactions (trade_id);
CREATE INDEX transactions_status_idx ON transactions (status);
CREATE INDEX transactions_hash_idx ON transactions (tx_hash) WHERE tx_hash IS NOT NULL;

CREATE FUNCTION transactions_before_update() RETURNS trigger AS $$
BEGIN
    NEW.updated_at = now();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER transactions_before_update
    BEFORE UPDATE ON transactions
    FOR EACH ROW EXECUTE FUNCTION transactions_before_update();
