CREATE EXTENSION IF NOT EXISTS "pgcrypto";

CREATE TABLE IF NOT EXISTS usage_events(
    id              UUID PRIMARY KEY,
    tenant_id UUID  NOT NULL,
    idempotency_key TEXT NOT NULL,
    request_hash    TEXT NOT NULL,
    metric_key      TEXT NOT NULL,
    quantity        NUMERIC(28, 8) NOT NULL CHECK (quantity > 0),
    reservation_id  UUID,
    payload         JSONB NOT NULL,
    event_timestamp TIMESTAMPTZ NOT NULL,
    ingested_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_usage_eents_tenants_idemp UNIQUE (tenant_id, idempotency_key)
);


CREATE TABLE IF NOT EXISTS outbox_events(
    id                  UUID PRIMARY KEY,
    event_id            UUID NOT NULL UNIQUE REFERENCES usage_events(id) ON DELETE RESTRICT,
    status              TEXT NOT NULL DEFAULT 'PENDING' 
                        CHECK (status IN ('PENDING', 'PROCESSING', 'PROCESSED', 'FAILED')),
    attempts            INT NOT NULL DEFAULT 0 CHECK (attempts >=0),
    next_attempt_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    locked_until        TIMESTAMPTZ, 
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_outbox_events_poll
    ON outbox_events (next_attempt_at, id)
    WHERE status IN ('PENDING', 'FAILED');