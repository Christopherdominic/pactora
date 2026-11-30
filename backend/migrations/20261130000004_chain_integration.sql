-- Pactora: bind off-chain trades to Soroban escrow state and index contract events.
--
-- The database remains a mirror of the chain. New chain_* columns are only
-- written after a transaction has been verified through Soroban RPC or after
-- the contract event indexer has observed the authoritative event.

-- New on-chain transaction kind for the initial escrow creation.
ALTER TYPE transaction_kind ADD VALUE IF NOT EXISTS 'TRADE_CREATION';

ALTER TABLE transactions
    ADD COLUMN error_message TEXT,
    ADD COLUMN submitted_at TIMESTAMPTZ,
    ADD COLUMN confirmed_at TIMESTAMPTZ;

-- The smart-contract trade id is a per-contract u64. It is NULL until the
-- buyer-signed create_trade transaction is confirmed and verified.
ALTER TABLE trades
    ADD COLUMN on_chain_trade_id BIGINT,
    ADD COLUMN escrow_contract_id TEXT,
    ADD COLUMN arbiter_id TEXT,
    ADD COLUMN token_contract_id TEXT,
    ADD COLUMN delivery_confirmed BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN chain_updated_at TIMESTAMPTZ;

CREATE UNIQUE INDEX trades_on_chain_unique
    ON trades (escrow_contract_id, on_chain_trade_id)
    WHERE on_chain_trade_id IS NOT NULL;

CREATE INDEX trades_on_chain_id_idx ON trades (on_chain_trade_id);
CREATE INDEX trades_escrow_contract_idx ON trades (escrow_contract_id);

-- Idempotency and audit trail for contract events. `id` is the Soroban RPC
-- event id, which is unique per ledger/transaction/event.
CREATE TABLE contract_events (
    id                  TEXT PRIMARY KEY,
    contract_id         TEXT NOT NULL,
    ledger              BIGINT NOT NULL,
    tx_hash             TEXT NOT NULL,
    event_index         INTEGER,
    topic_xdr           TEXT NOT NULL,
    value_xdr           TEXT NOT NULL,
    -- Decoded fields (NULL when the event is unrelated or undecodable).
    on_chain_trade_id   BIGINT,
    status              trade_status,
    processed_at        TIMESTAMPTZ,
    error               TEXT,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX contract_events_trade_idx ON contract_events (on_chain_trade_id);
CREATE INDEX contract_events_tx_idx ON contract_events (tx_hash);

-- Cursor/last-ledger state for the background event indexer.
CREATE TABLE indexer_state (
    contract_id  TEXT PRIMARY KEY,
    cursor       TEXT,
    last_ledger  BIGINT NOT NULL,
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
