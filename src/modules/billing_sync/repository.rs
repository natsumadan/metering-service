use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::modules::billing_sync::contracts::{
    BillingProvider, BillingProviderError, BillingSyncConfig, SyncWindow,
};

#[derive(Debug)]
pub enum BillingSyncError {
    Database(sqlx::Error),
    ProviderPermanent(String),
    ProviderRetryable(String),
}

impl From<sqlx::Error> for BillingSyncError {
    fn from(err: sqlx::Error) -> Self {
        Self::Database(err)
    }
}

pub async fn sync_tenant_window<P: BillingProvider + ?Sized>(
    pool: &PgPool,
    provider: &P,
    config: &BillingSyncConfig,
    tenant_id: Uuid,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> Result<Option<Uuid>, BillingSyncError> {
    let mut tx: Transaction<'_, Postgres> = pool.begin().await?;

    // Guard concurrent sync runs for the same tenant + period window.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!(
            "billing_sync:{tenant_id}:{period_start}:{period_end}"
        ))
        .execute(&mut *tx)
        .await?;

    let mapping: Option<(String, String)> = sqlx::query_as(
        r#"
        SELECT provider_customer_id, meter_event_name
        FROM tenant_billing_mappings
        WHERE tenant_id = $1 AND provider = $2
        "#,
    )
    .bind(tenant_id)
    .bind(&config.provider)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((provider_customer_id, meter_event_name)) = mapping else {
        tx.commit().await?;
        return Ok(None);
    };

    // Select only ledger entries not yet claimed by any billing_sync_batches row.
    let unsynced: Vec<(Uuid, Decimal, Decimal, String)> = sqlx::query_as(
        r#"
        SELECT l.id, l.quantity, l.total_amount, l.currency
        FROM ledger_entries l
        LEFT JOIN billing_sync_entries bse ON bse.ledger_entry_id = l.id
        WHERE l.tenant_id = $1
          AND l.entry_type = 'USAGE_DEBIT'
          AND l.event_timestamp >= $2
          AND l.event_timestamp < $3
          AND bse.ledger_entry_id IS NULL
        ORDER BY l.event_timestamp ASC, l.id ASC
        LIMIT $4
        "#,
    )
    .bind(tenant_id)
    .bind(period_start)
    .bind(period_end)
    .bind(config.max_entries_per_batch)
    .fetch_all(&mut *tx)
    .await?;

    if unsynced.is_empty() {
        tx.commit().await?;
        return Ok(None);
    }

    let batch_id = Uuid::now_v7();
    let idempotency_key = format!(
        "sync:{}:{}:{}:{}",
        config.provider,
        tenant_id,
        period_start.timestamp(),
        period_end.timestamp()
    );

    let entry_count = unsynced.len() as i32;
    let total_quantity: Decimal = unsynced.iter().map(|(_, q, _, _)| *q).sum();
    let total_amount: Decimal = unsynced.iter().map(|(_, _, a, _)| *a).sum();
    let currency = unsynced[0].3.clone();
    let entry_ids: Vec<Uuid> = unsynced.iter().map(|(id, _, _, _)| *id).collect();

    sqlx::query(
        r#"
        INSERT INTO billing_sync_batches (
            id, tenant_id, provider, period_start, period_end,
            idempotency_key, entry_count, total_quantity, total_amount,
            currency, status, attempts
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'PENDING', 1)
        ON CONFLICT (tenant_id, provider, period_start, period_end) DO NOTHING
        "#,
    )
    .bind(batch_id)
    .bind(tenant_id)
    .bind(&config.provider)
    .bind(period_start)
    .bind(period_end)
    .bind(&idempotency_key)
    .bind(entry_count)
    .bind(total_quantity)
    .bind(total_amount)
    .bind(&currency)
    .execute(&mut *tx)
    .await?;

    // Resolve active batch_id (supports retrying an existing FAILED/PENDING batch).
    let (active_batch_id, status, attempts): (Uuid, String, i32) = sqlx::query_as(
        r#"
        SELECT id, status, attempts
        FROM billing_sync_batches
        WHERE tenant_id = $1 AND provider = $2 AND period_start = $3 AND period_end = $4
        "#,
    )
    .bind(tenant_id)
    .bind(&config.provider)
    .bind(period_start)
    .bind(period_end)
    .fetch_one(&mut *tx)
    .await?;

    if status == "SYNCED" {
        tx.commit().await?;
        return Ok(Some(active_batch_id));
    }

    // Lock ledger entries into this batch before external call.
    sqlx::query(
        r#"
        INSERT INTO billing_sync_entries (batch_id, ledger_entry_id)
        SELECT $1, UNNEST($2::uuid[])
        ON CONFLICT (ledger_entry_id) DO NOTHING
        "#,
    )
    .bind(active_batch_id)
    .bind(&entry_ids)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    let window = SyncWindow {
        tenant_id,
        provider_customer_id,
        meter_event_name,
        period_start,
        period_end,
        idempotenct_key: idempotency_key,
        entry_ids,
        total_quantity,
        total_amount,
        currency,
    };

    match provider.sync_window(&window).await {
        Ok(receipt) => {
            sqlx::query(
                r#"
                UPDATE billing_sync_batches
                SET status = 'SYNCED',
                    provider_batch_id = $2,
                    last_error = NULL,
                    synced_at = NOW(),
                    updated_at = NOW()
                WHERE id = $1
                "#,
            )
            .bind(active_batch_id)
            .bind(receipt.provider_bacth_id)
            .execute(pool)
            .await?;

            Ok(Some(active_batch_id))
        }
        Err(BillingProviderError::Permanent(msg)) => {
            sqlx::query(
                r#"
                UPDATE billing_sync_batches
                SET status = 'FAILED',
                    last_error = $2,
                    updated_at = NOW()
                WHERE id = $1
                "#,
            )
            .bind(active_batch_id)
            .bind(truncate_err(&msg))
            .execute(pool)
            .await?;

            Err(BillingSyncError::ProviderPermanent(msg))
        }
        Err(BillingProviderError::Retryable(msg)) => {
            let next_attempts = attempts + 1;
            let next_status = if next_attempts >= config.max_attempts {
                "FAILED"
            } else {
                "PENDING"
            };

            sqlx::query(
                r#"
                UPDATE billing_sync_batches
                SET status = $2,
                    attempts = $3,
                    last_error = $4,
                    updated_at = NOW()
                WHERE id = $1
                "#,
            )
            .bind(active_batch_id)
            .bind(next_status)
            .bind(next_attempts)
            .bind(truncate_err(&msg))
            .execute(pool)
            .await?;

            Err(BillingSyncError::ProviderRetryable(msg))
        }
    }
}

fn truncate_err(msg: &str) -> String {
    msg.chars().take(1000).collect()
}
