CREATE TABLE IF NOT EXISTS tenant_billing_mappings (
    tenant_id  UUID PRIMARY KEY,
    provider TEXT NOT NULL CHECK (provider IN ('STRIPE', 'NOOP')),
    provider_customer_id TEXT NOT NULL, 
    meter_event_name  TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), 
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS billing_sync_batches (
    id     UUID PRIMARY KEY, 
    tenant_id  UUID NOT NULL, 
    provider TEXT NOT NULL, 
    period_start TIMESTAMPTZ NOT NULL, 
    period_end TIMESTAMPTZ NOT NULL,
    idempotency_key TEXT NOT NULL, 
    entry_count INTEGER NOT NULL CHECK (entry_count >= 0), 
    total_quantity  NUMERIC(18,6) NOT NULL CHECK (total_quantity >= 0),
    total_amount NUMERIC(18,6) NOT NULL CHECK (total_amount >= 0),
    currency TEXT NOT NULL DEFAULT 'CREDITS',
    status TEXT NOT NULL CHECK (status IN ('PENDING', 'SYNCED', 'FAILED')),
    provider_batch_id    TEXT, 
    last_error TEXT,
    attempts INTEGER NOT NULL DEFAULT 0, 
    synced_at TIMESTAMPTZ, 
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (tenant_id, provider, period_start, period_end), 
    UNIQUE (idempotency_key)
);

CREATE TABLE IF NOT EXISTS billing_sync_entries (
    batch_id UUID NOT NULL REFERENCES billing_sync_batches(id) ON DELETE CASCADE,
    ledger_entry_id UUID NOT NULL REFERENCES ledger_entries(id),
    PRIMARY KEY (ledger_entry_id)
);


CREATE INDEX IF NOT EXISTS idx_billing_sync_batches_retry
    ON billing_sync_batches(status, updated_at)
    WHERE status IN ('PENDING', 'FAILED');