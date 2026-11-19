//! Executes an authorised assistant action. Read-only by design.

use chrono::Utc;
use sqlx::PgPool;

use super::actions::{
    ActionOutcome, AssistantAction, AssistantRequest, AssistantResponse, NextStep, PaymentIntent,
};
use super::authorization;
use crate::errors::{AppError, AppResult, FieldError};
use crate::models::stellar::is_valid_participant_address;
use crate::models::trade::TradeStatus;
use crate::services::trade_service;

const NOTICE_SELF_DECLARED_ACTOR: &str = "Actor identity is self-declared until wallet authentication is implemented; \
     outcomes are informational or unsigned drafts only.";
const NOTICE_NO_EXECUTION: &str =
    "The assistant cannot sign, submit or move funds. Your wallet must authorise every payment.";

pub async fn execute(db: &PgPool, req: AssistantRequest) -> AppResult<AssistantResponse> {
    let actor = req.actor.trim().to_string();
    if !is_valid_participant_address(&actor) {
        return Err(AppError::Validation(vec![FieldError::new(
            "actor",
            "must be a valid Stellar account (G...) or contract (C...) address",
        )]));
    }

    let action_name = req.action.name();
    let outcome = match req.action {
        AssistantAction::CreateTradeDraft(draft_req) => {
            let draft = draft_req.validate(Utc::now())?;
            authorization::authorize_draft(&actor, &draft.buyer_id, &draft.seller_id)?;
            ActionOutcome::TradeDraft {
                draft,
                requires_user_confirmation: true,
            }
        }

        AssistantAction::CheckTradeStatus { trade_id } => {
            let trade = trade_service::get(db, trade_id).await?;
            authorization::require_participant(&actor, &trade)?;
            ActionOutcome::TradeStatus {
                trade_id,
                status: trade.status,
                next_steps: next_steps(trade.status),
            }
        }

        AssistantAction::PreparePayment { trade_id } => {
            let trade = trade_service::get(db, trade_id).await?;
            authorization::authorize_prepare_payment(&actor, &trade)?;
            ActionOutcome::PaymentIntent(PaymentIntent {
                trade_id,
                payer: trade.buyer_id,
                payee: trade.seller_id,
                amount: trade.amount,
                asset: trade.asset,
                network: trade.network,
                contract_function: "fund_trade",
                requires_user_signature: true,
                unsigned_transaction_xdr: None,
                prepared_at: Utc::now(),
            })
        }

        AssistantAction::RequestDeliveryConfirmation { trade_id } => {
            let trade = trade_service::get(db, trade_id).await?;
            authorization::authorize_delivery_confirmation_request(&actor, &trade)?;
            ActionOutcome::DeliveryConfirmationRequest {
                trade_id,
                message: format!(
                    "The seller reports that the goods for trade {trade_id} (\"{}\") have shipped. \
                     Once they arrive as agreed, please confirm delivery in Pactora so the \
                     escrowed {} {} can be released.",
                    trade.description, trade.amount, trade.asset
                ),
                recipient: trade.buyer_id,
                sent: false,
            }
        }
    };

    Ok(AssistantResponse {
        action: action_name,
        outcome,
        notices: vec![NOTICE_SELF_DECLARED_ACTOR, NOTICE_NO_EXECUTION],
    })
}

/// Maps each legal next status to who must sign and which contract call does it.
pub fn next_steps(status: TradeStatus) -> Vec<NextStep> {
    use TradeStatus::*;
    status
        .allowed_next()
        .iter()
        .map(|&next| {
            let (actor_role, contract_function) = match (status, next) {
                (Created, Accepted) => ("seller", "accept_trade"),
                (Created | Accepted, Cancelled) => ("buyer or seller", "cancel_trade"),
                (Accepted, Funded) => ("buyer", "fund_trade"),
                (Funded, Shipped) => ("seller", "mark_shipped"),
                (Funded | Shipped, Disputed) => ("buyer or seller", "initiate_dispute"),
                (Funded, Refunded) => ("seller, or buyer after deadline", "refund_trade"),
                (Shipped, Completed) => (
                    "buyer (confirm_delivery), then buyer or seller",
                    "release_payment",
                ),
                (Disputed, Completed) => ("arbiter", "release_payment"),
                (Disputed, Refunded) => ("arbiter", "refund_trade"),
                _ => unreachable!("allowed_next returned an unmapped transition"),
            };
            NextStep {
                status: next,
                actor_role,
                contract_function,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_legal_transition_has_a_contract_function() {
        // Panics (via unreachable!) if a transition is added without a mapping.
        for s in TradeStatus::ALL {
            assert_eq!(next_steps(s).len(), s.allowed_next().len());
        }
    }
}
