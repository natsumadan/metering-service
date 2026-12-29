use std::time::Duration;

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use sqlx::{PgPool, Postgres, Transaction};
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use uuid::Uuid;

use crate::modules::{
    ingestion::contracts::EventStatus,
    ledger::repository::{LedgerError, LedgerPostOuctome, post_usage_event},
};

#[derive(Debug, Clone)]
pub struct WorkerConfig {
    pub worker_id: String,
    pub batch_size: i64,
    pub lease_duration_secs: i64,
    pub max_attempts: i32,
    pub base_backoff_secs: u64,
    pub max_backoff_secs: u64,
    pub idle_poll_interval: Duration,
}

#[derive(Debug, Clone)]
pub struct ClaimedEvent {
    pub outbox_id: Uuid,
    pub event_id: Uuid,
    pub attempts: i32,
    pub tenant_id: Uuid,
    pub metric_key: String,
    pub quantity: Decimal,
    pub reservation_id: Option<Uuid>,
    pub event_timestamp: DateTime<Utc>,
    pub payload: Value,
}

pub enum DispatchResult {
    Processed,
    Retryable(String),
    PermanentFailure(String),
}

pub async fn run(pool: PgPool, config: WorkerConfig, shutdown: CancellationToken) {
    info!(
        worker_id = %config.worker_id,
        batch_size = config.batch_size,
        max_attempts = config.max_attempts,
        "starting outbox worker"
    );

    loop {
        if shutdown.is_cancelled() {
            info!(worker_id = %config.worker_id, "shutdown requested, stopping outbox worker");
            break;
        }

        match claim_batch(&pool, &config).await {
            Ok(batch) if batch.is_empty() => {
                tokio::select! {
                    _ = shutdown.cancelled() =>{
                        info!(worker_id = %config.worker_id, "shutdown during idle state");
                        break;
                    }
                    _ = sleep(config.idle_poll_interval) => {}
                }
            }
            Ok(batch) => {
                for item in batch {
                    if shutdown.is_cancelled() {
                        warn!(
                            worker_id = %config.worker_id,
                            outbox_id = %item.outbox_id,
                            "shutdown mid-batch: leases will expire for reclaim"
                        );
                        break;
                    }

                    let outcome = dispatch_to_ledger(&pool, &item).await;
                    if let Err(err) = finalize_item(&pool, &config, &item, outcome).await {
                        error!(
                            worker_id = %config.worker_id,
                            outbox_id = %item.outbox_id,
                            event_id = %item.event_id,
                            error = %err,
                            "failed to finalize outbox event"
                        );
                    }
                }
            }

            Err(err) => {
                error!(
                    worker_id = %config.worker_id,
                    error = %err,
                    "faield to claim outbox batch"
                );
                tokio::select! {
                    _ = shutdown.cancelled() => break,
                    _ = sleep(config.idle_poll_interval)=> {}
                }
            }
        }
    }
}

async fn claim_batch(
    pool: &PgPool,
    config: &WorkerConfig,
) -> Result<Vec<ClaimedEvent>, sqlx::Error> {
    let mut tx: Transaction<'_, Postgres> = pool.begin().await?;

    let claimed_ids: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
        r#"
        WITH candidates AS ( SELECT id, event_id, attempts 
        FROM outbox_events
        WHERE (status = 'PENDING' AND next_attempts_at <= NOW())
            OR (status = 'PROCESSING' AND locked_util IS NOT NULL AND locked_unitil <= NOW())
        ORDER BY next_attempts_at ASC, id ASC
        FOR UPDATE SKIP LOCKED
        LIMIT $1 
        "#,
    )
    .bind(config.batch_size)
    .bind(EventStatus::Processing.as_str())
    .bind(&config.worker_id)
    .bind(config.lease_duration_secs as f64)
    .fetch_all(&mut *tx)
    .await?;

    if claimed_ids.is_empty() {
        tx.commit().await?;
        return Ok(Vec::new());
    }

    let outbox_ids: Vec<Uuid> = claimed_ids.iter().map(|(id, _, _)| *id).collect();

    let rows: Vec<(
        Uuid,
        Uuid,
        i32,
        Uuid,
        String,
        Decimal,
        Option<Uuid>,
        DateTime<Utc>,
        Value,
    )> = sqlx::query_as(
        r#"
        SELECT
            o.id,
            u.id,
            o.attempts,
            u.tenant_id,
            u.metric_key,
            u.quantity,
            u.reservation_id,
            u.event_timestamp,
            u.payload
        FROM outbox_events o
        INNER JOIN usage_events u ON u.id = o.event_id
        WHERE o.id = ANY($1)
        ORDER BY o.next_attempt_at ASC, o.id ASC
        "#,
    )
    .bind(&outbox_ids)
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(rows
        .into_iter()
        .map(
            |(
                outbox_id,
                event_id,
                attempts,
                tenant_id,
                metric_key,
                quantity,
                reservation_id,
                event_timestamp,
                payload,
            )| ClaimedEvent {
                outbox_id,
                event_id,
                attempts,
                tenant_id,
                metric_key,
                quantity,
                reservation_id,
                event_timestamp,
                payload,
            },
        )
        .collect())
}

async fn dispatch_to_ledger(_pool: &PgPool, _item: &ClaimedEvent) -> DispatchResult {
    match post_usage_event(_pool, _item).await {
        Ok(LedgerPostOuctome::Posted { .. }) | Ok(LedgerPostOuctome::AlreadyPosted) => {
            DispatchResult::Processed
        }
        Err(LedgerError::MissingRateCard { metric_key }) => DispatchResult::PermanentFailure(
            format!("no active rate card for the metrric {metric_key}"),
        ),
        Err(LedgerError::Database(err)) => {
            DispatchResult::Retryable(format!("ledger database error: {err}"))
        }
    }
}

async fn finalize_item(
    pool: &PgPool,
    config: &WorkerConfig,
    item: &ClaimedEvent,
    outcome: DispatchResult,
) -> Result<(), sqlx::Error> {
    match outcome {
        DispatchResult::Processed => {
            sqlx::query(
                r#"
                UPDATE outbox_events
                SET status = $2,
                    locked_unitil = NULL, 
                    worker_id = NULL,
                    last_error = NULL, 
                    processed_at = NOW(),
                    updated_at = NOW()
                    WHERE id = $1
                "#,
            )
            .bind(item.outbox_id)
            .bind(EventStatus::Processed.as_str())
            .execute(pool)
            .await?;
        }
        DispatchResult::PermanentFailure(reason) => {
            let next_attempts = item.attempts + 1;
            sqlx::query(
                r#"
                UPDATE outbox_events
                SET status = $2,
                attempts = $3,
                locked_unitil = NULL, 
                worker_id = NULL, 
                last_error= $4, 
                updated_at = NOW()
                WHERE id=$1
                "#,
            )
            .bind(item.outbox_id)
            .bind(EventStatus::Failed.as_str())
            .bind(next_attempts)
            .bind(truncate_error(&reason))
            .execute(pool)
            .await?;
        }

        DispatchResult::Retryable(reason) => {
            let next_attempts = item.attempts + 1;
            let is_exhausted = next_attempts >= config.max_attempts;
            let status = if is_exhausted {
                EventStatus::Failed.as_str()
            } else {
                EventStatus::Pending.as_str()
            };
            let backoff_secs = compute_backoff_secs(
                next_attempts,
                config.base_backoff_secs,
                config.max_backoff_secs,
            ) as f64;

            sqlx::query(
                r#"
                UPDATE outbox_events
                SET status = $2,
                    attempts = $3, 
                    next_attempt_at = NOW() + make_interval(secs=>$4), 
                    locked_unitil = NULL,
                    worker_id = NULL,
                    last_error = $5,
                    updated_at = NOW()
                WHERE id = $1
                "#,
            )
            .bind(item.outbox_id)
            .bind(status)
            .bind(next_attempts)
            .bind(backoff_secs)
            .bind(truncate_error(&reason))
            .execute(pool)
            .await?;
        }
    }

    Ok(())
}

fn compute_backoff_secs(attempts: i32, base_secs: u64, max_secs: u64) -> u64 {
    let shift = (attempts.max(1) - 1).min(30) as u32;
    let factor = 1u64.checked_shl(shift).unwrap_or(u64::MAX);
    let raw = base_secs.saturating_mul(factor).min(max_secs);
    let jitter = (Uuid::new_v4().as_bytes()[0] % 5) as u64;
    raw.saturating_add(jitter).min(max_secs)
}
fn truncate_error(msg: &str) -> String {
    msg.chars().take(1000).collect()
}
