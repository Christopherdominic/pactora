//! Authenticated trade and transaction reads, plus chain-backed lifecycle
//! preparation/submission. All signing happens in the user's wallet.

use axum::{
    Json,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    auth::AuthenticatedActor,
    errors::{AppError, AppResult},
    models::{
        trade::{CreateTradeRequest, ListTradesQuery, Trade, TradeListResponse},
        transaction::{
            PreparedTransaction, SubmitTransactionRequest, SubmitTransactionResponse, Transaction,
            TransactionListResponse,
        },
    },
    services::{chain_service, chain_service::ChainAction, trade_service},
    state::AppState,
    stellar::OnChainTrade,
};

// ---------------------------------------------------------------------------
// Trades
// ---------------------------------------------------------------------------

pub async fn list_trades(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    query: Result<Query<ListTradesQuery>, QueryRejection>,
) -> AppResult<Json<TradeListResponse>> {
    let Query(query) = query?;
    let (limit, offset) = query.validate()?;
    let (trades, total) =
        trade_service::list_for_participant(&state.db, &actor, query.status, limit, offset).await?;
    Ok(Json(TradeListResponse {
        trades,
        limit,
        offset,
        total,
    }))
}

pub async fn get_trade(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> AppResult<Json<Trade>> {
    let Path(id) = id?;
    Ok(Json(
        trade_service::get_for_participant(&state.db, id, &actor).await?,
    ))
}

pub async fn create_trade(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    payload: Result<Json<CreateTradeRequest>, JsonRejection>,
) -> AppResult<(StatusCode, Json<Trade>)> {
    let Json(req) = payload?;
    let mut new_trade = req.validate(Utc::now())?;
    if actor != new_trade.buyer_id {
        return Err(AppError::Forbidden(
            "only the authenticated buyer can create this trade".into(),
        ));
    }
    let arbiter = state.stellar.escrow_arbiter_address.trim();
    if !arbiter.is_empty() {
        if new_trade.buyer_id == arbiter || new_trade.seller_id == arbiter {
            return Err(AppError::Validation(vec![crate::errors::FieldError::new(
                "seller_id",
                "buyer, seller and arbiter must be three distinct addresses",
            )]));
        }
        new_trade.arbiter_id = Some(arbiter.to_owned());
    }

    let trade = trade_service::create(&state.db, &new_trade).await?;
    tracing::info!(trade_id = %trade.id, buyer_id = %actor, "trade created");
    Ok((StatusCode::CREATED, Json(trade)))
}

#[derive(Debug, Serialize)]
pub struct ChainStateResponse {
    pub trade_id: Uuid,
    pub on_chain_trade_id: Option<i64>,
    pub escrow_contract_id: Option<String>,
    pub on_chain: Option<OnChainTrade>,
}

/// Live contract state for a trade, read directly from Soroban RPC.
pub async fn get_chain_state(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> AppResult<Json<ChainStateResponse>> {
    let Path(id) = id?;
    let trade = trade_service::get_for_participant(&state.db, id, &actor).await?;
    let on_chain = match trade.on_chain_trade_id {
        Some(on_chain_id) if state.stellar.chain_writes_enabled() => {
            state.rpc.get_on_chain_trade(on_chain_id as u64).await?
        }
        _ => None,
    };
    Ok(Json(ChainStateResponse {
        trade_id: trade.id,
        on_chain_trade_id: trade.on_chain_trade_id,
        escrow_contract_id: trade.escrow_contract_id,
        on_chain,
    }))
}

// ---------------------------------------------------------------------------
// Lifecycle preparation
// ---------------------------------------------------------------------------

pub async fn prepare_create_escrow(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> AppResult<Json<PreparedTransaction>> {
    let Path(id) = id?;
    let trade = trade_service::get_for_participant(&state.db, id, &actor).await?;
    Ok(Json(
        chain_service::prepare_create(&state, &trade, &actor).await?,
    ))
}

async fn prepare_action(
    state: AppState,
    actor: String,
    id: Uuid,
    action: ChainAction,
) -> AppResult<Json<PreparedTransaction>> {
    let trade = trade_service::get_for_participant(&state.db, id, &actor).await?;
    Ok(Json(
        chain_service::prepare_action(&state, &trade, &actor, action).await?,
    ))
}

macro_rules! prepare_handler {
    ($name:ident, $action:expr) => {
        pub async fn $name(
            State(state): State<AppState>,
            AuthenticatedActor(actor): AuthenticatedActor,
            id: Result<Path<Uuid>, PathRejection>,
        ) -> AppResult<Json<PreparedTransaction>> {
            let Path(id) = id?;
            prepare_action(state, actor, id, $action).await
        }
    };
}

prepare_handler!(prepare_accept, ChainAction::Accept);
prepare_handler!(prepare_fund, ChainAction::Fund);
prepare_handler!(prepare_ship, ChainAction::Ship);
prepare_handler!(prepare_confirm_delivery, ChainAction::ConfirmDelivery);
prepare_handler!(prepare_dispute, ChainAction::Dispute);
prepare_handler!(prepare_refund, ChainAction::Refund);
prepare_handler!(prepare_cancel, ChainAction::Cancel);
prepare_handler!(prepare_release, ChainAction::Release);

// ---------------------------------------------------------------------------
// Signed transaction submission
// ---------------------------------------------------------------------------

pub async fn submit_transaction(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    id: Result<Path<Uuid>, PathRejection>,
    payload: Result<Json<SubmitTransactionRequest>, JsonRejection>,
) -> AppResult<Json<SubmitTransactionResponse>> {
    let Path(transaction_id) = id?;
    let Json(req) = payload?;
    if req.signed_xdr.trim().is_empty() {
        return Err(AppError::BadRequest(
            "signed_xdr must contain the base64 transaction envelope".into(),
        ));
    }
    Ok(Json(
        chain_service::submit(&state, transaction_id, &actor, req.signed_xdr.trim()).await?,
    ))
}

// ---------------------------------------------------------------------------
// Transactions
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ListTransactionsQuery {
    pub trade_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub async fn list_transactions(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    query: Result<Query<ListTransactionsQuery>, QueryRejection>,
) -> AppResult<Json<TransactionListResponse>> {
    let Query(query) = query?;
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);
    let (transactions, total) =
        trade_service::list_transactions(&state.db, &actor, query.trade_id, limit, offset).await?;
    Ok(Json(TransactionListResponse {
        transactions,
        total,
    }))
}

pub async fn get_transaction(
    State(state): State<AppState>,
    AuthenticatedActor(actor): AuthenticatedActor,
    id: Result<Path<Uuid>, PathRejection>,
) -> AppResult<Json<Transaction>> {
    let Path(tx_id) = id?;
    Ok(Json(
        trade_service::get_transaction_for_actor(&state.db, tx_id, &actor).await?,
    ))
}
