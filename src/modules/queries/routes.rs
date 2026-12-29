use axum::{
    Json,
    extract::{Query, State},
};

use crate::{
    error::AppError,
    modules::queries::{
        contracts::{BillingBatchRow, EventAuditRow, QueueSummary, TenantEventsQuery, TenantQuery},
        repository,
    },
    state::AppState,
};

pub async fn queue_summary(State(state): State<AppState>) -> Result<Json<QueueSummary>, AppError> {
    let summary = repository::get_queue_summary(&state.db)
        .await
        .map_err(|e| AppError::Internal(format!("queue summary query failed: {e}")))?;

    Ok(Json(summary))
}

pub async fn list_events(
    State(state): State<AppState>,
    Query(params): Query<TenantEventsQuery>,
) -> Result<Json<Vec<EventAuditRow>>, AppError> {
    let limit = params.limit.unwrap_or(50).clamp(1, 200);

    let rows = repository::list_tenant_events(&state.db, params.tenant_id, limit)
        .await
        .map_err(|e| AppError::Internal(format!("events query failed: {e}")))?;

    Ok(Json(rows))
}

pub async fn list_billing_batches(
    State(state): State<AppState>,
    Query(params): Query<TenantQuery>,
) -> Result<Json<Vec<BillingBatchRow>>, AppError> {
    let rows = repository::list_billing_batches(&state.db, params.tenant_id)
        .await
        .map_err(|e| AppError::Internal(format!("billing batches query failed: {e}")))?;

    Ok(Json(rows))
}
