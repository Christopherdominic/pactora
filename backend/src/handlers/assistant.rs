use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
};

use crate::errors::AppResult;
use crate::services::assistant::{
    actions::{AssistantRequest, AssistantResponse},
    executor,
};
use crate::state::AppState;

/// `POST /api/v1/assistant/actions` — run one structured assistant action.
/// Returns drafts, status information or unsigned intents. Never executes payments.
pub async fn run_action(
    State(state): State<AppState>,
    payload: Result<Json<AssistantRequest>, JsonRejection>,
) -> AppResult<Json<AssistantResponse>> {
    let Json(req) = payload?;
    Ok(Json(executor::execute(&state.db, req).await?))
}
