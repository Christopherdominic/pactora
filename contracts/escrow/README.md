# pactora-escrow

Starter Soroban escrow contract for Pactora trades.

> ⚠️ **Experimental and unaudited.** Do not deploy to mainnet or hold real value. Delivery confirmation is a buyer attestation, not automatic verification.

## Lifecycle

```text
Created ──accept_trade──▶ Accepted ──fund_trade──▶ Funded ──mark_shipped──▶ Shipped
   └────────cancel_trade────────┘                    │                        │ confirm_delivery
                ▼                                    │                        ▼
            Cancelled                    initiate_dispute ◀────────── (before confirmation)
                                                     ▼                        │ release_payment
                                                 Disputed ──arbiter──▶ Completed / Refunded
```

## Interface

| Function | Signer |
| --- | --- |
| `create_trade(buyer, seller, arbiter, token, amount, delivery_deadline) -> u64` | buyer |
| `accept_trade(trade_id)` | seller |
| `fund_trade(trade_id)` | buyer (transfers tokens into escrow) |
| `mark_shipped(trade_id)` | seller |
| `confirm_delivery(trade_id)` | buyer |
| `release_payment(caller, trade_id)` | buyer/seller after confirmation; arbiter when disputed |
| `initiate_dispute(caller, trade_id)` | buyer/seller |
| `refund_trade(caller, trade_id)` | seller; buyer after deadline; arbiter when disputed |
| `cancel_trade(caller, trade_id)` | buyer/seller, before funding |
| `get_trade(trade_id) -> Trade` | none |

Errors, events and refund rules are documented in [docs/SMART_CONTRACT_DESIGN.md](../../docs/SMART_CONTRACT_DESIGN.md).

## Test

```bash
cargo test     # 22 tests using soroban-sdk testutils
```

## Build

```bash
stellar contract build    # requires stellar-cli >= 25.2.0
```
