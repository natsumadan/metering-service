use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EventStatus {
    Pending,
    Processing,
    Processed,
    Failed,
}

impl EventStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Failed => "FAILED",
            Self::Processed => "PROCESSED",
            Self::Processing => "PROCESSING",
            Self::Pending => "PENDING",
        }
    }

    pub fn from_db(s: &str) -> Result<Self, String> {
        match s {
            "PROCESSED" => Ok(Self::Processed),
            "PENDING" => Ok(Self::Pending),
            "FAILED" => Ok(Self::Failed),
            "PROCESSING" => Ok(Self::Processing),
            other => Err(format!("unknow events status {other}")),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IngestionOutcome {
    Accepted,
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
pub struct IngestionEventRequest {
    // will be sent by the callers of the evnt endpoint
    pub event_id: Option<Uuid>,
    pub tenant_id: Uuid,
    pub metric_key: String,
    pub quantity: Decimal,
    pub reservation_id: Option<Uuid>,
    pub event_timestamp: DateTime<Utc>,
    pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
pub struct IngestionEventResponse {
    // will be returned to the callers
    pub event_id: Uuid,
    pub tenant_id: Uuid,
    pub outcome: IngestionOutcome,
    pub status: EventStatus,
    pub ingested_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct BatchIngestionRequest {
    pub events: Vec<IngestionEventRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
pub struct BatchEventResult {
    pub index: usize,
    pub event_id: Option<Uuid>,
    pub outcome: IngestionOutcome,
    pub status: EventStatus,
    pub ingested_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageEventRecord {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub idempotency_key: String,
    pub request_hash: String,
    pub metric_key: String,
    pub quantity: Decimal,
    pub reservation_id: Option<Uuid>,
    pub payload: Value,
    pub event_timestamp: DateTime<Utc>,
    pub ingested_at: DateTime<Utc>,
}
