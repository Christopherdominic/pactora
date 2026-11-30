//! Unit tests for the escrow contract, using the official soroban-sdk testutils.
//!
//! Two kinds of authorization failure are covered:
//! 1. *Missing signature*: the right role, but the address never authorised
//!    the call (`require_auth` fails in the host).
//! 2. *Wrong role*: the caller did sign, but is not allowed to perform the
//!    action on this trade (contract returns `Error::Unauthorized`).
#![cfg(test)]
extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger, MockAuth, MockAuthInvoke},
    token::{StellarAssetClient, TokenClient},
    Address, Env, IntoVal,
};

const START_TIME: u64 = 1_700_000_000;
const DEADLINE: u64 = START_TIME + 7 * 24 * 60 * 60;
/// 1,500 USDC expressed in 7-decimal base units.
const AMOUNT: i128 = 1_500 * 10_000_000;

struct Setup {
    env: Env,
    contract_id: Address,
    client: EscrowContractClient<'static>,
    token: TokenClient<'static>,
    buyer: Address,
    seller: Address,
    arbiter: Address,
    outsider: Address,
}

fn setup() -> Setup {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(START_TIME);

    // A test Stellar Asset Contract stands in for USDC.
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_address = sac.address();

    let buyer = Address::generate(&env);
    let seller = Address::generate(&env);
    let arbiter = Address::generate(&env);
    let outsider = Address::generate(&env);
    StellarAssetClient::new(&env, &token_address).mint(&buyer, &(AMOUNT * 2));

    let contract_id = env.register(EscrowContract, ());
    let client = EscrowContractClient::new(&env, &contract_id);
    let token = TokenClient::new(&env, &token_address);

    Setup {
        env,
        contract_id,
        client,
        token,
        buyer,
        seller,
        arbiter,
        outsider,
    }
}

impl Setup {
    fn create(&self) -> u64 {
        self.client.create_trade(
            &self.buyer,
            &self.seller,
            &self.arbiter,
            &self.token.address,
            &AMOUNT,
            &DEADLINE,
        )
    }

    fn create_accepted_funded(&self) -> u64 {
        let id = self.create();
        self.client.accept_trade(&id);
        self.client.fund_trade(&id);
        id
    }

    fn status(&self, id: u64) -> TradeStatus {
        self.client.get_trade(&id).status
    }
}

// ---------------------------------------------------------------------------
// Happy paths
// ---------------------------------------------------------------------------

#[test]
fn full_lifecycle_releases_funds_to_seller() {
    let s = setup();
    let id = s.create();
    assert_eq!(id, 1);
    assert_eq!(s.status(id), TradeStatus::Created);

    s.client.accept_trade(&id);
    assert_eq!(s.status(id), TradeStatus::Accepted);

    s.client.fund_trade(&id);
    assert_eq!(s.status(id), TradeStatus::Funded);
    assert_eq!(s.token.balance(&s.contract_id), AMOUNT);
    assert_eq!(s.token.balance(&s.buyer), AMOUNT); // minted 2x

    s.client.mark_shipped(&id);
    assert_eq!(s.status(id), TradeStatus::Shipped);

    s.client.confirm_delivery(&id);
    assert!(s.client.get_trade(&id).delivery_confirmed);

    s.client.release_payment(&s.seller, &id);
    assert_eq!(s.status(id), TradeStatus::Completed);
    assert_eq!(s.token.balance(&s.seller), AMOUNT);
    assert_eq!(s.token.balance(&s.contract_id), 0);
}

#[test]
fn accept_trade_requires_seller_signature() {
    let s = setup();
    let id = s.create();
    s.client.accept_trade(&id);

    // The last recorded authorization must be the seller's, for accept_trade.
    let auths = s.env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, s.seller);
}

#[test]
fn ids_increment() {
    let s = setup();
    assert_eq!(s.create(), 1);
    assert_eq!(s.create(), 2);
}

#[test]
fn seller_can_voluntarily_refund_funded_trade() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.refund_trade(&s.seller, &id);
    assert_eq!(s.status(id), TradeStatus::Refunded);
    assert_eq!(s.token.balance(&s.buyer), AMOUNT * 2);
}

#[test]
fn buyer_can_refund_after_deadline_if_not_shipped() {
    let s = setup();
    let id = s.create_accepted_funded();

    s.env.ledger().set_timestamp(DEADLINE + 1);
    s.client.refund_trade(&s.buyer, &id);
    assert_eq!(s.status(id), TradeStatus::Refunded);
    assert_eq!(s.token.balance(&s.buyer), AMOUNT * 2);
}

#[test]
fn arbiter_resolves_dispute_with_refund() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.mark_shipped(&id);
    s.client.initiate_dispute(&s.buyer, &id);
    assert_eq!(s.status(id), TradeStatus::Disputed);

    s.client.refund_trade(&s.arbiter, &id);
    assert_eq!(s.status(id), TradeStatus::Refunded);
    assert_eq!(s.token.balance(&s.buyer), AMOUNT * 2);
}

#[test]
fn arbiter_resolves_dispute_with_release() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.initiate_dispute(&s.seller, &id);

    s.client.release_payment(&s.arbiter, &id);
    assert_eq!(s.status(id), TradeStatus::Completed);
    assert_eq!(s.token.balance(&s.seller), AMOUNT);
}

#[test]
fn either_party_can_cancel_before_funding() {
    let s = setup();
    let a = s.create();
    s.client.cancel_trade(&s.buyer, &a);
    assert_eq!(s.status(a), TradeStatus::Cancelled);

    let b = s.create();
    s.client.accept_trade(&b);
    s.client.cancel_trade(&s.seller, &b);
    assert_eq!(s.status(b), TradeStatus::Cancelled);
}

// ---------------------------------------------------------------------------
// Unauthorized transitions
// ---------------------------------------------------------------------------

#[test]
fn accept_trade_signed_by_buyer_instead_of_seller_fails() {
    let s = setup();
    let id = s.create();

    // Only the buyer has signed an `accept_trade` invocation.
    s.env.mock_auths(&[MockAuth {
        address: &s.buyer,
        invoke: &MockAuthInvoke {
            contract: &s.contract_id,
            fn_name: "accept_trade",
            args: (id,).into_val(&s.env),
            sub_invokes: &[],
        },
    }]);
    assert!(s.client.try_accept_trade(&id).is_err());
    assert_eq!(s.status(id), TradeStatus::Created);
}

#[test]
fn fund_trade_without_any_signature_fails() {
    let s = setup();
    let id = s.create();
    s.client.accept_trade(&id);

    s.env.set_auths(&[]); // nobody signs anything
    assert!(s.client.try_fund_trade(&id).is_err());
    assert_eq!(s.token.balance(&s.contract_id), 0);
}

#[test]
fn fund_fails_when_buyer_has_insufficient_balance() {
    let s = setup();
    let poor_buyer = Address::generate(&s.env);
    // Give the buyer some funds, but less than the escrow amount.
    StellarAssetClient::new(&s.env, &s.token.address).mint(&poor_buyer, &(AMOUNT / 2));

    let id = s.client.create_trade(
        &poor_buyer,
        &s.seller,
        &s.arbiter,
        &s.token.address,
        &AMOUNT,
        &DEADLINE,
    );
    s.client.accept_trade(&id);

    // The token transfer fails inside the host, so the whole invocation reverts.
    assert!(s.client.try_fund_trade(&id).is_err());
    assert_eq!(s.status(id), TradeStatus::Accepted);
    assert_eq!(s.token.balance(&s.contract_id), 0);
    assert_eq!(s.token.balance(&poor_buyer), AMOUNT / 2);
}

#[test]
fn outsider_cannot_release_payment() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.mark_shipped(&id);
    s.client.confirm_delivery(&id);

    let res = s.client.try_release_payment(&s.outsider, &id);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
}

#[test]
fn seller_cannot_settle_their_own_dispute() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.initiate_dispute(&s.buyer, &id);

    assert_eq!(
        s.client.try_release_payment(&s.seller, &id),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(
        s.client.try_refund_trade(&s.buyer, &id),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn outsider_cannot_dispute_or_cancel() {
    let s = setup();
    let id = s.create();
    assert_eq!(
        s.client.try_cancel_trade(&s.outsider, &id),
        Err(Ok(Error::Unauthorized))
    );
    s.client.accept_trade(&id);
    s.client.fund_trade(&id);
    assert_eq!(
        s.client.try_initiate_dispute(&s.outsider, &id),
        Err(Ok(Error::Unauthorized))
    );
}

// ---------------------------------------------------------------------------
// Invalid state transitions
// ---------------------------------------------------------------------------

#[test]
fn cannot_fund_before_acceptance() {
    let s = setup();
    let id = s.create();
    assert_eq!(s.client.try_fund_trade(&id), Err(Ok(Error::InvalidStatus)));
}

#[test]
fn cannot_release_before_delivery_confirmed() {
    let s = setup();
    let id = s.create_accepted_funded();
    assert_eq!(
        s.client.try_release_payment(&s.buyer, &id),
        Err(Ok(Error::InvalidStatus))
    );
    s.client.mark_shipped(&id);
    assert_eq!(
        s.client.try_release_payment(&s.seller, &id),
        Err(Ok(Error::InvalidStatus))
    );
}

#[test]
fn buyer_cannot_refund_before_deadline() {
    let s = setup();
    let id = s.create_accepted_funded();
    assert_eq!(
        s.client.try_refund_trade(&s.buyer, &id),
        Err(Ok(Error::DeadlineNotReached))
    );
}

#[test]
fn buyer_cannot_refund_after_shipment_without_dispute() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.mark_shipped(&id);
    s.env.ledger().set_timestamp(DEADLINE + 1);
    assert_eq!(
        s.client.try_refund_trade(&s.buyer, &id),
        Err(Ok(Error::InvalidStatus))
    );
}

#[test]
fn cannot_dispute_after_delivery_confirmed() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.mark_shipped(&id);
    s.client.confirm_delivery(&id);
    assert_eq!(
        s.client.try_initiate_dispute(&s.buyer, &id),
        Err(Ok(Error::DeliveryAlreadyConfirmed))
    );
}

#[test]
fn cannot_cancel_after_funding() {
    let s = setup();
    let id = s.create_accepted_funded();
    assert_eq!(
        s.client.try_cancel_trade(&s.buyer, &id),
        Err(Ok(Error::InvalidStatus))
    );
}

#[test]
fn completed_trade_is_terminal() {
    let s = setup();
    let id = s.create_accepted_funded();
    s.client.mark_shipped(&id);
    s.client.confirm_delivery(&id);
    s.client.release_payment(&s.buyer, &id);

    assert_eq!(
        s.client.try_release_payment(&s.buyer, &id),
        Err(Ok(Error::InvalidStatus))
    );
    assert_eq!(
        s.client.try_refund_trade(&s.seller, &id),
        Err(Ok(Error::InvalidStatus))
    );
}

// ---------------------------------------------------------------------------
// Creation validation
// ---------------------------------------------------------------------------

#[test]
fn create_trade_validates_inputs() {
    let s = setup();
    let c = &s.client;
    let t = &s.token.address;

    assert_eq!(
        c.try_create_trade(&s.buyer, &s.seller, &s.arbiter, t, &0, &DEADLINE),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        c.try_create_trade(&s.buyer, &s.buyer, &s.arbiter, t, &AMOUNT, &DEADLINE),
        Err(Ok(Error::DuplicateParticipant))
    );
    assert_eq!(
        c.try_create_trade(&s.buyer, &s.seller, &s.seller, t, &AMOUNT, &DEADLINE),
        Err(Ok(Error::DuplicateParticipant))
    );
    assert_eq!(
        c.try_create_trade(&s.buyer, &s.seller, &s.arbiter, t, &AMOUNT, &START_TIME),
        Err(Ok(Error::InvalidDeadline))
    );
}

#[test]
fn unknown_trade_returns_not_found() {
    let s = setup();
    assert_eq!(s.client.try_get_trade(&42), Err(Ok(Error::TradeNotFound)));
    assert_eq!(
        s.client.try_accept_trade(&42),
        Err(Ok(Error::TradeNotFound))
    );
}
