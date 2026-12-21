CREATE EXTENSION IF NOT EXISTS "pgcrypto";

-- Tenant credit wallets (one active wallet per tenant & currency/unit for v1)
CREATE TABLE IF NOT EXISTS wallets (
    id                  UUID PRIMARY KEY,
    tenant_id           UUID NOT NULL UNIQUE,
    available_credits   NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (available_credits >= 0),
    reserved_credits    NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (reserved_credits >= 0),
    overdraft_limit     NUMERIC(28, 8) NOT NULL DEFAULT 0 CHECK (overdraft_limit >= 0),
    version             BIGINT NOT NULL DEFAULT 1,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Pre-flight credit holds for in-flight AI / compute operations
CREATE TABLE IF NOT EXISTS reservations (
    id                  UUID PRIMARY KEY,
    wallet_id           UUID NOT NULL REFERENCES wallets(id) ON DELETE RESTRICT,
    tenant_id           UUID NOT NULL,
    feature_key         TEXT NOT NULL,
    status              TEXT NOT NULL CHECK (status IN ('RESERVED', 'SETTLED', 'RELEASED', 'EXPIRED')),
    reserved_credits    NUMERIC(28, 8) NOT NULL CHECK (reserved_credits > 0),
    settled_credits     NUMERIC(28, 8),
    expires_at          TIMESTAMPTZ NOT NULL,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_reservations_tenant_status
    ON reservations (tenant_id, status);

CREATE INDEX IF NOT EXISTS idx_reservations_expires_at
    ON reservations (expires_at)
    WHERE status = 'RESERVED';

-- Scoped idempotency store for reserve / settle / release retries
CREATE TABLE IF NOT EXISTS idempotency_keys (
    id                  UUID PRIMARY KEY,
    tenant_id           UUID NOT NULL,
    scope               TEXT NOT NULL,
    idempotency_key     TEXT NOT NULL,
    request_hash        TEXT NOT NULL,
    status_code         SMALLINT NOT NULL,
    response_body       JSONB NOT NULL,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_idempotency_tenant_scope_key UNIQUE (tenant_id, scope, idempotency_key)
);