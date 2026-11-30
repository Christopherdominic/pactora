//! Database access for trades.
//!
//! # Status transitions
//!
//! Every lifecycle endpoint prepares a *contract call* and then waits for a
//! signed transaction. The database only advances after the backend has
//! verified the transaction succeeded and the contract's storage reflects the
//! expected post-condition (`services::chain_service`).
//!
//! `transition()` remains available for internal/test use and always checks
//! the role and the Rust state machine under a row lock; the DB trigger applies
//! the same validity check as a second line of defence.

use sqlx::{PgPool, Postgres, Transaction as DbTx};
use uuid::Uuid;

use crate::errors::{AppError, AppResult};
use crate::models::trade::{NewTrade, Trade, TradeStatus};
use crate::models::transaction::{NewTransaction, Transaction, TransactionKind, TransactionStatus};

/// Column list shared across trade queries.
macro_rules! trade_cols {
    () => {
        "id, buyer_id, seller_id, description, amount, asset, network, \
         status, delivery_deadline, created_at, updated_at, \
         on_chain_trade_id, escrow_contract_id, arbiter_id, token_contract_id, \
         delivery_confirmed, chain_updated_at"
    };
}

/// Column list shared across transaction queries.
macro_rules! tx_cols {
    () => {
        "id, trade_id, kind, amount, asset, network, tx_hash, unsigned_xdr, \
         status, signer_id, error_message, submitted_at, confirmed_at, \
         created_at, updated_at"
    };
}

// ---------------------------------------------------------------------------
// Read queries
// ---------------------------------------------------------------------------

pub async fn create(db: &PgPool, new: &NewTrade) -> AppResult<Trade> {
    let sql = concat!(
        "INSERT INTO trades (buyer_id, seller_id, description, amount, asset, network, \
         delivery_deadline, arbiter_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING ",
        trade_cols!()
    );
    let trade = sqlx::query_as::<_, Trade>(sql)
        .bind(&new.buyer_id)
        .bind(&new.seller_id)
        .bind(&new.description)
        .bind(new.amount)
        .bind(&new.asset)
        .bind(&new.network)
        .bind(new.delivery_deadline)
        .bind(&new.arbiter_id)
        .fetch_one(db)
        .await?;
    Ok(trade)
}

pub async fn get(db: &PgPool, id: Uuid) -> AppResult<Trade> {
    let sql = concat!("SELECT ", trade_cols!(), " FROM trades WHERE id = $1");
    sqlx::query_as::<_, Trade>(sql)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound("trade"))
}

pub async fn get_for_participant(db: &PgPool, id: Uuid, address: &str) -> AppResult<Trade> {
    let sql = concat!(
        "SELECT ",
        trade_cols!(),
        " FROM trades WHERE id = $1 AND (buyer_id = $2 OR seller_id = $2 OR arbiter_id = $2)"
    );
    sqlx::query_as::<_, Trade>(sql)
        .bind(id)
        .bind(address)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound("trade"))
}

/// Newest first. Returns the page plus the total for the given filter.
pub async fn list(
    db: &PgPool,
    status: Option<TradeStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Trade>, i64)> {
    let sql = concat!(
        "SELECT ",
        trade_cols!(),
        " FROM trades \
         WHERE ($1::trade_status IS NULL OR status = $1) \
         ORDER BY created_at DESC, id LIMIT $2 OFFSET $3"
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

/// List trades where the given address is buyer or seller (or arbiter).
pub async fn list_for_participant(
    db: &PgPool,
    address: &str,
    status: Option<TradeStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Trade>, i64)> {
    let sql = concat!(
        "SELECT ",
        trade_cols!(),
        " FROM trades \
         WHERE (buyer_id = $1 OR seller_id = $1 OR arbiter_id = $1) \
           AND ($2::trade_status IS NULL OR status = $2) \
         ORDER BY created_at DESC, id LIMIT $3 OFFSET $4"
    );
    let trades = sqlx::query_as::<_, Trade>(sql)
        .bind(address)
        .bind(status)
        .bind(limit)
        .bind(offset)
        .fetch_all(db)
        .await?;

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM trades \
         WHERE (buyer_id = $1 OR seller_id = $1 OR arbiter_id = $1) \
           AND ($2::trade_status IS NULL OR status = $2)",
    )
    .bind(address)
    .bind(status)
    .fetch_one(db)
    .await?;

    Ok((trades, total))
}

// ---------------------------------------------------------------------------
// Lifecycle transitions
// ---------------------------------------------------------------------------

/// Describes who is authorized to perform a lifecycle transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequiredRole {
    /// Only the buyer.
    Buyer,
    /// Only the seller.
    Seller,
    /// Either the buyer or the seller.
    Either,
    /// Only the configured arbiter (dispute settlement).
    Arbiter,
}

impl RequiredRole {
    fn check(&self, actor: &str, trade: &Trade) -> AppResult<()> {
        let is_buyer = actor == trade.buyer_id;
        let is_seller = actor == trade.seller_id;
        let is_arbiter = trade.arbiter_id.as_deref() == Some(actor);
        let allowed = match self {
            Self::Buyer => is_buyer,
            Self::Seller => is_seller,
            Self::Either => is_buyer || is_seller,
            Self::Arbiter => is_arbiter,
        };
        if !allowed {
            Err(AppError::Forbidden(format!(
                "only the {} can perform this action on trade {}",
                match self {
                    Self::Buyer => "buyer",
                    Self::Seller => "seller",
                    Self::Either => "buyer or seller",
                    Self::Arbiter => "arbiter",
                },
                trade.id
            )))
        } else {
            Ok(())
        }
    }
}

/// Atomically advances a trade to `next_status`.
pub async fn transition(
    db: &PgPool,
    trade_id: Uuid,
    actor: &str,
    next_status: TradeStatus,
    required_role: RequiredRole,
    tx_record: Option<NewTransaction>,
) -> AppResult<Trade> {
    let mut dbtx: DbTx<'_, Postgres> = db.begin().await?;

    let sql = concat!(
        "SELECT ",
        trade_cols!(),
        " FROM trades WHERE id = $1 FOR UPDATE"
    );
    let trade = sqlx::query_as::<_, Trade>(sql)
        .bind(trade_id)
        .fetch_optional(&mut *dbtx)
        .await?
        .ok_or(AppError::NotFound("trade"))?;

    required_role.check(actor, &trade)?;

    if !trade.status.can_transition_to(next_status) {
        return Err(AppError::Conflict(format!(
            "trade {} cannot transition from {:?} to {:?}",
            trade.id, trade.status, next_status
        )));
    }

    let updated = sqlx::query_as::<_, Trade>(concat!(
        "UPDATE trades SET status = $2 WHERE id = $1 RETURNING ",
        trade_cols!()
    ))
    .bind(trade_id)
    .bind(next_status)
    .fetch_one(&mut *dbtx)
    .await?;

    if let Some(rec) = tx_record {
        insert_transaction(&mut dbtx, &rec).await?;
    }

    dbtx.commit().await?;
    Ok(updated)
}

// ---------------------------------------------------------------------------
// Transaction record helpers
// ---------------------------------------------------------------------------

pub async fn insert_transaction(
    dbtx: &mut DbTx<'_, Postgres>,
    rec: &NewTransaction,
) -> AppResult<Transaction> {
    let sql = concat!(
        "INSERT INTO transactions \
        (trade_id, kind, amount, asset, network, tx_hash, unsigned_xdr, status, signer_id) \
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING ",
        tx_cols!()
    );
    let tx = sqlx::query_as::<_, Transaction>(sql)
        .bind(rec.trade_id)
        .bind(rec.kind)
        .bind(rec.amount)
        .bind(&rec.asset)
        .bind(&rec.network)
        .bind(&rec.tx_hash)
        .bind(&rec.unsigned_xdr)
        .bind(rec.status)
        .bind(&rec.signer_id)
        .fetch_one(&mut **dbtx)
        .await?;
    Ok(tx)
}

/// Creates a prepared (unsigned) transaction row.
pub async fn create_prepared_transaction(
    db: &PgPool,
    rec: &NewTransaction,
) -> AppResult<Transaction> {
    let sql = concat!(
        "INSERT INTO transactions \
        (trade_id, kind, amount, asset, network, tx_hash, unsigned_xdr, status, signer_id) \
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING ",
        tx_cols!()
    );
    let tx = sqlx::query_as::<_, Transaction>(sql)
        .bind(rec.trade_id)
        .bind(rec.kind)
        .bind(rec.amount)
        .bind(&rec.asset)
        .bind(&rec.network)
        .bind(&rec.tx_hash)
        .bind(&rec.unsigned_xdr)
        .bind(rec.status)
        .bind(&rec.signer_id)
        .fetch_one(db)
        .await?;
    Ok(tx)
}

/// Marks older, never-submitted prepared transactions for the same
/// trade/kind/signer as superseded, so only one XDR is actionable.
pub async fn supersede_prepared(
    db: &PgPool,
    trade_id: Uuid,
    kind: TransactionKind,
    signer_id: &str,
    keep_id: Uuid,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE transactions SET status = 'FAILED', unsigned_xdr = NULL, \
         error_message = 'superseded by a newer prepared transaction' \
         WHERE trade_id = $1 AND kind = $2 AND signer_id = $3 AND id <> $4 \
           AND status = 'PENDING' AND tx_hash IS NULL",
    )
    .bind(trade_id)
    .bind(kind)
    .bind(signer_id)
    .bind(keep_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn get_transaction(db: &PgPool, id: Uuid) -> AppResult<Transaction> {
    let sql = concat!("SELECT ", tx_cols!(), " FROM transactions WHERE id = $1");
    sqlx::query_as::<_, Transaction>(sql)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound("transaction"))
}

pub async fn get_transaction_for_actor(
    db: &PgPool,
    id: Uuid,
    actor: &str,
) -> AppResult<Transaction> {
    let sql = concat!(
        "SELECT ",
        tx_cols!(),
        " FROM transactions WHERE id = $1 AND signer_id = $2"
    );
    sqlx::query_as::<_, Transaction>(sql)
        .bind(id)
        .bind(actor)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::NotFound("transaction"))
}

pub async fn get_transaction_by_hash(db: &PgPool, tx_hash: &str) -> AppResult<Option<Transaction>> {
    let sql = concat!(
        "SELECT ",
        tx_cols!(),
        " FROM transactions WHERE tx_hash = $1"
    );
    Ok(sqlx::query_as::<_, Transaction>(sql)
        .bind(tx_hash)
        .fetch_optional(db)
        .await?)
}

pub async fn list_transactions(
    db: &PgPool,
    address: &str,
    trade_id: Option<Uuid>,
    limit: i64,
    offset: i64,
) -> AppResult<(Vec<Transaction>, i64)> {
    let sql = "SELECT tx.id, tx.trade_id, tx.kind, tx.amount, tx.asset, tx.network, \
               tx.tx_hash, tx.unsigned_xdr, tx.status, tx.signer_id, tx.error_message, \
               tx.submitted_at, tx.confirmed_at, tx.created_at, tx.updated_at \
               FROM transactions tx JOIN trades tr ON tr.id = tx.trade_id \
               WHERE (tr.buyer_id = $1 OR tr.seller_id = $1 OR tr.arbiter_id = $1) \
                 AND ($2::uuid IS NULL OR tx.trade_id = $2) \
               ORDER BY tx.created_at DESC LIMIT $3 OFFSET $4";
    let txs = sqlx::query_as::<_, Transaction>(sql)
        .bind(address)
        .bind(trade_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(db)
        .await?;

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM transactions tx JOIN trades tr ON tr.id = tx.trade_id \
         WHERE (tr.buyer_id = $1 OR tr.seller_id = $1 OR tr.arbiter_id = $1) \
           AND ($2::uuid IS NULL OR tx.trade_id = $2)",
    )
    .bind(address)
    .bind(trade_id)
    .fetch_one(db)
    .await?;

    Ok((txs, total))
}

/// Update a pending transaction to CONFIRMED or FAILED once the hash is on-chain.
pub async fn confirm_transaction(
    db: &PgPool,
    tx_hash: &str,
    new_status: TransactionStatus,
    error_message: Option<&str>,
) -> AppResult<Option<Transaction>> {
    let sql = concat!(
        "UPDATE transactions SET status = $2, unsigned_xdr = NULL, \
         confirmed_at = now(), error_message = $3 \
         WHERE tx_hash = $1 AND status = 'PENDING' RETURNING ",
        tx_cols!()
    );
    let tx = sqlx::query_as::<_, Transaction>(sql)
        .bind(tx_hash)
        .bind(new_status)
        .bind(error_message)
        .fetch_optional(db)
        .await?;
    Ok(tx)
}

/// Record a submitted transaction hash against an existing PENDING record.
pub async fn record_tx_hash(
    db: &PgPool,
    transaction_id: Uuid,
    tx_hash: &str,
) -> AppResult<Transaction> {
    let sql = concat!(
        "UPDATE transactions SET tx_hash = $2, submitted_at = now() \
         WHERE id = $1 AND status = 'PENDING' AND (tx_hash IS NULL OR tx_hash = $2) \
         RETURNING ",
        tx_cols!()
    );
    sqlx::query_as::<_, Transaction>(sql)
        .bind(transaction_id)
        .bind(tx_hash)
        .fetch_optional(db)
        .await?
        .ok_or(AppError::Conflict(
            "this prepared transaction was already submitted with a different signature".into(),
        ))
}

/// Marks a prepared transaction failed before submission.
pub async fn fail_transaction(
    db: &PgPool,
    transaction_id: Uuid,
    error_message: &str,
) -> AppResult<()> {
    sqlx::query(
        "UPDATE transactions SET status = 'FAILED', error_message = $2 \
         WHERE id = $1 AND status = 'PENDING' AND tx_hash IS NULL",
    )
    .bind(transaction_id)
    .bind(error_message)
    .execute(db)
    .await?;
    Ok(())
}
