//! On-chain transaction model.
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "transaction_kind", rename_all = "SCREAMING_SNAKE_CASE")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransactionKind {
    /// Buyer registers the agreement in the escrow contract.
    TradeCreation,
    EscrowFunding,
    PaymentRelease,
    Refund,
    Acceptance,
    Shipment,
    DeliveryConfirmation,
    Dispute,
    Cancellation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "transaction_status", rename_all = "SCREAMING_SNAKE_CASE")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransactionStatus {
    Pending,
    Confirmed,
    Failed,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Transaction {
    pub id: Uuid,
    pub trade_id: Uuid,
    pub kind: TransactionKind,
    #[sqlx(default)]
    pub amount: Option<Decimal>,
    #[sqlx(default)]
    pub asset: Option<String>,
    pub network: String,
    #[sqlx(default)]
    pub tx_hash: Option<String>,
    #[sqlx(default)]
    pub unsigned_xdr: Option<String>,
    pub status: TransactionStatus,
    #[sqlx(default)]
    pub signer_id: Option<String>,
    #[sqlx(default)]
    pub error_message: Option<String>,
    #[sqlx(default)]
    pub submitted_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub confirmed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NewTransaction {
    pub trade_id: Uuid,
    pub kind: TransactionKind,
    pub amount: Option<Decimal>,
    pub asset: Option<String>,
    pub network: String,
    pub tx_hash: Option<String>,
    pub unsigned_xdr: Option<String>,
    pub status: TransactionStatus,
    pub signer_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct TransactionListResponse {
    pub transactions: Vec<Transaction>,
    pub total: i64,
}

/// Request body for `POST /api/v1/transactions/{id}/submit`.
#[derive(Debug, Deserialize)]
pub struct SubmitTransactionRequest {
    /// Base64 `TransactionEnvelope` XDR signed by the wallet.
    pub signed_xdr: String,
}

/// Response returned by lifecycle preparation endpoints.
#[derive(Debug, Serialize)]
pub struct PreparedTransaction {
    pub transaction: Transaction,
    /// Base64 `Transaction` XDR (no signatures) for the wallet to sign.
    pub unsigned_xdr: String,
    /// The network the envelope must be signed for.
    pub network_passphrase: String,
    pub escrow_contract_id: String,
    pub on_chain_trade_id: Option<i64>,
    /// Human-readable action name, e.g. `accept_trade`.
    pub contract_function: String,
}

/// Response returned after a signed envelope is submitted and verified.
#[derive(Debug, Serialize)]
pub struct SubmitTransactionResponse {
    pub transaction: Transaction,
    pub trade: crate::models::trade::Trade,
    /// Latest verified contract state, when available.
    pub on_chain: Option<crate::stellar::OnChainTrade>,
}
