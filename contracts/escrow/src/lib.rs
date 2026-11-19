//! # Pactora escrow contract (starter, unaudited)
//!
//! Holds a buyer's stablecoin payment (e.g. USDC via its Stellar Asset
//! Contract) in escrow until the agreed release conditions are met.
//!
//! ## Lifecycle
//!
//! ```text
//! Created ──accept_trade──▶ Accepted ──fund_trade──▶ Funded ──mark_shipped──▶ Shipped
//!    │                         │                       │                        │
//!    └──────cancel_trade───────┘                       │              confirm_delivery
//!               ▼                                      │                        ▼
//!           Cancelled                                  │              (delivery_confirmed)
//!                                                      │                        │
//!                              initiate_dispute ◀──────┴────────────────────────┤
//!                                     ▼                                release_payment
//!                                  Disputed ──arbiter: release_payment──▶ Completed
//!                                     └─────arbiter: refund_trade───────▶ Refunded
//! ```
//!
//! ## What this contract does NOT do
//!
//! * It does **not** verify physical delivery. `confirm_delivery` is an
//!   attestation by the buyer, nothing more. Logistics/oracle integration is a
//!   future milestone.
//! * It has **not** been audited and must not hold real value.
//! * Dispute resolution is a single trusted `arbiter` address chosen at
//!   creation. That is a placeholder for a real dispute process.
//!
//! ## Authorization model
//!
//! Every state-changing function calls `require_auth()` on the address whose
//! consent the transition needs, *and* checks that the address has the right
//! role for that trade. Both checks are needed: `require_auth` proves the
//! caller signed; the role check proves they are allowed to do this.
#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
};

#[cfg(test)]
mod test;

/// Persistent entries live ~30 days (at ~5s ledgers) and are bumped on access.
const DAY_IN_LEDGERS: u32 = 17_280;
const TRADE_TTL_THRESHOLD: u32 = 7 * DAY_IN_LEDGERS;
const TRADE_TTL_EXTEND_TO: u32 = 30 * DAY_IN_LEDGERS;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    TradeNotFound = 1,
    InvalidAmount = 2,
    /// Buyer, seller and arbiter must be three distinct addresses.
    DuplicateParticipant = 3,
    /// Delivery deadline must be in the future at creation time.
    InvalidDeadline = 4,
    /// The requested transition is not allowed from the trade's current status.
    InvalidStatus = 5,
    /// The (authenticated) caller does not have the role required for this action.
    Unauthorized = 6,
    /// Buyer self-refund is only possible after the delivery deadline has passed.
    DeadlineNotReached = 7,
    /// The buyer has already confirmed delivery; the trade can no longer be disputed.
    DeliveryAlreadyConfirmed = 8,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum TradeStatus {
    Created,
    Accepted,
    Funded,
    Shipped,
    Completed,
    Cancelled,
    Disputed,
    Refunded,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Trade {
    pub id: u64,
    pub buyer: Address,
    pub seller: Address,
    /// Trusted third party who can settle a dispute (placeholder mechanism).
    pub arbiter: Address,
    /// SEP-41 token contract, e.g. the USDC Stellar Asset Contract on testnet.
    pub token: Address,
    /// Amount in the token's base units (USDC on Stellar uses 7 decimals).
    pub amount: i128,
    pub status: TradeStatus,
    /// Ledger timestamp (unix seconds) after which an un-shipped, funded trade
    /// can be refunded by the buyer.
    pub delivery_deadline: u64,
    /// Set when the buyer attests that the goods arrived.
    pub delivery_confirmed: bool,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    /// Monotonic counter for trade ids (instance storage).
    NextTradeId,
    /// One persistent entry per trade.
    Trade(u64),
}

/// Emitted on every status change so off-chain indexers (the Pactora backend)
/// can follow trades without trusting the client.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatusChanged {
    #[topic]
    pub trade_id: u64,
    pub status: TradeStatus,
}

#[contract]
pub struct EscrowContract;

#[contractimpl]
impl EscrowContract {
    /// Buyer proposes a trade. No funds move yet.
    pub fn create_trade(
        env: Env,
        buyer: Address,
        seller: Address,
        arbiter: Address,
        token: Address,
        amount: i128,
        delivery_deadline: u64,
    ) -> Result<u64, Error> {
        buyer.require_auth();

        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if buyer == seller || buyer == arbiter || seller == arbiter {
            return Err(Error::DuplicateParticipant);
        }
        if delivery_deadline <= env.ledger().timestamp() {
            return Err(Error::InvalidDeadline);
        }

        let id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextTradeId)
            .unwrap_or(1);
        env.storage()
            .instance()
            .set(&DataKey::NextTradeId, &(id + 1));

        let trade = Trade {
            id,
            buyer,
            seller,
            arbiter,
            token,
            amount,
            status: TradeStatus::Created,
            delivery_deadline,
            delivery_confirmed: false,
        };
        save_and_emit(&env, &trade);
        Ok(id)
    }

    /// Seller agrees to the terms. Created → Accepted.
    pub fn accept_trade(env: Env, trade_id: u64) -> Result<(), Error> {
        let mut trade = load(&env, trade_id)?;
        trade.seller.require_auth();
        expect_status(&trade, TradeStatus::Created)?;

        trade.status = TradeStatus::Accepted;
        save_and_emit(&env, &trade);
        Ok(())
    }

    /// Buyer deposits `amount` of `token` into this contract. Accepted → Funded.
    pub fn fund_trade(env: Env, trade_id: u64) -> Result<(), Error> {
        let mut trade = load(&env, trade_id)?;
        trade.buyer.require_auth();
        expect_status(&trade, TradeStatus::Accepted)?;

        // State is written before the external token call. Soroban forbids
        // contract re-entry, and a failed transfer reverts the whole
        // transaction, but keeping "effects before interactions" is a cheap habit.
        trade.status = TradeStatus::Funded;
        save_and_emit(&env, &trade);

        token::Client::new(&env, &trade.token).transfer(
            &trade.buyer,
            env.current_contract_address(),
            &trade.amount,
        );
        Ok(())
    }

    /// Seller records that goods were dispatched. Funded → Shipped.
    ///
    /// Not part of the minimal interface in the brief, but the lifecycle has a
    /// SHIPPED state and someone has to move the trade into it.
    pub fn mark_shipped(env: Env, trade_id: u64) -> Result<(), Error> {
        let mut trade = load(&env, trade_id)?;
        trade.seller.require_auth();
        expect_status(&trade, TradeStatus::Funded)?;

        trade.status = TradeStatus::Shipped;
        save_and_emit(&env, &trade);
        Ok(())
    }

    /// Buyer attests the goods arrived as agreed. Requires Shipped.
    ///
    /// This is a *human attestation*, not automated verification.
    pub fn confirm_delivery(env: Env, trade_id: u64) -> Result<(), Error> {
        let mut trade = load(&env, trade_id)?;
        trade.buyer.require_auth();
        expect_status(&trade, TradeStatus::Shipped)?;
        if trade.delivery_confirmed {
            return Err(Error::DeliveryAlreadyConfirmed);
        }

        trade.delivery_confirmed = true;
        save(&env, &trade);
        Ok(())
    }

    /// Pays the escrowed amount to the seller. → Completed.
    ///
    /// * Shipped + delivery confirmed: buyer or seller may trigger it.
    /// * Disputed: only the arbiter may trigger it.
    pub fn release_payment(env: Env, caller: Address, trade_id: u64) -> Result<(), Error> {
        caller.require_auth();
        let mut trade = load(&env, trade_id)?;

        match trade.status {
            TradeStatus::Shipped => {
                if caller != trade.buyer && caller != trade.seller {
                    return Err(Error::Unauthorized);
                }
                if !trade.delivery_confirmed {
                    return Err(Error::InvalidStatus);
                }
            }
            TradeStatus::Disputed => {
                if caller != trade.arbiter {
                    return Err(Error::Unauthorized);
                }
            }
            _ => return Err(Error::InvalidStatus),
        }

        trade.status = TradeStatus::Completed;
        save_and_emit(&env, &trade);
        token::Client::new(&env, &trade.token).transfer(
            &env.current_contract_address(),
            &trade.seller,
            &trade.amount,
        );
        Ok(())
    }

    /// Buyer or seller freezes a funded trade pending arbitration. → Disputed.
    ///
    /// Not allowed once the buyer has confirmed delivery.
    pub fn initiate_dispute(env: Env, caller: Address, trade_id: u64) -> Result<(), Error> {
        caller.require_auth();
        let mut trade = load(&env, trade_id)?;

        if caller != trade.buyer && caller != trade.seller {
            return Err(Error::Unauthorized);
        }
        match trade.status {
            TradeStatus::Funded | TradeStatus::Shipped => {}
            _ => return Err(Error::InvalidStatus),
        }
        if trade.delivery_confirmed {
            return Err(Error::DeliveryAlreadyConfirmed);
        }

        trade.status = TradeStatus::Disputed;
        save_and_emit(&env, &trade);
        Ok(())
    }

    /// Returns the escrowed amount to the buyer. → Refunded.
    ///
    /// Allowed when:
    /// * Funded and the seller voluntarily refunds (caller = seller);
    /// * Funded, deadline passed and still not shipped (caller = buyer);
    /// * Disputed and the arbiter decides for the buyer (caller = arbiter).
    pub fn refund_trade(env: Env, caller: Address, trade_id: u64) -> Result<(), Error> {
        caller.require_auth();
        let mut trade = load(&env, trade_id)?;

        match trade.status {
            TradeStatus::Funded => {
                if caller == trade.seller {
                    // Voluntary refund: always fine.
                } else if caller == trade.buyer {
                    if env.ledger().timestamp() <= trade.delivery_deadline {
                        return Err(Error::DeadlineNotReached);
                    }
                } else {
                    return Err(Error::Unauthorized);
                }
            }
            TradeStatus::Disputed => {
                if caller != trade.arbiter {
                    return Err(Error::Unauthorized);
                }
            }
            _ => return Err(Error::InvalidStatus),
        }

        trade.status = TradeStatus::Refunded;
        save_and_emit(&env, &trade);
        token::Client::new(&env, &trade.token).transfer(
            &env.current_contract_address(),
            &trade.buyer,
            &trade.amount,
        );
        Ok(())
    }

    /// Either party abandons a trade before any funds are deposited. → Cancelled.
    pub fn cancel_trade(env: Env, caller: Address, trade_id: u64) -> Result<(), Error> {
        caller.require_auth();
        let mut trade = load(&env, trade_id)?;

        if caller != trade.buyer && caller != trade.seller {
            return Err(Error::Unauthorized);
        }
        match trade.status {
            TradeStatus::Created | TradeStatus::Accepted => {}
            _ => return Err(Error::InvalidStatus),
        }

        trade.status = TradeStatus::Cancelled;
        save_and_emit(&env, &trade);
        Ok(())
    }

    /// Read-only view of a trade.
    pub fn get_trade(env: Env, trade_id: u64) -> Result<Trade, Error> {
        load(&env, trade_id)
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn load(env: &Env, trade_id: u64) -> Result<Trade, Error> {
    let key = DataKey::Trade(trade_id);
    let trade: Trade = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::TradeNotFound)?;
    env.storage()
        .persistent()
        .extend_ttl(&key, TRADE_TTL_THRESHOLD, TRADE_TTL_EXTEND_TO);
    Ok(trade)
}

fn save(env: &Env, trade: &Trade) {
    let key = DataKey::Trade(trade.id);
    env.storage().persistent().set(&key, trade);
    env.storage()
        .persistent()
        .extend_ttl(&key, TRADE_TTL_THRESHOLD, TRADE_TTL_EXTEND_TO);
}

fn save_and_emit(env: &Env, trade: &Trade) {
    save(env, trade);
    StatusChanged {
        trade_id: trade.id,
        status: trade.status,
    }
    .publish(env);
}

fn expect_status(trade: &Trade, expected: TradeStatus) -> Result<(), Error> {
    if trade.status == expected {
        Ok(())
    } else {
        Err(Error::InvalidStatus)
    }
}
