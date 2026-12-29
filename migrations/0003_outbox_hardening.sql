ALTER TABLE outbox_events
    ADD COLUMN IF NOT EXISTS locked_until TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS worker_id TEXT,
    ADD COLUMN IF NOT EXISTS last_error TEXT,
    ADD COLUMN IF NOT EXISTS processed_at TIMESTAMPTZ;


CREATE INDEX IF NOT EXISTS idx_outbox_events_claimable
    ON outbox_events(next_attempt_at, id)
    WHERE status IN ('PENDING', 'PROCESSING');

CREATE INDEX IF NOT EXISTS idx_outbox_events_lease_expiry
    ON outbox_events (locked_until)
    WHERE status = 'PROCESSING';