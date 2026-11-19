use axum::{
    Json,
    extract::{
        Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::StatusCode,
};
use chrono::Utc;
use uuid::Uuid;

use crate::errors::AppResult;
use crate::models::trade::{CreateTradeRequest, ListTradesQuery, Trade, TradeListResponse};
use crate::services::trade_service;
use crate::state::AppState;

// Extractors are taken as `Result<_, Rejection>` so malformed input produces
// our structured JSON error instead of axum's default plain-text response.

/// `GET /api/v1/trades?limit=&offset=&status=`
pub async fn list_trades(
    State(state): State<AppState>,
    query: Result<Query<ListTradesQuery>, QueryRejection>,
) -> AppResult<Json<TradeListResponse>> {
    let Query(query) = query?;
    let (limit, offset) = query.validate()?;
    let (trades, total) = trade_service::list(&state.db, query.status, limit, offset).await?;
    Ok(Json(TradeListResponse {
        trades,
        limit,
        offset,
        total,
    }))
}

/// `GET /api/v1/trades/{id}`
pub async fn get_trade(
    State(state): State<AppState>,
    id: Result<Path<Uuid>, PathRejection>,
) -> AppResult<Json<Trade>> {
    let Path(id) = id?;
    Ok(Json(trade_service::get(&state.db, id).await?))
}

/// `POST /api/v1/trades` — creates a trade in `CREATED` status.
///
/// This records the agreement off-chain only. No escrow contract call and no
/// payment happens here.
pub async fn create_trade(
    State(state): State<AppState>,
    payload: Result<Json<CreateTradeRequest>, JsonRejection>,
) -> AppResult<(StatusCode, Json<Trade>)> {
    let Json(req) = payload?;
    let new_trade = req.validate(Utc::now())?;
    let trade = trade_service::create(&state.db, &new_trade).await?;
    tracing::info!(trade_id = %trade.id, "trade created");
    Ok((StatusCode::CREATED, Json(trade)))
}
