//! Stellar / Soroban integration.
//!
//! The backend builds **unsigned** contract-invocation transactions, asks
//! Soroban RPC to simulate them (resource footprint, fees and authorization
//! entries), and returns the assembled XDR to the user's wallet. The wallet
//! signs on-device; the backend verifies that signature, submits the signed
//! envelope, and records only what the network reports as successful.
//!
//! Two verification primitives back every lifecycle transition recorded in the
//! database:
//! 1. `getTransaction(hash)` — the user-submitted transaction must be reported
//!    `SUCCESS` by the network.
//! 2. `getLedgerEntries` — the escrow contract's storage for the trade must
//!    reflect the expected post-conditions (status, delivery confirmation,
//!    parties). The DB is a mirror; the chain is the source of truth.

pub mod http_rpc;
pub mod indexer;
pub mod rpc;
pub mod tx;
pub mod xdr;

use serde::Serialize;

/// On-chain escrow trade, decoded from contract storage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnChainTrade {
    pub on_chain_id: u64,
    pub buyer: String,
    pub seller: String,
    pub arbiter: String,
    pub token: String,
    /// Amount in the token's base units (stroops, 7 decimals for USDC).
    pub amount_stroops: i128,
    pub status: OnChainStatus,
    /// Ledger timestamp (unix seconds) of the delivery deadline.
    pub delivery_deadline: u64,
    pub delivery_confirmed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum OnChainStatus {
    Created,
    Accepted,
    Funded,
    Shipped,
    Completed,
    Cancelled,
    Disputed,
    Refunded,
}

impl OnChainStatus {
    /// Parses the symbol the contract emits/stores for the status.
    pub fn from_symbol(s: &str) -> Option<Self> {
        Some(match s {
            "Created" => Self::Created,
            "Accepted" => Self::Accepted,
            "Funded" => Self::Funded,
            "Shipped" => Self::Shipped,
            "Completed" => Self::Completed,
            "Cancelled" => Self::Cancelled,
            "Disputed" => Self::Disputed,
            "Refunded" => Self::Refunded,
            _ => return None,
        })
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Created => "Created",
            Self::Accepted => "Accepted",
            Self::Funded => "Funded",
            Self::Shipped => "Shipped",
            Self::Completed => "Completed",
            Self::Cancelled => "Cancelled",
            Self::Disputed => "Disputed",
            Self::Refunded => "Refunded",
        }
    }
}

/// Result of `getTransaction` for a submitted hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxStatus {
    /// Included in a ledger and successful.
    Success,
    /// Included in a ledger but failed.
    Failed,
    /// Not found (not yet seen, dropped, or invalid hash).
    NotFound,
}
