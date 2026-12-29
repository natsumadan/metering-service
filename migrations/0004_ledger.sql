CREATE TABLE IF NOT EXISTS rate_cards(
    id      UUID PRIMARY KEY, 
    metric_key  TEXT NOT NULL, 
    unit_price  NUMERIC(18,6) NOT NULL CHECK (unit_price >= 0),
    currency    TEXT NOT NULL DEFAULT 'CREDITS',
    effective_from TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    active  BOOLEAN NOT NULL DEFAULT TRUE, 
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_rate_cards_active_lookup 
    ON rate_cards (metric_key, effective_from DESC)
    WHERE active = TRUE;

CREATE TABLE IF NOT EXISTS ledger_entries(
    id          UUID PRIMARY KEY,
    tenant_id   UUID NOT NULL, 
    event_id    UUID NOT NULL UNIQUE, 
    reservation_id      UUID,
    entry_type      TEXT NOT NULL CHECK (entry_type IN ('USAGE_DEBIT', 'ADJUSTMENT', 'REFUND')),
    metric_key      TEXT NOT NULL,
    quantity        NUMERIC(18,6) NOT NULL CHECK (quantity >= 0),
    unit_price      NUMERIC(18,6) NOT NULL CHECK  (unit_price >= 0),
    total_amount    NUMERIC(18,6) NOT NULL CHECK  (total_amount >=0),
    currency        TEXT NOT NULL DEFAULT 'CREDITS',
    event_timestamp TIMESTAMPTZ NOT NULL,
    posted_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_ledger_entries_tenant_time
    ON ledger_entries (tenant_id, event_timestamp DESC);

CREATE INDEX IF NOT EXISTS idx_ledger_entries_reservations
    ON ledger_entries (reservation_id)
    WHERE reservation_id IS NOT NULL;
