-- Pactora: initial trades table.
--
-- Trade lifecycle (mirrors contracts/escrow and backend/src/models/trade.rs):
--   CREATED -> ACCEPTED -> FUNDED -> SHIPPED -> COMPLETED
--   CREATED|ACCEPTED -> CANCELLED
--   FUNDED|SHIPPED   -> DISPUTED
--   FUNDED|DISPUTED  -> REFUNDED
--   DISPUTED         -> COMPLETED

CREATE TYPE trade_status AS ENUM (
    'CREATED',
    'ACCEPTED',
    'FUNDED',
    'SHIPPED',
    'COMPLETED',
    'CANCELLED',
    'DISPUTED',
    'REFUNDED'
);

CREATE TABLE trades (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    -- Until a users table exists, participants are identified by their Stellar
    -- address (G... account or C... smart-wallet contract). Validated in Rust.
    buyer_id          TEXT NOT NULL CHECK (char_length(buyer_id) = 56),
    seller_id         TEXT NOT NULL CHECK (char_length(seller_id) = 56),
    description       TEXT NOT NULL CHECK (char_length(description) BETWEEN 1 AND 1000),
    -- 7 decimal places matches Stellar asset precision (1 unit = 10^7 stroops).
    amount            NUMERIC(20, 7) NOT NULL CHECK (amount > 0),
    asset             TEXT NOT NULL,
    network           TEXT NOT NULL,
    status            trade_status NOT NULL DEFAULT 'CREATED',
    delivery_deadline TIMESTAMPTZ NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT trades_distinct_parties CHECK (buyer_id <> seller_id)
);

CREATE INDEX trades_created_at_idx ON trades (created_at DESC);
CREATE INDEX trades_status_idx ON trades (status);
CREATE INDEX trades_buyer_idx ON trades (buyer_id);
CREATE INDEX trades_seller_idx ON trades (seller_id);

-- Defence in depth: even a manual UPDATE cannot make an illegal status jump,
-- and updated_at is always maintained.
CREATE FUNCTION trades_before_update() RETURNS trigger AS $$
BEGIN
    IF NEW.status IS DISTINCT FROM OLD.status AND NOT (
        (OLD.status = 'CREATED'  AND NEW.status IN ('ACCEPTED', 'CANCELLED')) OR
        (OLD.status = 'ACCEPTED' AND NEW.status IN ('FUNDED', 'CANCELLED')) OR
        (OLD.status = 'FUNDED'   AND NEW.status IN ('SHIPPED', 'DISPUTED', 'REFUNDED')) OR
        (OLD.status = 'SHIPPED'  AND NEW.status IN ('COMPLETED', 'DISPUTED')) OR
        (OLD.status = 'DISPUTED' AND NEW.status IN ('COMPLETED', 'REFUNDED'))
    ) THEN
        RAISE EXCEPTION 'illegal trade status transition % -> %', OLD.status, NEW.status
            USING ERRCODE = 'check_violation';
    END IF;

    NEW.updated_at = now();
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER trades_before_update
    BEFORE UPDATE ON trades
    FOR EACH ROW EXECUTE FUNCTION trades_before_update();
