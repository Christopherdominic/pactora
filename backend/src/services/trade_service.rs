//! Database access for trades.
//!
//! Status changes are intentionally *not* exposed here yet. In Pactora, a
//! trade only becomes FUNDED / SHIPPED / COMPLETED because something happened
//! on-chain (a signed escrow-contract call). The planned flow is: the backend
//! observes the contract's `StatusChanged` events and records them, rather
//! than trusting a client that says "this trade is funded". Adding a PATCH
//! endpoint that sets status directly would be exactly the kind of insecure
//! shortcut we want to avoid.

use sqlx::PgPool;
use uuid::Uuid;

use crate::errors::{AppError, AppResult};
use crate::models::trade::{NewTrade, Trade, TradeStatus};

/// Column list as a macro so it can be spliced into `concat!` and every query
/// stays a compile-time `&'static str` (sqlx 0.9 rejects runtime-built SQL).
macro_rules! trade_columns {
    () => {
        "id, buyer_id, seller_id, description, amount, asset, network, \
         status, delivery_deadline, created_at, updated_at"
    };
}

pub async fn create(db: &PgPool, new: &NewTrade) -> AppResult<Trade> {
    let sql = concat!(
        "INSERT INTO trades (buyer_id, seller_id, description, amount, asset, network, delivery_deadline) \
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING ",
        trade_columns!()
    );
    let trade = sqlx::query_as::<_, Trade>(sql)
        .bind(&new.buyer_id)
        .bind(&new.seller_id)
        .bind(&new.description)
        .bind(new.amount)
        .bind(&new.asset)
        .bind(&new.network)
        .bind(new.delivery_deadline)
        .fetch_one(db)
        .await?;
    Ok(trade)
}

pub async fn get(db: &PgPool, id: Uuid) -> AppResult<Trade> {
    let sql = concat!("SELECT ", trade_columns!(), " FROM trades WHERE id = $1");
    sqlx::query_as::<_, Trade>(sql)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound("trade"))
}

/// Newest first. Returns the page plus the total count for the filter.
pub async fn list(
    db: &PgPool,
    status: Option<TradeStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Trade>, i64)> {
    let sql = concat!(
        "SELECT ",
        trade_columns!(),
        " FROM trades \
         WHERE ($1::trade_status IS NULL OR status = $1) \
         ORDER BY created_at DESC, id \
         LIMIT $2 OFFSET $3"
    );
    let trades = sqlx::query_as::<_, Trade>(sql)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(db)
        .await?;

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM trades WHERE ($1::trade_status IS NULL OR status = $1)",
    )
    .bind(status)
    .fetch_one(db)
    .await?;

    Ok((trades, total))
}
