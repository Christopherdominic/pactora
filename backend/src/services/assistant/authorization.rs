//! Authorization layer for assistant actions.
//!
//! Pure functions, no I/O, so the rules are easy to read and test. These
//! checks are a *usability and safety pre-filter*: the escrow contract still
//! enforces the authoritative rules with `require_auth` on-chain.

use crate::errors::AppError;
use crate::models::trade::{Trade, TradeStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Buyer,
    Seller,
}

pub fn role_of(actor: &str, trade: &Trade) -> Option<Role> {
    if actor == trade.buyer_id {
        Some(Role::Buyer)
    } else if actor == trade.seller_id {
        Some(Role::Seller)
    } else {
        None
    }
}

/// Only trade participants may see or act on a trade.
pub fn require_participant(actor: &str, trade: &Trade) -> Result<Role, AppError> {
    role_of(actor, trade)
        .ok_or_else(|| AppError::Forbidden("actor is not a participant in this trade".into()))
}

/// Buyer only, and only once the seller has accepted (escrow `fund_trade`).
pub fn authorize_prepare_payment(actor: &str, trade: &Trade) -> Result<(), AppError> {
    if require_participant(actor, trade)? != Role::Buyer {
        return Err(AppError::Forbidden(
            "only the buyer can prepare an escrow payment".into(),
        ));
    }
    if trade.status != TradeStatus::Accepted {
        return Err(AppError::Conflict(format!(
            "payment can only be prepared for ACCEPTED trades (current: {:?})",
            trade.status
        )));
    }
    Ok(())
}

/// Seller only, and only after shipment.
pub fn authorize_delivery_confirmation_request(actor: &str, trade: &Trade) -> Result<(), AppError> {
    if require_participant(actor, trade)? != Role::Seller {
        return Err(AppError::Forbidden(
            "only the seller can request delivery confirmation".into(),
        ));
    }
    if trade.status != TradeStatus::Shipped {
        return Err(AppError::Conflict(format!(
            "delivery confirmation can only be requested for SHIPPED trades (current: {:?})",
            trade.status
        )));
    }
    Ok(())
}

/// The actor drafting a trade must be one of its parties.
pub fn authorize_draft(actor: &str, buyer_id: &str, seller_id: &str) -> Result<(), AppError> {
    if actor == buyer_id || actor == seller_id {
        Ok(())
    } else {
        Err(AppError::Forbidden(
            "actor must be the buyer or the seller of the drafted trade".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::trade::tests::account;
    use chrono::Utc;
    use uuid::Uuid;

    fn trade(status: TradeStatus) -> Trade {
        Trade {
            id: Uuid::new_v4(),
            buyer_id: account(1),
            seller_id: account(2),
            description: "test".into(),
            amount: "10".parse().unwrap(),
            asset: "USDC".into(),
            network: "testnet".into(),
            status,
            delivery_deadline: Utc::now(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            on_chain_trade_id: None,
            escrow_contract_id: None,
            arbiter_id: None,
            token_contract_id: None,
            delivery_confirmed: false,
            chain_updated_at: None,
        }
    }

    #[test]
    fn buyer_can_prepare_payment_for_accepted_trade() {
        assert!(authorize_prepare_payment(&account(1), &trade(TradeStatus::Accepted)).is_ok());
    }

    #[test]
    fn seller_and_outsider_cannot_prepare_payment() {
        let t = trade(TradeStatus::Accepted);
        assert!(matches!(
            authorize_prepare_payment(&account(2), &t),
            Err(AppError::Forbidden(_))
        ));
        assert!(matches!(
            authorize_prepare_payment(&account(9), &t),
            Err(AppError::Forbidden(_))
        ));
    }

    #[test]
    fn payment_requires_accepted_status() {
        for s in [
            TradeStatus::Created,
            TradeStatus::Funded,
            TradeStatus::Completed,
        ] {
            assert!(matches!(
                authorize_prepare_payment(&account(1), &trade(s)),
                Err(AppError::Conflict(_))
            ));
        }
    }

    #[test]
    fn delivery_request_is_seller_only_after_shipping() {
        let shipped = trade(TradeStatus::Shipped);
        assert!(authorize_delivery_confirmation_request(&account(2), &shipped).is_ok());
        assert!(authorize_delivery_confirmation_request(&account(1), &shipped).is_err());
        assert!(
            authorize_delivery_confirmation_request(&account(2), &trade(TradeStatus::Funded))
                .is_err()
        );
    }

    #[test]
    fn drafts_require_actor_to_be_a_party() {
        assert!(authorize_draft(&account(1), &account(1), &account(2)).is_ok());
        assert!(authorize_draft(&account(3), &account(1), &account(2)).is_err());
    }
}
