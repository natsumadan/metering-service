use axum::async_trait;
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct BillingSyncConfig {
    pub provider: String,
    pub max_attempts: i32,
    pub max_entries_per_batch: i64,
}

#[derive(Debug, Clone)]
pub struct SyncWindow {
    pub tenant_id: Uuid,
    pub provider_customer_id: String,
    pub meter_event_name: String,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub idempotenct_key: String,
    pub entry_ids: Vec<Uuid>,
    pub total_quantity: Decimal,
    pub total_amount: Decimal,
    pub currency: String,
}
#[derive(Debug, Clone)]
pub struct ProviderSyncReceipt {
    pub provider_bacth_id: String,
}

pub enum BillingProviderError {
    Retryable(String),
    Permanent(String),
}

#[async_trait]
pub trait BillingProvider: Send + Sync {
    async fn sync_window(
        &self,
        window: &SyncWindow,
    ) -> Result<ProviderSyncReceipt, BillingProviderError>;
}
