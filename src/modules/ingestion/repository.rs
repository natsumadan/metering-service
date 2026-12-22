use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    error::AppError,
    modules::ingestion::contracts::{EventStatus, IngestionEventRequest, IngestionOutcome},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEventResult {
    pub event_id: Uuid,
    pub outcome: IngestionOutcome,
    pub status: EventStatus,
    pub ingested_at: DateTime<Utc>,
}
#[derive(Debug)]
pub enum IngestionRepoError {
    Conflict { existing_event_id: Uuid },
    InvalidStatus(String),
    DataBase(sqlx::Error),
}

impl From<sqlx::Error> for IngestionRepoError {
    fn from(err: sqlx::Error) -> Self {
        Self::DataBase(err)
    }
}

pub async fn process_event(
    pool: &PgPool,
    idempotency_key: &str,
    request_hash: &str,
    req: &IngestionEventRequest,
) -> Result<ProcessEventResult, IngestionRepoError> {
    let mut tx = pool.begin().await?;

    let candidate_event_id = req.event_id.unwrap_or_else(Uuid::now_v7);
    let metric_key = req.metric_key.trim();
    let inserted: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
        r#"
        INSERT INTO usage_events (
            id,
            tenant_id,
            idempotency_key,
            request_hash,
            metric_key,
            quantity,
            reservation_id,
            payload,
            event_timestamp)
            VALUES ($1, $2, $3, $4,$5,$6,$7,$8, $9)
            ON CONFLICT (tenant_id, idempotency_key) DO NOTHING 
            RETURNING id, ingested_at
        "#,
    )
    .bind(candidate_event_id)
    .bind(req.tenant_id)
    .bind(idempotency_key)
    .bind(request_hash)
    .bind(metric_key)
    .bind(req.quantity)
    .bind(req.reservation_id)
    .bind(&req.payload)
    .bind(req.event_timestamp)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some((event_id, ingested_at)) = inserted {
        enqueue_outbox(&mut tx, event_id).await?;
        tx.commit().await?;
        return Ok(ProcessEventResult {
            event_id,
            outcome: IngestionOutcome::Accepted,
            status: EventStatus::Pending,
            ingested_at,
        });
    }

    let existing: Option<(Uuid, String, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        r#"
            SELECT
            u.id,
            u.request_hash,
            u.ingested_at,
            o.status
            FROM usage_events u
            LEFT JOIN outbox_events o ON o.event_id = u.id 
            WHERE u.tenant_id = $1
            AND u.idempotency_key = $2 
            "#,
    )
    .bind(req.tenant_id)
    .bind(idempotency_key)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((existing_id, existing_hash, ingested_at, status_raw)) = existing else {
        return Err(IngestionRepoError::DataBase(sqlx::Error::RowNotFound));
    };
    if existing_hash != request_hash {
        return Err(IngestionRepoError::Conflict {
            existing_event_id: existing_id,
        });
    }
    let status = match status_raw.as_deref() {
        Some(raw) => EventStatus::from_db(raw).map_err(IngestionRepoError::InvalidStatus)?,
        None => EventStatus::Pending,
    };

    tx.commit().await?;

    Ok(ProcessEventResult {
        event_id: existing_id,
        outcome: IngestionOutcome::Duplicate,
        status,
        ingested_at,
    })
}

async fn enqueue_outbox(
    tx: &mut Transaction<'_, Postgres>,
    event_id: Uuid,
) -> Result<(), IngestionRepoError> {
    let outbox_id = Uuid::now_v7();
    sqlx::query(
        r#"
        INSERT INTO outbox_events (
        id, event_id, status, attempts, next_attempt_at
        ) VALUES ($1, $2, $3, 0, NOW())
         ON CONFLICT (event_id) DO NOTHING
        "#,
    )
    .bind(outbox_id)
    .bind(event_id)
    .bind(EventStatus::Pending.as_str())
    .execute(&mut **tx)
    .await?;

    Ok(())
}

impl From<IngestionRepoError> for AppError {
    fn from(err: IngestionRepoError) -> Self {
        match err {
            IngestionRepoError::Conflict { existing_event_id } => AppError::Conflict(format!(
                "idempotency_key reused with a different request payload (existing event_id: {existing_event_id})"
            )),
            IngestionRepoError::InvalidStatus(status) => {
                AppError::Internal(format!("invalid outbox status in database:{status}"))
            }
            IngestionRepoError::DataBase(db_err) => {
                AppError::Internal(format!("database error during event ingestion: {db_err}"))
            }
        }
    }
}
