use sqlx::PgPool;
use uuid::Uuid;

use crate::modules::queries::contracts::{BillingBatchRow, EventAuditRow, QueueSummary};

pub async fn get_queue_summary(pool: &PgPool) -> Result<QueueSummary, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT
            COUNT(*) FILTER (WHERE status = 'PENDING')    AS pending,
            COUNT(*) FILTER (WHERE status = 'PROCESSING') AS processing,
            COUNT(*) FILTER (WHERE status = 'PROCESSED')  AS processed,
            COUNT(*) FILTER (WHERE status = 'FAILED')     AS failed,
            EXTRACT(EPOCH FROM (NOW() - MIN(created_at) FILTER (WHERE status = 'PENDING')))::DOUBLE PRECISION
                AS oldest_pending_age_secs
        FROM outbox_events
        "#,
    )
    .fetch_one(pool)
    .await
}

pub async fn list_tenant_events(
    pool: &PgPool,
    tenant_id: Uuid,
    limit: i64,
) -> Result<Vec<EventAuditRow>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT
            u.id            AS event_id,
            u.idempotency_key,
            u.metric_key,
            u.quantity,
            o.status        AS outbox_status,
            o.attempts      AS outbox_attempts,
            o.last_error    AS outbox_last_error,
            l.total_amount  AS ledger_amount,
            bse.batch_id    AS synced_batch_id,
            u.ingested_at
        FROM usage_events u
        LEFT JOIN outbox_events o          ON o.event_id = u.id
        LEFT JOIN ledger_entries l         ON l.event_id = u.id
        LEFT JOIN billing_sync_entries bse ON bse.ledger_entry_id = l.id
        WHERE u.tenant_id = $1
        ORDER BY u.ingested_at DESC
        LIMIT $2
        "#,
    )
    .bind(tenant_id)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn list_billing_batches(
    pool: &PgPool,
    tenant_id: Uuid,
) -> Result<Vec<BillingBatchRow>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT
            id,
            tenant_id,
            provider,
            period_start,
            period_end,
            entry_count,
            total_quantity,
            total_amount,
            currency,
            status,
            provider_batch_id,
            last_error,
            attempts,
            synced_at
        FROM billing_sync_batches
        WHERE tenant_id = $1
        ORDER BY period_start DESC
        LIMIT 50
        "#,
    )
    .bind(tenant_id)
    .fetch_all(pool)
    .await
}
