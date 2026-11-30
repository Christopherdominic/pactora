use axum::{
    Json,
    extract::{State, rejection::JsonRejection},
    http::{HeaderMap, header::AUTHORIZATION},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    auth::{self, AuthenticatedActor},
    errors::{AppError, AppResult},
    state::AppState,
};

#[derive(Debug, Deserialize)]
pub struct ChallengeRequest {
    address: String,
}

#[derive(Debug, Serialize)]
pub struct ChallengeResponse {
    address: String,
    nonce: String,
    message: String,
    expires_at: DateTime<Utc>,
}

pub async fn create_challenge(
    State(state): State<AppState>,
    payload: Result<Json<ChallengeRequest>, JsonRejection>,
) -> AppResult<Json<ChallengeResponse>> {
    let Json(req) = payload?;
    let (nonce, message, expires_at) =
        auth::issue_challenge(&state.db, &req.address, &state.stellar.network_passphrase).await?;
    Ok(Json(ChallengeResponse {
        address: req.address,
        nonce,
        message,
        expires_at,
    }))
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    address: String,
    nonce: String,
    signature: String,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    access_token: String,
    token_type: &'static str,
    expires_at: DateTime<Utc>,
}

pub async fn login(
    State(state): State<AppState>,
    payload: Result<Json<LoginRequest>, JsonRejection>,
) -> AppResult<Json<LoginResponse>> {
    let Json(req) = payload?;
    let (access_token, expires_at) = auth::authenticate_signature(
        &state.db,
        &req.address,
        &req.nonce,
        &req.signature,
        &state.stellar.network_passphrase,
    )
    .await?;
    Ok(Json(LoginResponse {
        access_token,
        token_type: "Bearer",
        expires_at,
    }))
}

#[derive(Debug, Serialize)]
pub struct SessionResponse {
    address: String,
}

pub async fn current_session(
    AuthenticatedActor(address): AuthenticatedActor,
) -> Json<SessionResponse> {
    Json(SessionResponse { address })
}

pub async fn logout(
    State(state): State<AppState>,
    AuthenticatedActor(_): AuthenticatedActor,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let token = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| AppError::Unauthorized("a bearer session is required".into()))?;

    auth::revoke_session(&state.db, token).await?;
    Ok(Json(serde_json::json!({ "success": true })))
}
