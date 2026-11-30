//! Trade domain model, request validation and the trade state machine.

use chrono::{DateTime, Duration, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::stellar::{SUPPORTED_ASSETS, SUPPORTED_NETWORKS, is_valid_participant_address};
use crate::errors::{AppError, FieldError};

// ---------------------------------------------------------------------------
// Status / state machine
// ---------------------------------------------------------------------------

/// Trade lifecycle. Must stay in sync with:
/// * the `trade_status` Postgres enum + transition trigger (migrations/)
/// * `TradeStatus` in `contracts/escrow/src/lib.rs`
/// * `TradeStatus` in `frontend/types/trade.ts`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "trade_status", rename_all = "SCREAMING_SNAKE_CASE")]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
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

impl TradeStatus {
    pub const ALL: [TradeStatus; 8] = [
        Self::Created,
        Self::Accepted,
        Self::Funded,
        Self::Shipped,
        Self::Completed,
        Self::Cancelled,
        Self::Disputed,
        Self::Refunded,
    ];

    /// The only legal transitions. Anything else is rejected. On-chain, the
    /// escrow contract enforces the same rules with signatures.
    pub fn allowed_next(self) -> &'static [TradeStatus] {
        use TradeStatus::*;
        match self {
            Created => &[Accepted, Cancelled],
            Accepted => &[Funded, Cancelled],
            Funded => &[Shipped, Disputed, Refunded],
            Shipped => &[Completed, Disputed],
            Disputed => &[Completed, Refunded],
            Completed | Cancelled | Refunded => &[],
        }
    }

    pub fn can_transition_to(self, next: TradeStatus) -> bool {
        self.allowed_next().contains(&next)
    }

    pub fn is_terminal(self) -> bool {
        self.allowed_next().is_empty()
    }
}

// ---------------------------------------------------------------------------
// Trade entity
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Trade {
    pub id: Uuid,
    pub buyer_id: String,
    pub seller_id: String,
    pub description: String,
    /// Serialised as a JSON string (e.g. `"1500.00"`) to avoid float rounding.
    pub amount: Decimal,
    pub asset: String,
    pub network: String,
    pub status: TradeStatus,
    pub delivery_deadline: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Smart-contract trade id. `None` until the buyer-signed `create_trade`
    /// transaction has been confirmed and verified on-chain.
    #[sqlx(default)]
    pub on_chain_trade_id: Option<i64>,
    #[sqlx(default)]
    pub escrow_contract_id: Option<String>,
    /// Trusted arbiter address recorded on-chain for this trade.
    #[sqlx(default)]
    pub arbiter_id: Option<String>,
    /// SEP-41 token contract (USDC SAC on Testnet).
    #[sqlx(default)]
    pub token_contract_id: Option<String>,
    /// Buyer's on-chain delivery attestation (`confirm_delivery`).
    #[sqlx(default)]
    pub delivery_confirmed: bool,
    /// Last time this row was reconciled with contract storage.
    #[sqlx(default)]
    pub chain_updated_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Create request -> validated NewTrade
// ---------------------------------------------------------------------------

pub const MAX_DESCRIPTION_CHARS: usize = 1000;
/// Stellar assets have 7 decimal places.
pub const MAX_AMOUNT_SCALE: u32 = 7;
/// Sanity cap for the experimental testnet build.
pub const MAX_AMOUNT: Decimal = Decimal::from_parts(1_000_000_000, 0, 0, false, 0);
pub const MAX_DEADLINE_DAYS: i64 = 365;

#[derive(Debug, Clone, Deserialize)]
pub struct CreateTradeRequest {
    pub buyer_id: String,
    pub seller_id: String,
    pub description: String,
    /// Accepts `"1500.50"` (preferred) or a JSON number.
    pub amount: Decimal,
    /// Defaults to `USDC`.
    #[serde(default)]
    pub asset: Option<String>,
    /// Defaults to `testnet`.
    #[serde(default)]
    pub network: Option<String>,
    pub delivery_deadline: DateTime<Utc>,
}

/// A trade that has passed validation and can be inserted.
/// ("Parse, don't validate": services only ever accept this type.)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct NewTrade {
    pub buyer_id: String,
    pub seller_id: String,
    pub description: String,
    pub amount: Decimal,
    pub asset: String,
    pub network: String,
    pub delivery_deadline: DateTime<Utc>,
    /// Trusted arbiter configured for new trades (also recorded on-chain).
    pub arbiter_id: Option<String>,
}

impl CreateTradeRequest {
    /// Validates every field and collects *all* problems, so the UI can show
    /// them at once. `now` is injected to keep this pure and testable.
    pub fn validate(self, now: DateTime<Utc>) -> Result<NewTrade, AppError> {
        let mut errors = Vec::new();

        let buyer_id = self.buyer_id.trim().to_string();
        let seller_id = self.seller_id.trim().to_string();
        if !is_valid_participant_address(&buyer_id) {
            errors.push(FieldError::new(
                "buyer_id",
                "must be a valid Stellar account (G...) or contract (C...) address",
            ));
        }
        if !is_valid_participant_address(&seller_id) {
            errors.push(FieldError::new(
                "seller_id",
                "must be a valid Stellar account (G...) or contract (C...) address",
            ));
        }
        if !buyer_id.is_empty() && buyer_id == seller_id {
            errors.push(FieldError::new(
                "seller_id",
                "buyer and seller must be different",
            ));
        }

        let description = self.description.trim().to_string();
        let desc_len = description.chars().count();
        if desc_len == 0 {
            errors.push(FieldError::new("description", "is required"));
        } else if desc_len > MAX_DESCRIPTION_CHARS {
            errors.push(FieldError::new(
                "description",
                format!("must be at most {MAX_DESCRIPTION_CHARS} characters"),
            ));
        }

        let amount = self.amount.normalize();
        if amount <= Decimal::ZERO {
            errors.push(FieldError::new("amount", "must be greater than zero"));
        } else if amount > MAX_AMOUNT {
            errors.push(FieldError::new(
                "amount",
                format!("must be at most {MAX_AMOUNT}"),
            ));
        }
        if amount.scale() > MAX_AMOUNT_SCALE {
            errors.push(FieldError::new(
                "amount",
                format!("must have at most {MAX_AMOUNT_SCALE} decimal places"),
            ));
        }

        let asset = self
            .asset
            .map(|a| a.trim().to_uppercase())
            .unwrap_or_else(|| "USDC".into());
        if !SUPPORTED_ASSETS.contains(&asset.as_str()) {
            errors.push(FieldError::new(
                "asset",
                format!(
                    "unsupported asset; supported: {}",
                    SUPPORTED_ASSETS.join(", ")
                ),
            ));
        }

        let network = self
            .network
            .map(|n| n.trim().to_lowercase())
            .unwrap_or_else(|| "testnet".into());
        if !SUPPORTED_NETWORKS.contains(&network.as_str()) {
            errors.push(FieldError::new(
                "network",
                format!(
                    "unsupported network; supported: {}",
                    SUPPORTED_NETWORKS.join(", ")
                ),
            ));
        }

        if self.delivery_deadline <= now {
            errors.push(FieldError::new(
                "delivery_deadline",
                "must be in the future",
            ));
        } else if self.delivery_deadline > now + Duration::days(MAX_DEADLINE_DAYS) {
            errors.push(FieldError::new(
                "delivery_deadline",
                format!("must be within {MAX_DEADLINE_DAYS} days"),
            ));
        }

        if !errors.is_empty() {
            return Err(AppError::Validation(errors));
        }

        Ok(NewTrade {
            buyer_id,
            seller_id,
            description,
            amount,
            asset,
            network,
            delivery_deadline: self.delivery_deadline,
            arbiter_id: None,
        })
    }
}

// ---------------------------------------------------------------------------
// Listing
// ---------------------------------------------------------------------------

pub const DEFAULT_PAGE_SIZE: i64 = 20;
pub const MAX_PAGE_SIZE: i64 = 100;

#[derive(Debug, Default, Deserialize)]
pub struct ListTradesQuery {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub status: Option<TradeStatus>,
}

impl ListTradesQuery {
    pub fn validate(&self) -> Result<(i64, i64), AppError> {
        let limit = self.limit.unwrap_or(DEFAULT_PAGE_SIZE);
        let offset = self.offset.unwrap_or(0);
        let mut errors = Vec::new();
        if !(1..=MAX_PAGE_SIZE).contains(&limit) {
            errors.push(FieldError::new(
                "limit",
                format!("must be between 1 and {MAX_PAGE_SIZE}"),
            ));
        }
        if offset < 0 {
            errors.push(FieldError::new("offset", "must be zero or greater"));
        }
        if errors.is_empty() {
            Ok((limit, offset))
        } else {
            Err(AppError::Validation(errors))
        }
    }
}

#[derive(Debug, Serialize)]
pub struct TradeListResponse {
    pub trades: Vec<Trade>,
    pub limit: i64,
    pub offset: i64,
    pub total: i64,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use stellar_strkey::{Contract, Strkey, ed25519::PublicKey};

    /// Deterministic, checksum-valid test addresses.
    pub fn account(seed: u8) -> String {
        Strkey::PublicKeyEd25519(PublicKey([seed; 32]))
            .to_string()
            .as_str()
            .to_owned()
    }
    pub fn contract(seed: u8) -> String {
        Strkey::Contract(Contract([seed; 32]))
            .to_string()
            .as_str()
            .to_owned()
    }

    fn now() -> DateTime<Utc> {
        "2026-11-19T12:00:00Z".parse().unwrap()
    }

    fn valid_request() -> CreateTradeRequest {
        CreateTradeRequest {
            buyer_id: account(1),
            seller_id: contract(2),
            description: "200 bags of cocoa beans, Grade A".into(),
            amount: "1500.50".parse().unwrap(),
            asset: None,
            network: None,
            delivery_deadline: now() + Duration::days(14),
        }
    }

    fn field_errors(err: AppError) -> Vec<String> {
        match err {
            AppError::Validation(v) => v.into_iter().map(|e| e.field).collect(),
            other => panic!("expected validation error, got {other:?}"),
        }
    }

    #[test]
    fn valid_request_applies_defaults() {
        let t = valid_request().validate(now()).unwrap();
        assert_eq!(t.asset, "USDC");
        assert_eq!(t.network, "testnet");
        assert_eq!(t.amount.to_string(), "1500.5");
    }

    #[test]
    fn rejects_invalid_fields_and_reports_all_of_them() {
        let mut r = valid_request();
        r.buyer_id = "nope".into();
        r.description = "   ".into();
        r.amount = Decimal::ZERO;
        r.network = Some("mainnet".into());
        r.delivery_deadline = now() - Duration::hours(1);
        let fields = field_errors(r.validate(now()).unwrap_err());
        for f in [
            "buyer_id",
            "description",
            "amount",
            "network",
            "delivery_deadline",
        ] {
            assert!(fields.contains(&f.to_string()), "missing error for {f}");
        }
    }

    #[test]
    fn rejects_same_buyer_and_seller() {
        let mut r = valid_request();
        r.seller_id = r.buyer_id.clone();
        assert_eq!(field_errors(r.validate(now()).unwrap_err()), ["seller_id"]);
    }

    #[test]
    fn rejects_too_many_decimals() {
        let mut r = valid_request();
        r.amount = "1.00000001".parse().unwrap();
        assert_eq!(field_errors(r.validate(now()).unwrap_err()), ["amount"]);
    }

    #[test]
    fn rejects_unsupported_asset() {
        let mut r = valid_request();
        r.asset = Some("XLM".into());
        assert_eq!(field_errors(r.validate(now()).unwrap_err()), ["asset"]);
    }

    #[test]
    fn happy_path_transitions() {
        use TradeStatus::*;
        let path = [Created, Accepted, Funded, Shipped, Completed];
        for pair in path.windows(2) {
            assert!(
                pair[0].can_transition_to(pair[1]),
                "{:?}->{:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    fn rejects_skipping_and_reversing_states() {
        use TradeStatus::*;
        assert!(!Created.can_transition_to(Funded)); // must be accepted first
        assert!(!Accepted.can_transition_to(Completed)); // must be funded + shipped
        assert!(!Funded.can_transition_to(Completed)); // must ship first
        assert!(!Funded.can_transition_to(Cancelled)); // funded trades refund, not cancel
        assert!(!Shipped.can_transition_to(Refunded)); // needs a dispute
        assert!(!Completed.can_transition_to(Created));
    }

    #[test]
    fn terminal_states_have_no_exits() {
        for s in TradeStatus::ALL {
            let terminal = matches!(
                s,
                TradeStatus::Completed | TradeStatus::Cancelled | TradeStatus::Refunded
            );
            assert_eq!(s.is_terminal(), terminal, "{s:?}");
        }
    }

    #[test]
    fn list_query_bounds() {
        assert_eq!(ListTradesQuery::default().validate().unwrap(), (20, 0));
        let q = ListTradesQuery {
            limit: Some(0),
            offset: Some(-1),
            status: None,
        };
        assert!(q.validate().is_err());
    }
}
