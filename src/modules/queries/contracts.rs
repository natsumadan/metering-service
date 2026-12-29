use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct TenantEventsQuery {
    pub tenant_id: Uuid,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct TenantQuery {
    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize, FromRow)]
pub struct QueueSummary {
    pub pending: i64,
    pub processing: i64,
    pub processed: i64,
    pub failed: i64,
    pub oldest_pending_age_secs: Option<f64>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct EventAuditRow {
    pub event_id: Uuid,
    pub idempotency_key: String,
    pub metric_key: String,
    pub quantity: Decimal,
    pub outbox_status: Option<String>,
    pub outbox_attempts: Option<i32>,
    pub outbox_last_error: Option<String>,
    pub ledger_amount: Option<Decimal>,
    pub synced_batch_id: Option<Uuid>,
    pub ingested_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct BillingBatchRow {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub provider: String,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub entry_count: i32,
    pub total_quantity: Decimal,
    pub total_amount: Decimal,
    pub currency: String,
    pub status: String,
    pub provider_batch_id: Option<String>,
    pub last_error: Option<String>,
    pub attempts: i32,
    pub synced_at: Option<DateTime<Utc>>,
}
