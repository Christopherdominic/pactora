# Escrow smart contract design

Source: [`contracts/escrow/src/lib.rs`](../contracts/escrow/src/lib.rs) · Tests: [`contracts/escrow/src/test.rs`](../contracts/escrow/src/test.rs)

> **Status:** 23 passing unit tests; deployed to Testnet at `CC2VEPUDIWAF76O3WLPBOF2KT5B5WM2KGY6B66KFGYMBS5N4HDHHQDNE` and connected to the API. **Not audited, not production-ready.**

## Goals

- Hold a buyer's payment (any SEP-41 token; USDC in practice) so that neither party can take it unilaterally.
- Make every allowed transition explicit, authorised and testable.
- Emit an event on every status change so the backend can index state instead of trusting clients.

## Non-goals (for now)

- **Verifying physical delivery.** `confirm_delivery` records the buyer's attestation only.
- **A real dispute process.** A single `arbiter` address, fixed when the trade is created, settles disputes. This is a placeholder.
- **Fees, partial releases, milestones, multi-asset trades.**
- **Upgradeability and admin controls.**

## Data model

```rust
pub struct Trade {
    pub id: u64,                  // sequential, per contract instance
    pub buyer: Address,
    pub seller: Address,
    pub arbiter: Address,         // trusted dispute resolver (placeholder)
    pub token: Address,           // SEP-41 token, e.g. USDC SAC
    pub amount: i128,             // token base units (USDC: 7 decimals)
    pub status: TradeStatus,
    pub delivery_deadline: u64,   // ledger timestamp, unix seconds
    pub delivery_confirmed: bool, // buyer attestation
}
```

Storage:

| Key | Storage | Notes |
| --- | --- | --- |
| `NextTradeId` | instance | counter, starts at 1 |
| `Trade(u64)` | persistent | TTL extended to ~30 days on every read and write |

## Interface

| Function | Who must sign | From → To | Effect |
| --- | --- | --- | --- |
| `create_trade(buyer, seller, arbiter, token, amount, deadline) -> u64` | buyer | → Created | Validates amount > 0, three distinct parties, deadline in the future |
| `accept_trade(id)` | seller | Created → Accepted | |
| `fund_trade(id)` | buyer | Accepted → Funded | Transfers `amount` from buyer to the contract |
| `mark_shipped(id)` | seller | Funded → Shipped | *(added; the brief's lifecycle needs it)* |
| `confirm_delivery(id)` | buyer | Shipped (flag) | Sets `delivery_confirmed = true` |
| `release_payment(caller, id)` | buyer or seller if Shipped + confirmed; arbiter if Disputed | → Completed | Transfers to the seller |
| `initiate_dispute(caller, id)` | buyer or seller | Funded/Shipped → Disputed | Not allowed after delivery is confirmed |
| `refund_trade(caller, id)` | seller (Funded); buyer if Funded and past deadline; arbiter (Disputed) | → Refunded | Transfers back to the buyer |
| `cancel_trade(caller, id)` | buyer or seller | Created/Accepted → Cancelled | No funds involved |
| `get_trade(id) -> Trade` | none | | Read-only |

### Authorization pattern

Functions where several roles may act take an explicit `caller: Address` and then:

1. `caller.require_auth()`: proves the caller signed this invocation.
2. Compare `caller` to `trade.buyer` / `trade.seller` / `trade.arbiter`: proves the caller is allowed.

Both checks are needed. Signing alone doesn't grant a role, and claiming a role without signing is rejected by the host.

### Refund conditions

| Situation | Who may refund |
| --- | --- |
| Funded, before deadline | Seller only (voluntary) |
| Funded, after deadline, not shipped | Seller, or buyer |
| Shipped | Nobody directly; a dispute must be opened first |
| Disputed | Arbiter only |

### Errors

| Code | Name | Meaning |
| --- | --- | --- |
| 1 | `TradeNotFound` | Unknown trade id |
| 2 | `InvalidAmount` | Amount ≤ 0 |
| 3 | `DuplicateParticipant` | Buyer, seller and arbiter are not distinct |
| 4 | `InvalidDeadline` | Deadline not in the future |
| 5 | `InvalidStatus` | Transition not allowed from the current status |
| 6 | `Unauthorized` | Caller signed but has the wrong role |
| 7 | `DeadlineNotReached` | Buyer refund attempted before the deadline |
| 8 | `DeliveryAlreadyConfirmed` | Dispute or re-confirmation after confirmation |

### Events

`StatusChanged { #[topic] trade_id: u64, status: TradeStatus }` is published on every status change (via `#[contractevent]`).

## Safety notes

- **Effects before interactions.** Status is written before token transfers. Soroban forbids re-entry and reverts the whole transaction if a transfer fails, but the ordering costs nothing.
- **`overflow-checks = true`** in the release profile.
- **Terminal states** (Completed, Cancelled, Refunded) have no exits; this is tested.
- **The arbiter is trusted.** A compromised arbiter could send disputed funds to either party. Replacing this with a multi-party or time-locked process is on the roadmap.
- **Token trust.** The contract trusts the `token` address supplied at creation. The backend should only offer known token contracts (USDC SAC).

## Test coverage

`make contract-test` runs 23 tests, including:

- the full happy path with balance checks;
- the seller's signature being required for `accept_trade` (via `env.auths()`);
- wrong signer (`mock_auths` with the buyer instead of the seller) failing;
- no signature at all (`set_auths(&[])`) failing for `fund_trade`;
- outsiders being rejected for release, dispute and cancel; sellers being unable to settle their own dispute;
- invalid transitions: fund before accept, release before confirmation, refund before deadline, refund after shipping, cancel after funding, dispute after confirmation, actions on terminal trades;
- creation validation and unknown ids.

## Building and deploying

```bash
make contract-build    # requires stellar-cli >= 25.2.0 (soroban-sdk 29 enforces this)
```

See the README's [Stellar Testnet setup](../README.md#stellar-testnet-setup) for deployment commands.

## Open questions

- One contract instance per platform (current design) or one per trade?
- Should `release_payment` happen automatically inside `confirm_delivery`? It is kept separate so a future policy signer or agent can trigger release under explicit limits.
- Arbiter selection and incentives; time-boxed disputes with a default outcome.
- An optional buyer auto-confirm window after shipping, so sellers aren't stuck when a buyer goes silent.
