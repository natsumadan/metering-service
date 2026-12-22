use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReservationStatus {
    Reserved,
    Settled,
    Released,
    Expired,
}

impl ReservationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "RESERVED",
            Self::Expired => "EXPIRED",
            Self::Released => "RELEASED",
            Self::Settled => "SETTLED",
        }
    }

    pub fn from_db(s: &str) -> Result<Self, String> {
        match s {
            "RESERVED" => Ok(Self::Reserved),
            "EXPIRED" => Ok(Self::Expired),
            "RELEASED" => Ok(Self::Released),
            "SETTLED" => Ok(Self::Settled),
            other => Err(format!("unknown reservation status: {other}")),
        }
    }
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct CheckEntitlementRequest {
    pub tenant_id: Uuid,
    pub feature_key: String,
    pub estimated_credits: Decimal,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CheckEntitlementResponse {
    pub allowed: bool,
    pub available_credits: Decimal,
    pub effective_limit_credits: Decimal,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct ReservedCreditRequest {
    pub tenant_id: Uuid,
    pub reservation_id: Option<Uuid>,
    pub feature_key: String,
    pub max_credits: Decimal,
    pub ttl_seconds: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct ReservationResponse {
    pub reservation_id: Uuid,
    pub tenant_id: Uuid,
    pub feature_key: String,
    pub status: ReservationStatus,
    pub reserved_credits: Decimal,
    pub settled_credits: Option<Decimal>,
    pub available_credits: Decimal,
    pub reserved_pool_credits: Decimal,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct SettleCreditRequest {
    pub tenant_id: Uuid,
    pub reservation_id: Uuid,
    pub actual_credits: Decimal,
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct ReleaseCreditRequest {
    pub tenant_id: Uuid,
    pub reservation_id: Uuid,
    pub reason: Option<String>,
}
