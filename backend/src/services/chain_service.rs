//! Chain-aware trade lifecycle: prepare, submit and reconcile Soroban calls.
//!
//! Trust model (documented in `docs/ARCHITECTURE.md`):
//! * the backend never holds a signing key;
//! * it prepares an exact XDR, then verifies the wallet signature over the
//!   network-bound transaction hash before submitting;
//! * the database only advances after `getTransaction` reports `SUCCESS`
//!   **and** contract storage shows the expected post-condition;
//! * a background indexer reconciles missed submissions/events idempotently.

use chrono::Utc;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use stellar_xdr::{ScVal, WriteXdr};
use uuid::Uuid;

use crate::errors::{AppError, AppResult};
use crate::models::trade::{Trade, TradeStatus};
use crate::models::transaction::{
    NewTransaction, PreparedTransaction, SubmitTransactionResponse, Transaction, TransactionKind,
    TransactionStatus,
};
use crate::services::trade_service;
use crate::state::AppState;
use crate::stellar::tx;
use crate::stellar::{OnChainStatus, OnChainTrade};

const STROOPS_PER_UNIT: i64 = 10_000_000;

// ---------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainAction {
    Accept,
    Fund,
    Ship,
    ConfirmDelivery,
    Dispute,
    Refund,
    Cancel,
    Release,
}

impl ChainAction {
    pub fn contract_function(self) -> &'static str {
        match self {
            Self::Accept => "accept_trade",
            Self::Fund => "fund_trade",
            Self::Ship => "mark_shipped",
            Self::ConfirmDelivery => "confirm_delivery",
            Self::Dispute => "initiate_dispute",
            Self::Refund => "refund_trade",
            Self::Cancel => "cancel_trade",
            Self::Release => "release_payment",
        }
    }

    pub fn kind(self) -> TransactionKind {
        match self {
            Self::Accept => TransactionKind::Acceptance,
            Self::Fund => TransactionKind::EscrowFunding,
            Self::Ship => TransactionKind::Shipment,
            Self::ConfirmDelivery => TransactionKind::DeliveryConfirmation,
            Self::Dispute => TransactionKind::Dispute,
            Self::Refund => TransactionKind::Refund,
            Self::Cancel => TransactionKind::Cancellation,
            Self::Release => TransactionKind::PaymentRelease,
        }
    }

    /// Whether the contract function takes `(caller, trade_id)` instead of
    /// just `(trade_id)` and relies on `caller.require_auth()`.
    fn takes_caller(self) -> bool {
        matches!(
            self,
            Self::Dispute | Self::Refund | Self::Cancel | Self::Release
        )
    }

    /// The contract status we expect to observe after success. `None` means a
    /// non-status flag changed (delivery confirmation).
    pub fn expected_status(self) -> Option<OnChainStatus> {
        Some(match self {
            Self::Accept => OnChainStatus::Accepted,
            Self::Fund => OnChainStatus::Funded,
            Self::Ship => OnChainStatus::Shipped,
            Self::ConfirmDelivery => OnChainStatus::Shipped,
            Self::Dispute => OnChainStatus::Disputed,
            Self::Refund => OnChainStatus::Refunded,
            Self::Cancel => OnChainStatus::Cancelled,
            Self::Release => OnChainStatus::Completed,
        })
    }
}

/// Validates off-chain state/role before any RPC call, so obviously invalid
/// or unauthorized actions fail fast without spending simulation resources.
fn check_action(trade: &Trade, actor: &str, action: ChainAction) -> AppResult<()> {
    let is_buyer = actor == trade.buyer_id;
    let is_seller = actor == trade.seller_id;
    let is_arbiter = trade.arbiter_id.as_deref() == Some(actor);
    let deny = |who: &str| {
        Err(AppError::Forbidden(format!(
            "only the {who} can perform this action on trade {}",
            trade.id
        )))
    };

    use TradeStatus::*;
    match action {
        ChainAction::Accept => {
            if !is_seller {
                return deny("seller");
            }
            if trade.status != Created {
                return conflict(
                    trade,
                    action,
                    "the seller can only accept a newly created trade",
                );
            }
            Ok(())
        }
        ChainAction::Fund => {
            if !is_buyer {
                return deny("buyer");
            }
            if trade.status != Accepted {
                return conflict(trade, action, "the trade must be accepted before funding");
            }
            Ok(())
        }
        ChainAction::Ship => {
            if !is_seller {
                return deny("seller");
            }
            if trade.status != Funded {
                return conflict(trade, action, "only a funded trade can be shipped");
            }
            Ok(())
        }
        ChainAction::ConfirmDelivery => {
            if !is_buyer {
                return deny("buyer");
            }
            if trade.status != Shipped {
                return conflict(
                    trade,
                    action,
                    "the seller must ship before delivery can be confirmed",
                );
            }
            if trade.delivery_confirmed {
                return conflict(trade, action, "delivery has already been confirmed");
            }
            Ok(())
        }
        ChainAction::Dispute => {
            if !is_buyer && !is_seller {
                return deny("buyer or seller");
            }
            if !matches!(trade.status, Funded | Shipped) {
                return conflict(
                    trade,
                    action,
                    "only a funded or shipped trade can be disputed",
                );
            }
            if trade.delivery_confirmed {
                return conflict(
                    trade,
                    action,
                    "delivery is already confirmed, so the trade can no longer be disputed",
                );
            }
            Ok(())
        }
        ChainAction::Refund => match trade.status {
            Funded => {
                if is_seller {
                    return Ok(());
                }
                if is_buyer {
                    if Utc::now() <= trade.delivery_deadline {
                        return Err(AppError::Conflict(format!(
                            "the delivery deadline ({}) has not passed yet; the seller can still ship or refund voluntarily",
                            trade.delivery_deadline
                        )));
                    }
                    return Ok(());
                }
                deny("buyer or seller")
            }
            Disputed => {
                if is_arbiter {
                    Ok(())
                } else {
                    deny("arbiter")
                }
            }
            _ => conflict(
                trade,
                action,
                "this trade cannot be refunded in its current state",
            ),
        },
        ChainAction::Release => match trade.status {
            Shipped => {
                if !is_buyer && !is_seller {
                    return deny("buyer or seller");
                }
                if !trade.delivery_confirmed {
                    return conflict(
                        trade,
                        action,
                        "the buyer must confirm delivery before payment can be released",
                    );
                }
                Ok(())
            }
            Disputed => {
                if is_arbiter {
                    Ok(())
                } else {
                    deny("arbiter")
                }
            }
            _ => conflict(
                trade,
                action,
                "this trade cannot be released in its current state",
            ),
        },
        ChainAction::Cancel => {
            if !is_buyer && !is_seller {
                return deny("buyer or seller");
            }
            if !matches!(trade.status, Created | Accepted) {
                return conflict(trade, action, "only an unfunded trade can be cancelled");
            }
            Ok(())
        }
    }
}

fn conflict(trade: &Trade, action: ChainAction, reason: &str) -> AppResult<()> {
    Err(AppError::Conflict(format!(
        "cannot {} trade {} while it is {:?}: {reason}",
        action.contract_function(),
        trade.id,
        trade.status
    )))
}

// ---------------------------------------------------------------------------
// Preparation
// ---------------------------------------------------------------------------

fn amount_stroops(amount: Decimal) -> AppResult<i128> {
    let stroops = amount * Decimal::from(STROOPS_PER_UNIT);
    stroops
        .trunc()
        .to_i128()
        .ok_or_else(|| AppError::BadRequest("amount is outside the supported range".into()))
}

/// Prepares the buyer-signed `create_trade` transaction.
pub async fn prepare_create(
    state: &AppState,
    trade: &Trade,
    actor: &str,
) -> AppResult<PreparedTransaction> {
    require_chain_writes(state)?;
    if trade.on_chain_trade_id.is_some() {
        return Err(AppError::Conflict(
            "this trade already exists on-chain".into(),
        ));
    }
    if actor != trade.buyer_id {
        return Err(AppError::Forbidden(
            "only the buyer can register this trade in escrow".into(),
        ));
    }
    if trade.asset != state.stellar.escrow_token_symbol {
        return Err(AppError::BadRequest(format!(
            "this deployment only supports {} escrow; trade asset is {}",
            state.stellar.escrow_token_symbol, trade.asset
        )));
    }
    let arbiter = trade
        .arbiter_id
        .as_deref()
        .unwrap_or(state.stellar.escrow_arbiter_address.as_str());
    if arbiter.is_empty() {
        return Err(AppError::Unavailable(
            "an arbiter address must be configured before escrow can be created".into(),
        ));
    }
    if arbiter == trade.buyer_id || arbiter == trade.seller_id {
        return Err(AppError::BadRequest(
            "the configured arbiter must be a third, distinct address".into(),
        ));
    }

    let args = vec![
        ScVal::Address(tx::address_scval(&trade.buyer_id)?),
        ScVal::Address(tx::address_scval(&trade.seller_id)?),
        ScVal::Address(tx::address_scval(arbiter)?),
        ScVal::Address(tx::address_scval(&state.stellar.usdc_contract_id)?),
        tx::i128_scval(amount_stroops(trade.amount)?),
        ScVal::U64(trade.delivery_deadline.timestamp() as u64),
    ];

    prepare(
        state,
        trade,
        actor,
        TransactionKind::TradeCreation,
        "create_trade",
        args,
        None,
    )
    .await
}

/// Prepares a lifecycle action for an existing on-chain trade.
pub async fn prepare_action(
    state: &AppState,
    trade: &Trade,
    actor: &str,
    action: ChainAction,
) -> AppResult<PreparedTransaction> {
    require_chain_writes(state)?;
    let on_chain_id = trade.on_chain_trade_id.ok_or_else(|| {
        AppError::Conflict("this trade has not been registered on-chain yet".into())
    })?;
    check_action(trade, actor, action)?;

    let mut args = Vec::with_capacity(2);
    if action.takes_caller() {
        args.push(ScVal::Address(tx::address_scval(actor)?));
    }
    args.push(ScVal::U64(on_chain_id as u64));

    prepare(
        state,
        trade,
        actor,
        action.kind(),
        action.contract_function(),
        args,
        Some(on_chain_id),
    )
    .await
}

async fn prepare(
    state: &AppState,
    trade: &Trade,
    actor: &str,
    kind: TransactionKind,
    function: &str,
    args: Vec<ScVal>,
    on_chain_trade_id: Option<i64>,
) -> AppResult<PreparedTransaction> {
    if !actor.starts_with('G') {
        return Err(AppError::BadRequest(
            "wallet signing currently supports Stellar G... accounts only".into(),
        ));
    }
    let unsigned_xdr = state
        .rpc
        .prepare_invocation(actor, &state.stellar.escrow_contract_id, function, args)
        .await?;

    let record = NewTransaction {
        trade_id: trade.id,
        kind,
        amount: Some(trade.amount),
        asset: Some(trade.asset.clone()),
        network: trade.network.clone(),
        tx_hash: None,
        unsigned_xdr: Some(unsigned_xdr.clone()),
        status: TransactionStatus::Pending,
        signer_id: Some(actor.to_owned()),
    };
    let transaction = trade_service::create_prepared_transaction(&state.db, &record).await?;
    trade_service::supersede_prepared(&state.db, trade.id, kind, actor, transaction.id).await?;

    Ok(PreparedTransaction {
        transaction,
        unsigned_xdr,
        network_passphrase: state.stellar.network_passphrase.clone(),
        escrow_contract_id: state.stellar.escrow_contract_id.clone(),
        on_chain_trade_id,
        contract_function: function.to_owned(),
    })
}

fn require_chain_writes(state: &AppState) -> AppResult<()> {
    if state.stellar.chain_writes_enabled() {
        Ok(())
    } else {
        Err(AppError::Unavailable(
            "escrow contract, token contract and arbiter must be configured before lifecycle actions are available"
                .into(),
        ))
    }
}

// ---------------------------------------------------------------------------
// Submission and verification
// ---------------------------------------------------------------------------

pub async fn submit(
    state: &AppState,
    transaction_id: Uuid,
    actor: &str,
    signed_xdr: &str,
) -> AppResult<SubmitTransactionResponse> {
    let transaction =
        trade_service::get_transaction_for_actor(&state.db, transaction_id, actor).await?;
    let trade = trade_service::get(&state.db, transaction.trade_id).await?;

    // Idempotent replay: already-confirmed submissions return the recorded state.
    if transaction.status == TransactionStatus::Confirmed {
        let on_chain = match trade.on_chain_trade_id {
            Some(id) => state.rpc.get_on_chain_trade(id as u64).await?,
            None => None,
        };
        return Ok(SubmitTransactionResponse {
            transaction,
            trade,
            on_chain,
        });
    }
    if transaction.status == TransactionStatus::Failed {
        return Err(AppError::Conflict(
            transaction
                .error_message
                .clone()
                .unwrap_or_else(|| "this transaction already failed".into()),
        ));
    }

    // A previous attempt may have reached the network but timed out before the
    // backend could record the result. Check the recorded hash before sending
    // anything again: re-submitting an already-included transaction would be
    // rejected by RPC and must not be mistaken for a failure.
    if let Some(hash) = transaction.tx_hash.clone() {
        let existing = state.rpc.transaction(&hash).await?;
        match existing.status.as_str() {
            "SUCCESS" => {
                let ledger = existing.ledger.ok_or_else(|| {
                    AppError::Internal("successful transaction did not include a ledger".into())
                })?;
                let on_chain =
                    reconcile_success(state, &trade, &transaction, &hash, ledger).await?;
                trade_service::confirm_transaction(
                    &state.db,
                    &hash,
                    TransactionStatus::Confirmed,
                    None,
                )
                .await?;
                let confirmed = trade_service::get_transaction(&state.db, transaction.id).await?;
                let updated_trade = trade_service::get(&state.db, trade.id).await?;
                return Ok(SubmitTransactionResponse {
                    transaction: confirmed,
                    trade: updated_trade,
                    on_chain: Some(on_chain),
                });
            }
            "FAILED" => {
                trade_service::confirm_transaction(
                    &state.db,
                    &hash,
                    TransactionStatus::Failed,
                    Some("transaction failed on-chain before this retry"),
                )
                .await?;
                let failed = trade_service::get_transaction(&state.db, transaction.id).await?;
                return Ok(SubmitTransactionResponse {
                    transaction: failed,
                    trade,
                    on_chain: None,
                });
            }
            _ => {}
        }
    }

    let prepared_xdr = transaction
        .unsigned_xdr
        .as_deref()
        .ok_or_else(|| AppError::Conflict("this transaction has already been submitted".into()))?;

    let envelope = tx::envelope_from_base64(signed_xdr)?;
    let signed_tx = tx::envelope_transaction(&envelope)?;

    // 1. The signed transaction body must be exactly the prepared one.
    let prepared_envelope = tx::envelope_from_base64(prepared_xdr)?;
    let prepared = tx::envelope_transaction(&prepared_envelope)?;
    let prepared_bytes = prepared
        .to_xdr(stellar_xdr::Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode prepared transaction: {e}")))?;
    let signed_bytes = signed_tx
        .to_xdr(stellar_xdr::Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode signed transaction: {e}")))?;
    if prepared_bytes != signed_bytes {
        return Err(AppError::BadRequest(
            "the signed transaction does not match the transaction prepared by the server".into(),
        ));
    }

    // 2. The source account must be the authenticated actor.
    let actor_hash = tx::account_hash(actor)?;
    let source_matches = match &signed_tx.source_account {
        stellar_xdr::MuxedAccount::Ed25519(key) => key.0 == actor_hash.0,
        _ => false,
    };
    if !source_matches {
        return Err(AppError::Forbidden(
            "the transaction source must be the signed-in wallet".into(),
        ));
    }

    // 3. A valid signature by that actor must be present.
    let tx_hash = tx::verify_actor_signature(&envelope, actor, &state.stellar.network_passphrase)?;

    if let Some(existing) = trade_service::get_transaction_by_hash(&state.db, &tx_hash).await? {
        if existing.id != transaction.id {
            return Err(AppError::Conflict(
                "this signed transaction was already submitted for another action".into(),
            ));
        }
    }

    let recorded = match trade_service::record_tx_hash(&state.db, transaction.id, &tx_hash).await {
        Ok(recorded) => recorded,
        Err(AppError::Database(sqlx::Error::Database(db))) if db.is_unique_violation() => {
            return Err(AppError::Conflict(
                "this transaction hash has already been submitted".into(),
            ));
        }
        Err(err) => return Err(err),
    };

    let sent = state.rpc.send_signed(signed_xdr).await?;
    tracing::info!(
        tx_id = %recorded.id,
        tx_hash = %tx_hash,
        rpc_status = %sent.status,
        "submitted signed transaction to Soroban RPC"
    );

    match sent.status.as_str() {
        "ERROR" => {
            let message = sent
                .error_result_xdr
                .clone()
                .map(|xdr| format!("Soroban RPC rejected the transaction ({xdr})"))
                .unwrap_or_else(|| "Soroban RPC rejected the transaction".into());
            trade_service::confirm_transaction(
                &state.db,
                &tx_hash,
                TransactionStatus::Failed,
                Some(&message),
            )
            .await?;
            let failed = trade_service::get_transaction(&state.db, recorded.id).await?;
            return Ok(SubmitTransactionResponse {
                transaction: failed,
                trade,
                on_chain: None,
            });
        }
        "TRY_AGAIN_LATER" => {
            // Still valid; the client can POST the same signed XDR again.
            return Ok(SubmitTransactionResponse {
                transaction: recorded,
                trade,
                on_chain: None,
            });
        }
        _ => {}
    }

    let result = match state.rpc.wait_for_transaction(&tx_hash, 20).await {
        Ok(result) => result,
        Err(AppError::Unavailable(message)) => {
            // Keep the hash + PENDING state so a retry can verify it.
            tracing::warn!(tx_hash = %tx_hash, error = %message, "transaction not confirmed yet");
            return Err(AppError::Unavailable(format!(
                "{message} (transaction {tx_hash} is pending; retry the submission with the same XDR)"
            )));
        }
        Err(err) => return Err(err),
    };

    if result.status == "FAILED" {
        let message = result
            .result_xdr
            .as_deref()
            .map(|xdr| format!("transaction failed on-chain (result {xdr})"))
            .unwrap_or_else(|| "transaction failed on-chain".into());
        trade_service::confirm_transaction(
            &state.db,
            &tx_hash,
            TransactionStatus::Failed,
            Some(&message),
        )
        .await?;
        let failed = trade_service::get_transaction(&state.db, recorded.id).await?;
        return Ok(SubmitTransactionResponse {
            transaction: failed,
            trade,
            on_chain: None,
        });
    }

    // SUCCESS: reconcile with authoritative contract storage before marking
    // the transaction CONFIRMED.
    let ledger = result.ledger.ok_or_else(|| {
        AppError::Internal("successful transaction did not include a ledger".into())
    })?;
    let on_chain = reconcile_success(state, &trade, &recorded, &tx_hash, ledger).await?;

    trade_service::confirm_transaction(&state.db, &tx_hash, TransactionStatus::Confirmed, None)
        .await?;

    let confirmed = trade_service::get_transaction(&state.db, recorded.id).await?;
    let updated_trade = trade_service::get(&state.db, trade.id).await?;
    Ok(SubmitTransactionResponse {
        transaction: confirmed,
        trade: updated_trade,
        on_chain: Some(on_chain),
    })
}

async fn reconcile_success(
    state: &AppState,
    trade: &Trade,
    transaction: &Transaction,
    tx_hash: &str,
    ledger: u32,
) -> AppResult<OnChainTrade> {
    let (on_chain_id, chain) = if transaction.kind == TransactionKind::TradeCreation {
        let id = state.rpc.find_created_trade_id(tx_hash, ledger).await?;
        let chain =
            state.rpc.get_on_chain_trade(id).await?.ok_or_else(|| {
                AppError::Internal("created trade is not readable on-chain".into())
            })?;
        (id, chain)
    } else {
        let id = trade
            .on_chain_trade_id
            .ok_or_else(|| AppError::Internal("trade is missing its on-chain id".into()))?
            as u64;
        let chain = state
            .rpc
            .get_on_chain_trade(id)
            .await?
            .ok_or_else(|| AppError::Internal("trade is not readable on-chain".into()))?;
        (id, chain)
    };

    let updated =
        apply_chain_state(&state.db, &state.stellar.escrow_contract_id, trade, &chain).await?;

    let expected_status = match transaction.kind {
        TransactionKind::TradeCreation => Some(OnChainStatus::Created),
        _ => kind_expected_status(transaction.kind),
    };
    if let Some(expected) = expected_status {
        if chain.status != expected {
            return Err(AppError::Internal(format!(
                "transaction {tx_hash} succeeded but contract status is {} (expected {})",
                chain.status.symbol(),
                expected.symbol()
            )));
        }
    }
    if transaction.kind == TransactionKind::DeliveryConfirmation && !chain.delivery_confirmed {
        return Err(AppError::Internal(format!(
            "transaction {tx_hash} succeeded but delivery_confirmed is still false"
        )));
    }
    if updated.on_chain_trade_id != Some(on_chain_id as i64) {
        return Err(AppError::Internal(
            "trade mapping was not persisted after reconciliation".into(),
        ));
    }
    Ok(chain)
}

fn kind_expected_status(kind: TransactionKind) -> Option<OnChainStatus> {
    Some(match kind {
        TransactionKind::TradeCreation => OnChainStatus::Created,
        TransactionKind::Acceptance => OnChainStatus::Accepted,
        TransactionKind::EscrowFunding => OnChainStatus::Funded,
        TransactionKind::Shipment => OnChainStatus::Shipped,
        TransactionKind::DeliveryConfirmation => OnChainStatus::Shipped,
        TransactionKind::Dispute => OnChainStatus::Disputed,
        TransactionKind::Refund => OnChainStatus::Refunded,
        TransactionKind::Cancellation => OnChainStatus::Cancelled,
        TransactionKind::PaymentRelease => OnChainStatus::Completed,
    })
}

// ---------------------------------------------------------------------------
// Reconciliation
// ---------------------------------------------------------------------------

/// Verifies the on-chain trade matches the off-chain record and mirrors its
/// status into Postgres. Safe to call repeatedly (used by submit + indexer).
pub async fn apply_chain_state(
    db: &sqlx::PgPool,
    contract_id: &str,
    trade: &Trade,
    chain: &OnChainTrade,
) -> AppResult<Trade> {
    if chain.buyer != trade.buyer_id || chain.seller != trade.seller_id {
        return Err(AppError::Conflict(format!(
            "on-chain participants do not match trade {} (chain buyer {}, seller {})",
            trade.id, chain.buyer, chain.seller
        )));
    }
    let expected_stroops = amount_stroops(trade.amount)?;
    if chain.amount_stroops != expected_stroops {
        return Err(AppError::Conflict(format!(
            "on-chain amount {} does not match trade amount {}",
            chain.amount_stroops, expected_stroops
        )));
    }
    if let Some(token) = trade.token_contract_id.as_deref() {
        if token != chain.token {
            return Err(AppError::Conflict(
                "on-chain token contract does not match the trade".into(),
            ));
        }
    }
    if let Some(arbiter) = trade.arbiter_id.as_deref() {
        if arbiter != chain.arbiter {
            return Err(AppError::Conflict(
                "on-chain arbiter does not match the trade".into(),
            ));
        }
    }
    if chain.delivery_deadline != trade.delivery_deadline.timestamp() as u64 {
        return Err(AppError::Conflict(
            "on-chain delivery deadline does not match the trade".into(),
        ));
    }

    let target = db_status(chain.status);
    let path = status_path(trade.status, target);
    if trade.status != target && path.is_none() {
        // Never move a trade backwards; a stale/out-of-order event is ignored.
        tracing::warn!(
            trade_id = %trade.id,
            db_status = ?trade.status,
            chain_status = ?chain.status,
            "ignoring chain state that would move the trade backwards"
        );
    } else if let Some(path) = path {
        let mut current = trade.status;
        for next in path {
            let result = sqlx::query("UPDATE trades SET status = $2 WHERE id = $1 AND status = $3")
                .bind(trade.id)
                .bind(next)
                .bind(current)
                .execute(db)
                .await;
            match result {
                Ok(done) if done.rows_affected() == 1 => current = next,
                Ok(_) => break, // another reconciler advanced the row first
                Err(sqlx::Error::Database(err)) if err.is_check_violation() => break,
                Err(err) => return Err(err.into()),
            }
        }
    }

    let updated = sqlx::query_as::<_, Trade>(concat!(
        "UPDATE trades SET on_chain_trade_id = COALESCE(on_chain_trade_id, $2), \
         escrow_contract_id = COALESCE(escrow_contract_id, $3), \
         arbiter_id = COALESCE(arbiter_id, $4), \
         token_contract_id = COALESCE(token_contract_id, $5), \
         delivery_confirmed = $6, chain_updated_at = now() \
         WHERE id = $1 RETURNING ",
        "id, buyer_id, seller_id, description, amount, asset, network, status, \
         delivery_deadline, created_at, updated_at, on_chain_trade_id, escrow_contract_id, \
         arbiter_id, token_contract_id, delivery_confirmed, chain_updated_at"
    ))
    .bind(trade.id)
    .bind(chain.on_chain_id as i64)
    .bind(contract_id)
    .bind(&chain.arbiter)
    .bind(&chain.token)
    .bind(chain.delivery_confirmed)
    .fetch_one(db)
    .await?;
    Ok(updated)
}

pub fn db_status(status: OnChainStatus) -> TradeStatus {
    match status {
        OnChainStatus::Created => TradeStatus::Created,
        OnChainStatus::Accepted => TradeStatus::Accepted,
        OnChainStatus::Funded => TradeStatus::Funded,
        OnChainStatus::Shipped => TradeStatus::Shipped,
        OnChainStatus::Completed => TradeStatus::Completed,
        OnChainStatus::Cancelled => TradeStatus::Cancelled,
        OnChainStatus::Disputed => TradeStatus::Disputed,
        OnChainStatus::Refunded => TradeStatus::Refunded,
    }
}

/// Finds a legal sequence of DB transitions from `from` to `to`.
/// Returns `None` if `to` is unreachable (e.g. it is behind `from`).
fn status_path(from: TradeStatus, to: TradeStatus) -> Option<Vec<TradeStatus>> {
    if from == to {
        return Some(Vec::new());
    }
    let mut queue = std::collections::VecDeque::new();
    let mut parents: std::collections::HashMap<TradeStatus, TradeStatus> =
        std::collections::HashMap::new();
    queue.push_back(from);
    parents.insert(from, from);
    while let Some(current) = queue.pop_front() {
        for next in current.allowed_next() {
            if parents.contains_key(next) {
                continue;
            }
            parents.insert(*next, current);
            if *next == to {
                let mut path = vec![*next];
                let mut cursor = current;
                while cursor != from {
                    path.push(cursor);
                    cursor = parents[&cursor];
                }
                path.reverse();
                return Some(path);
            }
            queue.push_back(*next);
        }
    }
    None
}

/// Loads a trade by its on-chain id for the configured contract.
pub async fn find_by_on_chain_id(
    db: &sqlx::PgPool,
    contract_id: &str,
    on_chain_id: i64,
) -> AppResult<Option<Trade>> {
    let sql = "SELECT id, buyer_id, seller_id, description, amount, asset, network, status, \
               delivery_deadline, created_at, updated_at, on_chain_trade_id, escrow_contract_id, \
               arbiter_id, token_contract_id, delivery_confirmed, chain_updated_at \
               FROM trades WHERE escrow_contract_id = $1 AND on_chain_trade_id = $2";
    Ok(sqlx::query_as::<_, Trade>(sql)
        .bind(contract_id)
        .bind(on_chain_id)
        .fetch_optional(db)
        .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::trade::tests::account;

    fn trade(status: TradeStatus) -> Trade {
        let now = Utc::now();
        Trade {
            id: Uuid::new_v4(),
            buyer_id: account(1),
            seller_id: account(2),
            description: "test".into(),
            amount: "10".parse().unwrap(),
            asset: "USDC".into(),
            network: "testnet".into(),
            status,
            delivery_deadline: now + chrono::Duration::days(7),
            created_at: now,
            updated_at: now,
            on_chain_trade_id: Some(1),
            escrow_contract_id: None,
            arbiter_id: Some(account(3)),
            token_contract_id: None,
            delivery_confirmed: false,
            chain_updated_at: None,
        }
    }

    fn assert_forbidden(result: AppResult<()>) {
        assert!(
            matches!(result, Err(AppError::Forbidden(_))),
            "expected Forbidden"
        );
    }

    fn assert_conflict(result: AppResult<()>) {
        assert!(
            matches!(result, Err(AppError::Conflict(_))),
            "expected Conflict"
        );
    }

    #[test]
    fn only_the_responsible_party_can_prepare_each_action() {
        let buyer = account(1);
        let seller = account(2);
        let outsider = account(9);

        // CREATED: only the seller accepts.
        assert!(check_action(&trade(TradeStatus::Created), &seller, ChainAction::Accept).is_ok());
        assert_forbidden(check_action(
            &trade(TradeStatus::Created),
            &buyer,
            ChainAction::Accept,
        ));
        assert_forbidden(check_action(
            &trade(TradeStatus::Created),
            &outsider,
            ChainAction::Accept,
        ));

        // ACCEPTED: only the buyer funds.
        assert!(check_action(&trade(TradeStatus::Accepted), &buyer, ChainAction::Fund).is_ok());
        assert_forbidden(check_action(
            &trade(TradeStatus::Accepted),
            &seller,
            ChainAction::Fund,
        ));
        assert_forbidden(check_action(
            &trade(TradeStatus::Accepted),
            &outsider,
            ChainAction::Fund,
        ));

        // FUNDED: only the seller ships.
        assert!(check_action(&trade(TradeStatus::Funded), &seller, ChainAction::Ship).is_ok());
        assert_forbidden(check_action(
            &trade(TradeStatus::Funded),
            &buyer,
            ChainAction::Ship,
        ));
    }

    #[test]
    fn actions_are_rejected_in_the_wrong_state() {
        let buyer = account(1);
        let seller = account(2);

        assert_conflict(check_action(
            &trade(TradeStatus::Funded),
            &seller,
            ChainAction::Accept,
        ));
        assert_conflict(check_action(
            &trade(TradeStatus::Created),
            &buyer,
            ChainAction::Fund,
        ));
        assert_conflict(check_action(
            &trade(TradeStatus::Accepted),
            &seller,
            ChainAction::Ship,
        ));
        assert_conflict(check_action(
            &trade(TradeStatus::Completed),
            &buyer,
            ChainAction::Release,
        ));
        assert_conflict(check_action(
            &trade(TradeStatus::Funded),
            &buyer,
            ChainAction::Cancel,
        ));
    }

    #[test]
    fn release_requires_confirmed_delivery_and_a_party() {
        let buyer = account(1);
        let seller = account(2);
        let arbiter = account(3);
        let outsider = account(9);

        let mut shipped = trade(TradeStatus::Shipped);
        assert_conflict(check_action(&shipped, &buyer, ChainAction::Release));

        shipped.delivery_confirmed = true;
        assert!(check_action(&shipped, &buyer, ChainAction::Release).is_ok());
        assert!(check_action(&shipped, &seller, ChainAction::Release).is_ok());
        assert_forbidden(check_action(&shipped, &outsider, ChainAction::Release));
        assert_forbidden(check_action(&shipped, &arbiter, ChainAction::Release));

        // Once delivery is confirmed a dispute is no longer possible.
        assert_conflict(check_action(&shipped, &buyer, ChainAction::Dispute));
    }

    #[test]
    fn refund_rules_match_the_contract() {
        let buyer = account(1);
        let seller = account(2);
        let arbiter = account(3);
        let outsider = account(9);

        let mut funded = trade(TradeStatus::Funded);
        // Seller may refund voluntarily at any time while funded.
        assert!(check_action(&funded, &seller, ChainAction::Refund).is_ok());
        // Buyer may not refund before the deadline.
        assert_conflict(check_action(&funded, &buyer, ChainAction::Refund));
        // After the deadline the buyer may refund.
        funded.delivery_deadline = Utc::now() - chrono::Duration::days(1);
        assert!(check_action(&funded, &buyer, ChainAction::Refund).is_ok());
        assert_forbidden(check_action(&funded, &outsider, ChainAction::Refund));

        // Disputed refunds are arbiter-only.
        let disputed = trade(TradeStatus::Disputed);
        assert!(check_action(&disputed, &arbiter, ChainAction::Refund).is_ok());
        assert_forbidden(check_action(&disputed, &buyer, ChainAction::Refund));
        assert_forbidden(check_action(&disputed, &seller, ChainAction::Refund));
    }

    #[test]
    fn disputed_trades_are_resolved_only_by_the_arbiter() {
        let buyer = account(1);
        let arbiter = account(3);
        let outsider = account(9);
        let disputed = trade(TradeStatus::Disputed);

        assert!(check_action(&disputed, &arbiter, ChainAction::Release).is_ok());
        assert!(check_action(&disputed, &arbiter, ChainAction::Refund).is_ok());
        assert_forbidden(check_action(&disputed, &buyer, ChainAction::Release));
        assert_forbidden(check_action(&disputed, &outsider, ChainAction::Refund));
    }

    #[test]
    fn status_paths_follow_the_state_machine() {
        assert_eq!(
            status_path(TradeStatus::Created, TradeStatus::Funded).unwrap(),
            vec![TradeStatus::Accepted, TradeStatus::Funded]
        );
        assert_eq!(
            status_path(TradeStatus::Shipped, TradeStatus::Completed).unwrap(),
            vec![TradeStatus::Completed]
        );
        assert!(status_path(TradeStatus::Completed, TradeStatus::Created).is_none());
        assert!(status_path(TradeStatus::Completed, TradeStatus::Refunded).is_none());
    }

    #[test]
    fn stroops_conversion_is_exact() {
        assert_eq!(
            amount_stroops("1500.50".parse().unwrap()).unwrap(),
            15_005_000_000
        );
        assert_eq!(amount_stroops("0.0000001".parse().unwrap()).unwrap(), 1);
    }
}
