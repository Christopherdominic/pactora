//! Short-lived bearer sessions authenticated by SEP-53 Stellar Ed25519 signatures.
//!
//! Contract accounts are deliberately rejected until SEP-45/passkey wallet
//! authentication is integrated. The backend never receives signing secrets.

use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use chrono::{Duration, Utc};
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    errors::{AppError, AppResult},
    state::AppState,
};

const SESSION_LIFETIME_HOURS: i64 = 24;
const CHALLENGE_LIFETIME_MINUTES: i64 = 5;

#[derive(Debug, Clone)]
pub struct AuthenticatedActor(pub String);

impl FromRequestParts<AppState> for AuthenticatedActor {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .filter(|value| !value.is_empty())
            .ok_or_else(|| AppError::Unauthorized("a bearer session is required".into()))?;

        let address = authenticate_token(&state.db, token).await?;
        Ok(Self(address))
    }
}

pub fn challenge_message(address: &str, nonce: &str, network: &str) -> String {
    format!("Pactora sign-in\nAddress: {address}\nNonce: {nonce}\nNetwork: {network}")
}

pub async fn revoke_session(db: &PgPool, token: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
        .bind(hash_token(token))
        .execute(db)
        .await?;
    Ok(())
}

pub async fn issue_challenge(
    db: &PgPool,
    address: &str,
    network: &str,
) -> AppResult<(String, String, chrono::DateTime<Utc>)> {
    if !matches!(
        stellar_strkey::Strkey::from_string(address),
        Ok(stellar_strkey::Strkey::PublicKeyEd25519(_))
    ) {
        return Err(AppError::Validation(vec![crate::errors::FieldError::new(
            "address",
            "must be a Stellar G... account address; contract wallets are not yet supported",
        )]));
    }

    let nonce = Uuid::new_v4().to_string();
    let expires_at = Utc::now() + Duration::minutes(CHALLENGE_LIFETIME_MINUTES);
    sqlx::query("INSERT INTO auth_challenges (address, nonce, expires_at) VALUES ($1, $2, $3)")
        .bind(address)
        .bind(&nonce)
        .bind(expires_at)
        .execute(db)
        .await?;

    Ok((
        nonce.clone(),
        challenge_message(address, &nonce, network),
        expires_at,
    ))
}

pub async fn authenticate_signature(
    db: &PgPool,
    address: &str,
    nonce: &str,
    signature_base64: &str,
    network: &str,
) -> AppResult<(String, chrono::DateTime<Utc>)> {
    let public_key = match stellar_strkey::Strkey::from_string(address) {
        Ok(stellar_strkey::Strkey::PublicKeyEd25519(key)) => key,
        _ => {
            return Err(AppError::Unauthorized(
                "unsupported Stellar account address".into(),
            ));
        }
    };

    let challenge_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM auth_challenges \
         WHERE address = $1 AND nonce = $2 AND consumed_at IS NULL AND expires_at > now()",
    )
    .bind(address)
    .bind(nonce)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| {
        AppError::Unauthorized("challenge is missing, expired, or already used".into())
    })?;

    let signature_bytes =
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, signature_base64)
            .map_err(|_| AppError::Unauthorized("signature must be valid base64".into()))?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|_| AppError::Unauthorized("signature has an invalid length".into()))?;
    let verifying_key = VerifyingKey::from_bytes(&public_key.0)
        .map_err(|_| AppError::Unauthorized("invalid Stellar account public key".into()))?;
    let message = challenge_message(address, nonce, network);
    let mut payload = b"Stellar Signed Message:\n".to_vec();
    payload.extend_from_slice(message.as_bytes());
    let message_hash = Sha256::digest(payload);
    verifying_key
        .verify_strict(&message_hash, &signature)
        .map_err(|_| AppError::Unauthorized("signature does not match the challenge".into()))?;

    let mut tx = db.begin().await?;
    let consumed = sqlx::query(
        "UPDATE auth_challenges SET consumed_at = now() \
         WHERE id = $1 AND consumed_at IS NULL AND expires_at > now()",
    )
    .bind(challenge_id)
    .execute(&mut *tx)
    .await?;
    if consumed.rows_affected() != 1 {
        return Err(AppError::Unauthorized(
            "challenge has expired or was already used".into(),
        ));
    }

    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (address) VALUES ($1) \
         ON CONFLICT (address) DO UPDATE SET updated_at = now() RETURNING id",
    )
    .bind(address)
    .fetch_one(&mut *tx)
    .await?;

    let token = format!("{}.{}", Uuid::new_v4(), Uuid::new_v4());
    let token_hash = hash_token(&token);
    let session_expires_at = Utc::now() + Duration::hours(SESSION_LIFETIME_HOURS);
    sqlx::query("INSERT INTO sessions (user_id, token_hash, expires_at) VALUES ($1, $2, $3)")
        .bind(user_id)
        .bind(token_hash)
        .bind(session_expires_at)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok((token, session_expires_at))
}

async fn authenticate_token(db: &PgPool, token: &str) -> AppResult<String> {
    let token_hash = hash_token(token);
    sqlx::query_scalar(
        "SELECT u.address FROM sessions s \
         JOIN users u ON u.id = s.user_id \
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| AppError::Unauthorized("session is invalid or expired".into()))
}

fn hash_token(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}
