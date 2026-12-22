use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    error::AppError,
    modules::ingestion::{
        contracts::{IngestionEventRequest, IngestionEventResponse, IngestionOutcome},
        repository::{ProcessEventResult, process_event},
    },
    state::AppState,
};

#[derive(Serialize)]
struct CanonicalEventHashInput<'a> {
    tenant_id: Uuid,
    metric_key: &'a str,
    quantity: String,
    reservation_id: Option<Uuid>,
    event_timestamp: DateTime<Utc>,
    payload: Value,
}

fn validate_event(req: &IngestionEventRequest) -> Result<(), AppError> {
    if req.quantity <= Decimal::ZERO {
        Err(AppError::BadRequest(
            "event quantity can't be negative or zero".to_string(),
        ))?;
    }
    if req.metric_key.trim().is_empty() {
        Err(AppError::BadRequest(
            "request event metric key size can't be null".to_string(),
        ))?;
    }
    if req.event_timestamp > Utc::now() + chrono::Duration::minutes(5) {
        Err(AppError::BadRequest(
            "event timestamp is breaking the window policy".to_string(),
        ))?;
    }
    if req.payload.is_null() {
        Err(AppError::BadRequest("Payload can't be null".to_string()))?;
    }
    Ok(())
}

fn compute_request_hash(req: &IngestionEventRequest) -> Result<String, AppError> {
    let canonical_input = CanonicalEventHashInput {
        tenant_id: req.tenant_id,
        metric_key: req.metric_key.trim(),
        quantity: normalize_decimal(req.quantity),
        reservation_id: req.reservation_id,
        event_timestamp: req.event_timestamp,
        payload: canonicalize_json(&req.payload),
    };

    let bytes = serde_json::to_vec(&canonical_input)
        .map_err(|e| AppError::Internal(format!("failed to serialze request for hashing: {e}")))?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02}")).collect())
}

fn canonicalize_json(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let mut sorted = Map::new();
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();

            for key in keys {
                if let Some(v) = map.get(key) {
                    sorted.insert(key.clone(), canonicalize_json(v));
                }
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_json).collect()),
        other => other.clone(),
    }
}
fn normalize_decimal(quantity: Decimal) -> String {
    let normalized = quantity.normalize();
    if normalized.is_zero() {
        "0".to_string()
    } else {
        normalized.to_string()
    }
}
fn extract_idempotency_key(headers: &HeaderMap) -> Result<String, AppError> {
    let raw = headers
        .get("Idempotency-Key")
        .or_else(|| headers.get("idempotency-key"))
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    match raw {
        Some(key) if key.len() <= 128 => Ok(key.to_string()),
        Some(_) => Err(AppError::BadRequest(
            "Idempotency-key must be 128 character or fewer".to_string(),
        )),
        None => Err(AppError::BadRequest(
            "missing required Idempotency-Key Header".to_string(),
        )),
    }
}

fn to_response(tenant_id: Uuid, result: ProcessEventResult) -> IngestionEventResponse {
    IngestionEventResponse {
        event_id: result.event_id,
        tenant_id,
        outcome: result.outcome,
        status: result.status,
        ingested_at: result.ingested_at,
    }
}
pub async fn events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<IngestionEventRequest>,
) -> Result<Response, AppError> {
    let idemp_key = extract_idempotency_key(&headers)?;
    validate_event(&req)?;
    // Computing the request hash before transaction call
    let request_hash = compute_request_hash(&req)?;

    // Process_event main funcation will be called after this
    let result = process_event(&state.db, &idemp_key, &request_hash, &req)
        .await
        .map_err(AppError::from)?;

    let status_code = match result.outcome {
        IngestionOutcome::Accepted => StatusCode::ACCEPTED,
        IngestionOutcome::Duplicate => StatusCode::OK,
    };

    let body = to_response(req.tenant_id, result);
    Ok((status_code, Json(body)).into_response())
    // Json response after this
    //json_with_status(status_code, body)
}
