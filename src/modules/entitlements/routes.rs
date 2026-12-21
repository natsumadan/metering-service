use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::Value;

use crate::{
    error::AppError,
    modules::entitlements::{
        contracts::{
            CheckEntitlementRequest, CheckEntitlementResponse, ReleaseCreditRequest,
            ReservedCreditRequest, SettleCreditRequest,
        },
        repository::{check_entitlement, release_credits, reserve_credits, settle_credits},
    },
    state::{self, AppState},
};

fn extract_idemptotency_key(headers: &HeaderMap) -> Result<String, AppError> {
    let raw = headers
        .get("Idempotency-Key")
        .or_else(|| headers.get("idempotency_key"))
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match raw {
        Some(key) if key.len() <= 128 => Ok(key.to_string()),
        Some(_) => Err(AppError::BadRequest(
            "Idempotency-key must be 128 character of fewer".to_string(),
        )),
        None => Err(AppError::BadRequest(
            "missing required Idempotency-Key Header".to_string(),
        )),
    }
}

fn json_with_status(status_code: u16, body: Value) -> Result<Response, AppError> {
    let status = StatusCode::from_u16(status_code)
        .map_err(|_| AppError::Internal(format!("invalid HTTP status code: {status_code}")))?;

    Ok((status, Json(body)).into_response())
}

pub async fn check(
    State(state): State<AppState>,
    Json(req): Json<CheckEntitlementRequest>,
) -> Result<Json<CheckEntitlementResponse>, AppError> {
    let resp = check_entitlement(&state.db, req).await?;
    Ok(Json(resp))
}
pub async fn reserve(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ReservedCreditRequest>,
) -> Result<Response, AppError> {
    let idemp_key = extract_idemptotency_key(&headers)?;
    let (status_code, body) = reserve_credits(
        &state.db,
        &idemp_key,
        state.config.default_reservation_ttl_secs,
        req,
    )
    .await?;
    json_with_status(status_code, body)
}

pub async fn settle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SettleCreditRequest>,
) -> Result<Response, AppError> {
    let idemp_key = extract_idemptotency_key(&headers)?;
    let (status_code, body) = settle_credits(&state.db, &idemp_key, req).await?;
    json_with_status(status_code, body)
}

pub async fn release(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ReleaseCreditRequest>,
) -> Result<Response, AppError> {
    let idemp_key = extract_idemptotency_key(&headers)?;
    let (status_code, body) = release_credits(&state.db, &idemp_key, req).await?;
    json_with_status(status_code, body)
}
