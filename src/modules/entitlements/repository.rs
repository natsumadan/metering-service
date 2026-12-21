use crate::{
    error::AppError,
    modules::entitlements::{
        contracts::{
            CheckEntitlementRequest, CheckEntitlementResponse, ReleaseCreditRequest,
            ReservationResponse, ReservationStatus, ReservedCreditRequest, SettleCreditRequest,
        },
        domain::{compute_settlement, validate_non_negative_amount, validate_positive_amount},
    },
};
use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction, pool, query};
use uuid::Uuid;

fn hash_payload<T: Serialize>(payload: &T) -> Result<String, AppError> {
    let bytes = serde_json::to_vec(payload)
        .map_err(|e| AppError::Internal(format!("failed to serialize payload for hash {e}")))?;

    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

async fn find_idempotent_response(
    tx: &mut Transaction<'_, Postgres>,
    tenat_id: Uuid,
    scope: &str,
    idempotency_key: &str,
    request_hash: &str,
) -> Result<Option<(i16, Value)>, AppError> {
    let row: Option<(String, i16, Value)> = sqlx::query_as(
        r#"SELECT request_hash, status_code, response_body 
        FROM idempotency_keys WHERE tenant_id = $1 AND scope = $2 AND idempotency_key = $3 "#,
    )
    .bind(tenat_id)
    .bind(scope)
    .bind(idempotency_key)
    .fetch_optional(&mut **tx)
    .await?;

    match row {
        Some((stored_hash, status_code, body)) => {
            if stored_hash != request_hash {
                return Err(AppError::IdempotencyConflict);
            }
            Ok(Some((status_code, body)))
        }
        None => Ok(None),
    }
}

async fn save_idempotent_response<T: Serialize>(
    tx: &mut Transaction<'_, Postgres>,
    tenat_id: Uuid,
    scope: &str,
    idempotency_key: &str,
    request_hash: &str,
    status_code: i16,
    response: &T,
) -> Result<(), AppError> {
    let body = serde_json::to_value(response)
        .map_err(|e| AppError::Internal(format!("failed to serialize response: {e}")))?;

    sqlx::query(
        r#" INSERT INTO idempotency_keys (id,tenant_id, scope, idempotency_key, request_hash, status_code, response_body)
        VALUES ($1, $2, $3, $4, $5, $6, $7)

    "#,).bind(Uuid::now_v7())
    .bind(tenat_id)
    .bind(scope)
    .bind(idempotency_key)
    .bind(request_hash)
    .bind(status_code)
    .bind(body)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn check_entitlement(
    pool: &PgPool,
    req: CheckEntitlementRequest,
) -> Result<CheckEntitlementResponse, AppError> {
    validate_non_negative_amount(req.estimated_credits, "estimated_credits")
        .map_err(AppError::BadRequest)?;

    let wallet: Option<(Decimal, Decimal)> = sqlx::query_as(
        r#"SELECT available_credits, overdraft_lits FROM wallets WHERE tenant_id = $1"#,
    )
    .bind(req.tenant_id)
    .fetch_optional(pool)
    .await?;
    let (available, overdraft) = match wallet {
        Some(w) => w,
        None => {
            return Err(AppError::NotFound(format!(
                "wallet for tenant {}",
                req.tenant_id
            )));
        }
    };

    let effective_limits = available + overdraft;
    let allowed = effective_limits >= req.estimated_credits;

    Ok(CheckEntitlementResponse {
        allowed,
        available_credits: available,
        effective_limit_credits: effective_limits,
        reason: if allowed {
            None
        } else {
            Some("insufficient credits including overdraft".to_string())
        },
    })
}

pub async fn reserve_credits(
    pool: &PgPool,
    idempotency_key: &str,
    default_ttl_secs: u64,
    req: ReservedCreditRequest,
) -> Result<(u16, Value), AppError> {
    if req.feature_key.trim().is_empty() {
        return Err(AppError::BadRequest(
            "feature_key can't be empty".to_string(),
        ));
    }
    validate_positive_amount(req.max_credits, "max_credits").map_err(AppError::BadRequest)?;

    let scope = "entitlements.reserve";
    let req_hash = hash_payload(&req)?;

    let mut tx = pool.begin().await?;

    if let Some((status_code, body)) =
        find_idempotent_response(&mut tx, req.tenant_id, scope, idempotency_key, &req_hash).await?
    {
        tx.commit().await?;
        return Ok((status_code as u16, body));
    }

    let wallet: Option<(Uuid, Decimal, Decimal, Decimal)> = sqlx::query_as(
        r#"
        SELECT id, available_credits, reserve_credits, overdraft_limit
        FROM wallets
        WHERE tenant_id = $1
        FOR UPDATE
        "#,
    )
    .bind(req.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (wallet_id, available, reserved, overdraft) = match wallet {
        Some(w) => w,
        None => {
            return Err(AppError::NotFound(format!(
                "wallet for tenant {}",
                req.tenant_id
            )));
        }
    };

    let effective_limit = available + overdraft;
    if effective_limit < req.max_credits {
        return Err(AppError::InsufficientCredits {
            required: req.max_credits.to_string(),
            available: effective_limit.to_string(),
        });
    }
    let new_available = available - req.max_credits;
    let new_reserved = reserved + req.max_credits;

    sqlx::query(
        r#"
        UPDATE wallets SET 
        available_credits = $1,
        reserved_credits = $2,
        version = version + 1,
        updated_at = NOW()
        where id = $3
        "#,
    )
    .bind(new_available)
    .bind(new_reserved)
    .bind(wallet_id)
    .execute(&mut *tx)
    .await?;

    let ttl_secs = req.ttl_seconds.unwrap_or(default_ttl_secs).max(1) as i64;
    let expires_at: DateTime<Utc> = Utc::now() + Duration::seconds(ttl_secs);
    let reservation_id = req.reservation_id.unwrap_or(Uuid::now_v7());
    sqlx::query(
        r#"
        INSERT INTO reservations (
            id, wallet_id, tenant_id, feature_key, status, reserved_credits, expires_at
        )
        VALUES ($1, $2, $3, $4, 'RESERVED', $5, $6)
        "#,
    )
    .bind(reservation_id)
    .bind(wallet_id)
    .bind(req.tenant_id)
    .bind(req.feature_key.trim())
    .bind(req.max_credits)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;

    let resp = ReservationResponse {
        reservation_id,
        tenant_id: req.tenant_id,
        feature_key: req.feature_key.trim().to_string(),
        status: ReservationStatus::Reserved,
        reserved_credits: req.max_credits,
        settled_credits: None,
        available_credits: new_available,
        reserved_pool_credits: new_reserved,
        expires_at,
    };

    save_idempotent_response(
        &mut tx,
        req.tenant_id,
        scope,
        idempotency_key,
        &req_hash,
        201,
        &resp,
    )
    .await?;

    let body = serde_json::to_value(&resp)
        .map_err(|e| AppError::Internal(format!("failed to serialze response: {e}")))?;

    tx.commit().await?;
    Ok((201, body))
}

pub async fn settle_credits(
    pool: &PgPool,
    idempotency_key: &str,
    req: SettleCreditRequest,
) -> Result<(u16, Value), AppError> {
    validate_non_negative_amount(req.actual_credits, "actual_credits")
        .map_err(AppError::BadRequest)?;

    let scope = "entitlements.settle";
    let req_hash = hash_payload(&req)?;

    let mut tx = pool.begin().await?;

    if let Some((status_code, body)) =
        find_idempotent_response(&mut tx, req.tenant_id, scope, idempotency_key, &req_hash).await?
    {
        tx.commit().await?;
        return Ok((status_code as u16, body));
    }

    let res_row: Option<(Uuid, String, Decimal, DateTime<Utc>, String)> = sqlx::query_as(
        r#"
        SELECT wallet_id, feature_key, reserved_credits, expires_at, status
        FROM reservations
        WHERE id = $1 AND tenant_id = $2
        FOR UPDATE
        "#,
    )
    .bind(req.reservation_id)
    .bind(req.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (wallet_id, feature_key, reserved_credits, expires_at, status_str) = match res_row {
        Some(r) => r,
        None => {
            return Err(AppError::NotFound(format!(
                "reservation {} for tenant {}",
                req.reservation_id, req.tenant_id
            )));
        }
    };

    if status_str != "RESERVED" {
        return Err(AppError::Conflict(format!(
            "cannot settle reservation in status {status_str}"
        )));
    }

    let delta =
        compute_settlement(reserved_credits, req.actual_credits).map_err(AppError::BadRequest)?;

    let wallet: (Decimal, Decimal) = sqlx::query_as(
        r#"
        SELECT available_credits, reserved_credits
        FROM wallets
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(wallet_id)
    .fetch_one(&mut *tx)
    .await?;

    let new_available = wallet.0 + delta.released_to_available;
    let new_reserved = (wallet.1 + delta.reserved_pool_delta).max(Decimal::ZERO);

    sqlx::query(
        r#"
        UPDATE wallets
        SET available_credits = $1,
            reserved_credits = $2,
            version = version + 1,
            updated_at = NOW()
        WHERE id = $3
        "#,
    )
    .bind(new_available)
    .bind(new_reserved)
    .bind(wallet_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE reservations
        SET status = 'SETTLED',
            settled_credits = $1,
            updated_at = NOW()
        WHERE id = $2
        "#,
    )
    .bind(delta.settled_credits)
    .bind(req.reservation_id)
    .execute(&mut *tx)
    .await?;

    let resp = ReservationResponse {
        reservation_id: req.reservation_id,
        tenant_id: req.tenant_id,
        feature_key,
        status: ReservationStatus::Settled,
        reserved_credits,
        settled_credits: Some(delta.settled_credits),
        available_credits: new_available,
        reserved_pool_credits: new_reserved,
        expires_at,
    };

    save_idempotent_response(
        &mut tx,
        req.tenant_id,
        scope,
        idempotency_key,
        &req_hash,
        200,
        &resp,
    )
    .await?;

    let body = serde_json::to_value(&resp)
        .map_err(|e| AppError::Internal(format!("failed to serialize response: {e}")))?;

    tx.commit().await?;
    Ok((200, body))
}

pub async fn release_credits(
    pool: &PgPool,
    idempotency_key: &str,
    req: ReleaseCreditRequest,
) -> Result<(u16, Value), AppError> {
    let scope = "entitlements.release";
    let req_hash = hash_payload(&req)?;

    let mut tx = pool.begin().await?;

    if let Some((status_code, body)) =
        find_idempotent_response(&mut tx, req.tenant_id, scope, idempotency_key, &req_hash).await?
    {
        tx.commit().await?;
        return Ok((status_code as u16, body));
    }

    let res_row: Option<(Uuid, String, Decimal, DateTime<Utc>, String)> = sqlx::query_as(
        r#"
        SELECT wallet_id, feature_key, reserved_credits, expires_at, status
        FROM reservations
        WHERE id = $1 AND tenant_id = $2
        FOR UPDATE
        "#,
    )
    .bind(req.reservation_id)
    .bind(req.tenant_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (wallet_id, feature_key, reserved_credits, expires_at, status_str) = match res_row {
        Some(r) => r,
        None => {
            return Err(AppError::NotFound(format!(
                "reservation {} for tenant {}",
                req.reservation_id, req.tenant_id
            )));
        }
    };

    if status_str != "RESERVED" {
        return Err(AppError::Conflict(format!(
            "cannot release reservation in status {status_str}"
        )));
    }

    let wallet: (Decimal, Decimal) = sqlx::query_as(
        r#"
        SELECT available_credits, reserved_credits
        FROM wallets
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(wallet_id)
    .fetch_one(&mut *tx)
    .await?;

    let new_available = wallet.0 + reserved_credits;
    let new_reserved = (wallet.1 - reserved_credits).max(Decimal::ZERO);

    sqlx::query(
        r#"
        UPDATE wallets
        SET available_credits = $1,
            reserved_credits = $2,
            version = version + 1,
            updated_at = NOW()
        WHERE id = $3
        "#,
    )
    .bind(new_available)
    .bind(new_reserved)
    .bind(wallet_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE reservations
        SET status = 'RELEASED',
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(req.reservation_id)
    .execute(&mut *tx)
    .await?;

    let resp = ReservationResponse {
        reservation_id: req.reservation_id,
        tenant_id: req.tenant_id,
        feature_key,
        status: ReservationStatus::Released,
        reserved_credits,
        settled_credits: None,
        available_credits: new_available,
        reserved_pool_credits: new_reserved,
        expires_at,
    };

    save_idempotent_response(
        &mut tx,
        req.tenant_id,
        scope,
        idempotency_key,
        &req_hash,
        200,
        &resp,
    )
    .await?;

    let body = serde_json::to_value(&resp)
        .map_err(|e| AppError::Internal(format!("failed to serialize response: {e}")))?;

    tx.commit().await?;
    Ok((200, body))
}

/// Reclaims abandoned `RESERVED` holds whose `expires_at` has passed.
pub async fn expire_stale_reservations(pool: &PgPool) -> Result<usize, AppError> {
    let mut tx = pool.begin().await?;

    let expired_rows: Vec<(Uuid, Uuid, Decimal)> = sqlx::query_as(
        r#"
        SELECT id, wallet_id, reserved_credits
        FROM reservations
        WHERE status = 'RESERVED' AND expires_at <= NOW()
        FOR UPDATE SKIP LOCKED
        LIMIT 100
        "#,
    )
    .fetch_all(&mut *tx)
    .await?;

    let count = expired_rows.len();
    for (res_id, wallet_id, held_amount) in expired_rows {
        sqlx::query(
            r#"
            UPDATE wallets
            SET available_credits = available_credits + $1,
                reserved_credits = GREATEST(reserved_credits - $1, 0),
                version = version + 1,
                updated_at = NOW()
            WHERE id = $2
            "#,
        )
        .bind(held_amount)
        .bind(wallet_id)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            UPDATE reservations
            SET status = 'EXPIRED',
                updated_at = NOW()
            WHERE id = $1
            "#,
        )
        .bind(res_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(count)
}
