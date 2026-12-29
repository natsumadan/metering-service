-- Idempotent seed data for metering-service local testing
-- Run after migrations: psql "$DATABASE_URL" -f seed.sql

BEGIN;

-- ---------------------------------------------------------------------------
-- 1. Wallets (2 tenants)
--    Tenant A: healthy balance + active reservation
--    Tenant B: low balance + overdraft limit
-- ---------------------------------------------------------------------------
INSERT INTO wallets (id, tenant_id, available_credits, reserved_credits, overdraft_limit, version)
VALUES
    (
        '01950000-0000-7000-8000-000000000001',
        '11111111-1111-1111-1111-111111111111',
        1000.00000000,
        50.00000000,
        100.00000000,
        3
    ),
    (
        '01950000-0000-7000-8000-000000000002',
        '22222222-2222-2222-2222-222222222222',
        25.00000000,
        0.00000000,
        10.00000000,
        1
    )
ON CONFLICT (tenant_id) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 2. Reservations (active hold, settled hold, expired hold)
-- ---------------------------------------------------------------------------
INSERT INTO reservations (
    id, wallet_id, tenant_id, feature_key, status,
    reserved_credits, settled_credits, expires_at
)
VALUES
    (
        '01950000-0000-7000-8001-000000000001',
        '01950000-0000-7000-8000-000000000001',
        '11111111-1111-1111-1111-111111111111',
        'llm.tokens',
        'RESERVED',
        50.00000000,
        NULL,
        NOW() + INTERVAL '15 minutes'
    ),
    (
        '01950000-0000-7000-8001-000000000002',
        '01950000-0000-7000-8000-000000000001',
        '11111111-1111-1111-1111-111111111111',
        'llm.tokens',
        'SETTLED',
        20.00000000,
        12.50000000,
        NOW() - INTERVAL '1 hour'
    ),
    (
        '01950000-0000-7000-8001-000000000003',
        '01950000-0000-7000-8000-000000000002',
        '22222222-2222-2222-2222-222222222222',
        'gpu.seconds',
        'EXPIRED',
        10.00000000,
        NULL,
        NOW() - INTERVAL '2 hours'
    )
ON CONFLICT (id) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 3. Idempotency Keys (sample cached reserve response)
-- ---------------------------------------------------------------------------
INSERT INTO idempotency_keys (
    id, tenant_id, scope, idempotency_key, request_hash, status_code, response_body
)
VALUES (
    '01950000-0000-7000-8002-000000000001',
    '11111111-1111-1111-1111-111111111111',
    'entitlements:reserve',
    'seed-reserve-001',
    'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
    201,
    '{"reservation_id":"01950000-0000-7000-8001-000000000001","status":"RESERVED"}'::jsonb
)
ON CONFLICT (tenant_id, scope, idempotency_key) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 4. Rate Cards
-- ---------------------------------------------------------------------------
INSERT INTO rate_cards (id, metric_key, unit_price, currency, effective_from, active)
VALUES
    (
        '01950000-0000-7000-8003-000000000001',
        'llm.tokens',
        0.002000,
        'CREDITS',
        NOW() - INTERVAL '30 days',
        TRUE
    ),
    (
        '01950000-0000-7000-8003-000000000002',
        'api.requests',
        0.010000,
        'CREDITS',
        NOW() - INTERVAL '30 days',
        TRUE
    ),
    (
        '01950000-0000-7000-8003-000000000003',
        'gpu.seconds',
        0.050000,
        'CREDITS',
        NOW() - INTERVAL '30 days',
        TRUE
    )
ON CONFLICT (id) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 5. Usage Events (PROCESSED, PENDING, and FAILED scenarios)
-- ---------------------------------------------------------------------------
INSERT INTO usage_events (
    id, tenant_id, idempotency_key, request_hash, metric_key,
    quantity, reservation_id, payload, event_timestamp, ingested_at
)
VALUES
    (
        '01950000-0000-7000-8004-000000000001',
        '11111111-1111-1111-1111-111111111111',
        'seed-evt-processed-001',
        'hash-processed-001',
        'llm.tokens',
        1200.00000000,
        '01950000-0000-7000-8001-000000000002',
        '{"model":"gpt-4o-mini","region":"us-east-1"}'::jsonb,
        NOW() - INTERVAL '2 hours',
        NOW() - INTERVAL '2 hours'
    ),
    (
        '01950000-0000-7000-8004-000000000002',
        '11111111-1111-1111-1111-111111111111',
        'seed-evt-processed-002',
        'hash-processed-002',
        'api.requests',
        50.00000000,
        NULL,
        '{"endpoint":"/v1/chat/completions"}'::jsonb,
        NOW() - INTERVAL '30 minutes',
        NOW() - INTERVAL '30 minutes'
    ),
    (
        '01950000-0000-7000-8004-000000000003',
        '11111111-1111-1111-1111-111111111111',
        'seed-evt-pending-001',
        'hash-pending-001',
        'llm.tokens',
        500.00000000,
        '01950000-0000-7000-8001-000000000001',
        '{"model":"gpt-4o"}'::jsonb,
        NOW() - INTERVAL '5 minutes',
        NOW() - INTERVAL '5 minutes'
    ),
    (
        '01950000-0000-7000-8004-000000000004',
        '22222222-2222-2222-2222-222222222222',
        'seed-evt-failed-001',
        'hash-failed-001',
        'unknown.metric',
        10.00000000,
        NULL,
        '{"note":"triggers missing rate card"}'::jsonb,
        NOW() - INTERVAL '1 hour',
        NOW() - INTERVAL '1 hour'
    )
ON CONFLICT (tenant_id, idempotency_key) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 6. Outbox Events (matching the usage_events above)
-- ---------------------------------------------------------------------------
INSERT INTO outbox_events (
    id, event_id, status, attempts, next_attempt_at,
    locked_until, worker_id, last_error, processed_at
)
VALUES
    (
        '01950000-0000-7000-8005-000000000001',
        '01950000-0000-7000-8004-000000000001',
        'PROCESSED',
        1,
        NOW() - INTERVAL '2 hours',
        NULL,
        'worker-seed-1',
        NULL,
        NOW() - INTERVAL '119 minutes'
    ),
    (
        '01950000-0000-7000-8005-000000000002',
        '01950000-0000-7000-8004-000000000002',
        'PROCESSED',
        1,
        NOW() - INTERVAL '30 minutes',
        NULL,
        'worker-seed-1',
        NULL,
        NOW() - INTERVAL '29 minutes'
    ),
    (
        '01950000-0000-7000-8005-000000000003',
        '01950000-0000-7000-8004-000000000003',
        'PENDING',
        0,
        NOW(),
        NULL,
        NULL,
        NULL,
        NULL
    ),
    (
        '01950000-0000-7000-8005-000000000004',
        '01950000-0000-7000-8004-000000000004',
        'FAILED',
        5,
        NOW() - INTERVAL '10 minutes',
        NULL,
        NULL,
        'missing rate card for metric_key: unknown.metric',
        NULL
    )
ON CONFLICT (event_id) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 7. Ledger Entries (for the 2 PROCESSED usage_events)
-- ---------------------------------------------------------------------------
INSERT INTO ledger_entries (
    id, tenant_id, event_id, reservation_id, entry_type,
    metric_key, quantity, unit_price, total_amount, currency, event_timestamp
)
VALUES
    (
        '01950000-0000-7000-8006-000000000001',
        '11111111-1111-1111-1111-111111111111',
        '01950000-0000-7000-8004-000000000001',
        '01950000-0000-7000-8001-000000000002',
        'USAGE_DEBIT',
        'llm.tokens',
        1200.000000,
        0.002000,
        2.400000,
        'CREDITS',
        NOW() - INTERVAL '2 hours'
    ),
    (
        '01950000-0000-7000-8006-000000000002',
        '11111111-1111-1111-1111-111111111111',
        '01950000-0000-7000-8004-000000000002',
        NULL,
        'USAGE_DEBIT',
        'api.requests',
        50.000000,
        0.010000,
        0.500000,
        'CREDITS',
        NOW() - INTERVAL '30 minutes'
    )
ON CONFLICT (event_id) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 8. Tenant Billing Mappings
-- ---------------------------------------------------------------------------
INSERT INTO tenant_billing_mappings (
    tenant_id, provider, provider_customer_id, meter_event_name
)
VALUES
    (
        '11111111-1111-1111-1111-111111111111',
        'STRIPE',
        'cus_seed_tenant_1',
        'llm_tokens_usage'
    ),
    (
        '22222222-2222-2222-2222-222222222222',
        'NOOP',
        'noop_tenant_2',
        'usage_credits'
    )
ON CONFLICT (tenant_id) DO NOTHING;

-- ---------------------------------------------------------------------------
-- 9. Billing Sync Batches & Entries
--    - One SYNCED batch for event 1
--    - One FAILED batch (for retry testing)
--    - Event 2's ledger entry is intentionally unsynced
-- ---------------------------------------------------------------------------
INSERT INTO billing_sync_batches (
    id, tenant_id, provider, period_start, period_end, idempotency_key,
    entry_count, total_quantity, total_amount, currency, status,
    provider_batch_id, last_error, attempts, synced_at
)
VALUES
    (
        '01950000-0000-7000-8007-000000000001',
        '11111111-1111-1111-1111-111111111111',
        'STRIPE',
        date_trunc('hour', NOW() - INTERVAL '2 hours'),
        date_trunc('hour', NOW() - INTERVAL '1 hour'),
        'seed-sync-batch-001',
        1,
        1200.000000,
        2.400000,
        'CREDITS',
        'SYNCED',
        'mtr_evt_seed_001',
        NULL,
        1,
        NOW() - INTERVAL '1 hour'
    ),
    (
        '01950000-0000-7000-8007-000000000002',
        '22222222-2222-2222-2222-222222222222',
        'NOOP',
        date_trunc('hour', NOW() - INTERVAL '3 hours'),
        date_trunc('hour', NOW() - INTERVAL '2 hours'),
        'seed-sync-batch-002',
        0,
        0.000000,
        0.000000,
        'CREDITS',
        'FAILED',
        NULL,
        'simulated transient provider timeout',
        2,
        NULL
    )
ON CONFLICT (idempotency_key) DO NOTHING;

INSERT INTO billing_sync_entries (batch_id, ledger_entry_id)
VALUES (
    '01950000-0000-7000-8007-000000000001',
    '01950000-0000-7000-8006-000000000001'
)
ON CONFLICT (ledger_entry_id) DO NOTHING;

COMMIT;
