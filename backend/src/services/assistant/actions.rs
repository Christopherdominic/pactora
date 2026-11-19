//! The closed set of structured actions the assistant may request, and the
//! outcomes it may return.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::trade::{CreateTradeRequest, NewTrade, TradeStatus};

/// Request body for `POST /api/v1/assistant/actions`.
#[derive(Debug, Deserialize)]
pub struct AssistantRequest {
    /// Stellar address of the person the assistant is acting for.
    ///
    /// WARNING: until wallet-based authentication exists (see roadmap), this
    /// is self-declared. That is acceptable only because every outcome is a
    /// read-only answer or an unsigned draft. Do not add executing actions
    /// before real authentication lands.
    pub actor: String,
    pub action: AssistantAction,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AssistantAction {
    /// Validate trade terms and return a draft for the user to review. Not saved.
    CreateTradeDraft(CreateTradeRequest),
    /// Report a trade's status and what can legally happen next.
    CheckTradeStatus { trade_id: Uuid },
    /// Prepare (but never sign or submit) an escrow funding intent.
    PreparePayment { trade_id: Uuid },
    /// Draft a reminder to the buyer to confirm delivery. Not sent.
    RequestDeliveryConfirmation { trade_id: Uuid },
}

impl AssistantAction {
    pub fn name(&self) -> &'static str {
        match self {
            Self::CreateTradeDraft(_) => "create_trade_draft",
            Self::CheckTradeStatus { .. } => "check_trade_status",
            Self::PreparePayment { .. } => "prepare_payment",
            Self::RequestDeliveryConfirmation { .. } => "request_delivery_confirmation",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActionOutcome {
    TradeDraft {
        draft: NewTrade,
        /// The user must explicitly submit the draft via `POST /api/v1/trades`.
        requires_user_confirmation: bool,
    },
    TradeStatus {
        trade_id: Uuid,
        status: TradeStatus,
        next_steps: Vec<NextStep>,
    },
    PaymentIntent(PaymentIntent),
    DeliveryConfirmationRequest {
        trade_id: Uuid,
        recipient: String,
        message: String,
        /// Always false for now: there is no notification service yet.
        sent: bool,
    },
}

#[derive(Debug, Serialize, PartialEq)]
pub struct NextStep {
    pub status: TradeStatus,
    /// Which participant must sign to make this happen.
    pub actor_role: &'static str,
    /// Escrow contract function that performs the transition.
    pub contract_function: &'static str,
}

/// Everything a wallet needs to build the escrow `fund_trade` call, and
/// nothing that lets the backend or the assistant execute it.
#[derive(Debug, Serialize)]
pub struct PaymentIntent {
    pub trade_id: Uuid,
    pub payer: String,
    pub payee: String,
    pub amount: Decimal,
    pub asset: String,
    pub network: String,
    pub contract_function: &'static str,
    pub requires_user_signature: bool,
    /// Unsigned Soroban transaction. `None` until the backend can simulate and
    /// assemble contract calls (planned, see docs/DEVELOPMENT_ROADMAP.md).
    pub unsigned_transaction_xdr: Option<String>,
    pub prepared_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct AssistantResponse {
    pub action: &'static str,
    pub outcome: ActionOutcome,
    /// Human-readable caveats the UI should display alongside the outcome.
    pub notices: Vec<&'static str>,
}
