# Pactora API reference (v1)

Base URL (local): `http://localhost:8080`

- All bodies are JSON (`Content-Type: application/json`).
- **Amounts are decimal strings** (e.g. `"1500.50"`), never floats. Responses use 7 decimal places (`"1500.5000000"`).
- **Timestamps** are ISO-8601 / RFC 3339 in UTC.
- **There is no authentication yet.** Do not expose this API publicly.

TypeScript mirrors of these shapes live in [`frontend/types/trade.ts`](../frontend/types/trade.ts); Rust definitions are in [`backend/src/models/trade.rs`](../backend/src/models/trade.rs).

## Error format

Every error response uses the same shape:

```json
{
  "error": {
    "code": "validation_error",
    "message": "request validation failed",
    "details": [
      { "field": "amount", "message": "must be greater than zero" }
    ]
  }
}
```

| HTTP | `code` | When |
| --- | --- | --- |
| 400 | `bad_request` | Malformed JSON, wrong types, invalid UUID in the path, bad query string |
| 403 | `forbidden` | (assistant) actor lacks the required role |
| 404 | `not_found` | Resource does not exist |
| 409 | `conflict` | (assistant) action not allowed in the trade's current status |
| 422 | `validation_error` | Well-formed request that fails business validation; see `details` |
| 500 | `internal_error` | Unexpected server/database error (details are logged, not returned) |

`details` is present only for `validation_error`.

## Trade object

```json
{
  "id": "c0f190a7-71e6-41c8-8088-b016e2e2dcf3",
  "buyer_id": "GBYRLKHPX3PBRTHR4DAL3AZGVO3QW3G2VYZCJVJZYPATOGL5C32LBYLN",
  "seller_id": "CBQ5KWJGRQOGHYRQAOHGE4DX4HWFKZ25CCJOHDP7HOQVFPBB47LBTONH",
  "description": "400 bags of cocoa beans, Kumasi to Lagos",
  "amount": "18400.0000000",
  "asset": "USDC",
  "network": "testnet",
  "status": "CREATED",
  "delivery_deadline": "2026-12-01T23:59:59Z",
  "created_at": "2026-11-19T08:10:02.335220Z",
  "updated_at": "2026-11-19T08:10:02.335220Z"
}
```

`status` is one of `CREATED`, `ACCEPTED`, `FUNDED`, `SHIPPED`, `COMPLETED`, `CANCELLED`, `DISPUTED`, `REFUNDED`.

---

## `GET /health`

Liveness and database connectivity.

- `200` `{"status":"ok","database":"ok","version":"0.1.0"}`
- `503` `{"status":"degraded","database":"unavailable","version":"0.1.0"}`

## `GET /api/v1/trades`

Lists trades, newest first.

| Query | Type | Default | Notes |
| --- | --- | --- | --- |
| `limit` | integer | 20 | 1–100 |
| `offset` | integer | 0 | ≥ 0 |
| `status` | TradeStatus | none | e.g. `FUNDED` |

Response `200`:

```json
{ "trades": [ /* Trade */ ], "limit": 20, "offset": 0, "total": 1 }
```

## `GET /api/v1/trades/{id}`

- `200` Trade
- `400` when `id` is not a UUID
- `404` when no trade has that id

## `POST /api/v1/trades`

Records a trade agreement in status `CREATED`. **No funds move and no contract is called.**

Request:

```json
{
  "buyer_id": "G… or C…",
  "seller_id": "G… or C…",
  "description": "500 cartons of shea butter, Tamale to Lagos",
  "amount": "2450.75",
  "asset": "USDC",
  "network": "testnet",
  "delivery_deadline": "2026-12-01T23:59:59Z"
}
```

Validation (all errors are reported together):

| Field | Rule |
| --- | --- |
| `buyer_id`, `seller_id` | Valid Stellar account (`G…`) or contract (`C…`) strkey, checksum verified; must differ |
| `description` | 1–1000 characters after trimming |
| `amount` | > 0, ≤ 1,000,000,000, at most 7 decimal places |
| `asset` | Optional, default `USDC`. Supported: `USDC` |
| `network` | Optional, default `testnet`. Supported: `testnet` (mainnet is rejected) |
| `delivery_deadline` | In the future and within 365 days |

Responses: `201` Trade, `400` malformed body, `422` validation errors.

---

## `POST /api/v1/assistant/actions`

Runs one structured assistant action. **Read-only:** returns drafts, status information or unsigned intents. Never signs, submits, persists or sends anything.

> `actor` is **self-declared** until wallet authentication exists. This is why no action here can change state.

Request envelope:

```json
{ "actor": "G… or C…", "action": { "type": "<action>", "...": "params" } }
```

Every response includes `action`, `outcome` and `notices` (caveats the UI should display).

### `create_trade_draft`

Params: the same fields as `POST /api/v1/trades`. The actor must be the buyer or the seller.

```json
{
  "action": "create_trade_draft",
  "outcome": {
    "kind": "trade_draft",
    "draft": { "buyer_id": "…", "seller_id": "…", "description": "…", "amount": "10", "asset": "USDC", "network": "testnet", "delivery_deadline": "…" },
    "requires_user_confirmation": true
  },
  "notices": ["…"]
}
```

### `check_trade_status`

Params: `{ "trade_id": "<uuid>" }`. The actor must be a participant (`403` otherwise).

```json
{
  "kind": "trade_status",
  "trade_id": "…",
  "status": "CREATED",
  "next_steps": [
    { "status": "ACCEPTED", "actor_role": "seller", "contract_function": "accept_trade" },
    { "status": "CANCELLED", "actor_role": "buyer or seller", "contract_function": "cancel_trade" }
  ]
}
```

### `prepare_payment`

Params: `{ "trade_id": "<uuid>" }`. The actor must be the **buyer** (`403`), and the trade must be **ACCEPTED** (`409`).

```json
{
  "kind": "payment_intent",
  "trade_id": "…",
  "payer": "G…", "payee": "C…",
  "amount": "2450.7500000", "asset": "USDC", "network": "testnet",
  "contract_function": "fund_trade",
  "requires_user_signature": true,
  "unsigned_transaction_xdr": null,
  "prepared_at": "…"
}
```

`unsigned_transaction_xdr` is always `null` until the transaction builder is implemented.

### `request_delivery_confirmation`

Params: `{ "trade_id": "<uuid>" }`. The actor must be the **seller** (`403`), and the trade must be **SHIPPED** (`409`). Returns a message drafted for the buyer, with `"sent": false` because there is no notification service yet.

---

## Not yet available

- Authentication and per-user filtering
- Any endpoint that changes a trade's status (by design, see [ARCHITECTURE.md](ARCHITECTURE.md#trade-lifecycle-and-where-it-is-enforced))
- Transaction history
