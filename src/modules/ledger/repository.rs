use rust_decimal::Decimal;
use sqlx::{PgPool, Postgres, Transaction, pool};
use uuid::Uuid;

use crate::modules::queue::worker::ClaimedEvent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerPostOuctome {
    Posted {
        entry_id: Uuid,
        total_amount: Decimal,
    },
    AlreadyPosted,
}
#[derive(Debug)]
pub enum LedgerError {
    MissingRateCard { metric_key: String },
    Database(sqlx::Error),
}

impl From<sqlx::Error> for LedgerError {
    fn from(value: sqlx::Error) -> Self {
        Self::Database(value)
    }
}

pub async fn post_usage_event(
    pool: &PgPool,
    item: &ClaimedEvent,
) -> Result<LedgerPostOuctome, LedgerError> {
    let mut tx: Transaction<'_, Postgres> = pool.begin().await?;

    let rate: Option<(Decimal, String)> = sqlx::query_as(
        r#"
        SELECT unit_price, currency
        FROM rate_cards
        WHERE metric_key= $1
            AND active = TRUE
            AND effective_from = $2
            ORDER BY effective_from DESC
            LIMIT 1
        "#,
    )
    .bind(&item.metric_key)
    .bind(item.event_timestamp)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((unit_price, currency)) = rate else {
        return Err(LedgerError::MissingRateCard {
            metric_key: item.metric_key.clone(),
        });
    };

    let total_amount = (item.quantity * unit_price).round_dp(6);
    let entry_id = Uuid::now_v7();

    let inserted: Option<(Uuid,)> = sqlx::query_as(
        r#"
        INSERT INTO ledger_entries (
            id,
            tenant_id, 
            event_id,
            reservation_id,
            entry_type,
            metric_key,
            quantity,
            unit_price,
            total_amount,
            currency,
            event_timestamp
        )
        VALUES ($1, $2, $3, $4, 'USAGE_DEBIT', $5, $6, $7, $8, $9, $10)
        ON CONFLICT (event_id) DO NOTHING
        RETURNING id
    "#,
    )
    .bind(entry_id)
    .bind(item.tenant_id)
    .bind(item.event_id)
    .bind(item.reservation_id)
    .bind(&item.metric_key)
    .bind(item.quantity)
    .bind(unit_price)
    .bind(total_amount)
    .bind(item.event_timestamp)
    .fetch_optional(&mut *tx)
    .await?;

    tx.commit().await?;

    match inserted {
        Some((id,)) => Ok(LedgerPostOuctome::Posted {
            entry_id: id,
            total_amount,
        }),
        None => Ok(LedgerPostOuctome::AlreadyPosted),
    }
}
