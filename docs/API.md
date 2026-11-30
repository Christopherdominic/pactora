# Pactora API reference (v1)

Base URL (local): `http://localhost:8080`

- All bodies are JSON (`Content-Type: application/json`).
- **Amounts are decimal strings** (e.g. `"1500.50"`), never floats. Responses use 7 decimal places (`"1500.5000000"`).
- **Timestamps** are ISO-8601 / RFC 3339 in UTC.
- Protected routes require `Authorization: Bearer <access_token>`. Tokens are
  issued after the wallet signs a one-time challenge and expire after 24 hours.
  Authentication currently supports Stellar `G...` Ed25519 accounts only;
  Soroban contract wallets/passkeys are not supported yet.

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
| 401 | `unauthorized` | Missing, expired, or invalid wallet session |
| 404 | `not_found` | Resource does not exist |
| 409 | `conflict` | (assistant) action not allowed in the trade's current status |
| 503 | `service_unavailable` | Lifecycle writes are disabled until chain state is authoritatively synchronized |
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
  "updated_at": "2026-11-19T08:10:02.335220Z",
  "on_chain_trade_id": 5,
  "escrow_contract_id": "CC2VEPUDIWAF76O3WLPBOF2KT5B5WM2KGY6B66KFGYMBS5N4HDHHQDNE",
  "arbiter_id": "GBMDBC724YAO6VJYEIMJF2IEEM2VCW24UXUCZV2WUCJUSTTZHQDPG7GD",
  "token_contract_id": "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA",
  "delivery_confirmed": true,
  "chain_updated_at": "2026-11-30T18:12:20Z"
}
```

`status` is one of `CREATED`, `ACCEPTED`, `FUNDED`, `SHIPPED`, `COMPLETED`, `CANCELLED`, `DISPUTED`, `REFUNDED`. The chain fields are `null`/`false` until the trade is registered in escrow; they are written only after verified contract state is read.

---

## `GET /health`

Liveness and database connectivity.

- `200` `{"status":"ok","database":"ok","version":"0.1.0"}`
- `503` `{"status":"degraded","database":"unavailable","version":"0.1.0"}`

## Wallet authentication

### `POST /api/v1/auth/challenge`

Request: `{"address":"G..."}`. Only checksum-valid Ed25519 account addresses
are accepted (not `C...` contract wallets).

Response contains a one-time `nonce`, the exact UTF-8 `message` to sign, and
`expires_at` (five minutes). The message binds the address, nonce, and Stellar
network passphrase. Sign the message using SEP-53 (`SHA-256` of
`Stellar Signed Message:\n` followed by the UTF-8 message), as Freighter does.
Never send a secret seed or private key to Pactora.

### `POST /api/v1/auth/login`

Request: `{"address":"G...","nonce":"...","signature":"<base64 Ed25519 signature>"}`.
The challenge is consumed once and cannot be replayed. A successful response
returns a 24-hour bearer token. The frontend's same-origin BFF stores this token
in an HttpOnly, SameSite=Strict cookie and attaches it to server-to-server API
requests; browser JavaScript never receives the bearer token. Direct API clients
must protect the token and send it in the `Authorization` header. The database
stores only its SHA-256 hash.

### `GET /api/v1/auth/session`

Requires a bearer session. Returns the authenticated Stellar address.

### `POST /api/v1/auth/logout`

Requires a bearer session and revokes it immediately.

All trade reads are scoped to the authenticated participant. Trade creation
requires the authenticated address to be the buyer.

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
Requires the buyer's bearer session and the request's `buyer_id` must match it.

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

## Escrow lifecycle

All lifecycle routes require a bearer session and are scoped to a participant.
The backend simulates and assembles the exact Soroban invocation; **it never
signs**. The client signs the returned envelope in Freighter and submits it.

### Prepare routes

| Method | Path | Contract call | Required signer |
| --- | --- | --- | --- |
| `POST` | `/api/v1/trades/{id}/create-escrow` | `create_trade` | buyer |
| `POST` | `/api/v1/trades/{id}/accept` | `accept_trade` | seller |
| `POST` | `/api/v1/trades/{id}/fund` | `fund_trade` | buyer |
| `POST` | `/api/v1/trades/{id}/ship` | `mark_shipped` | seller |
| `POST` | `/api/v1/trades/{id}/confirm-delivery` | `confirm_delivery` | buyer |
| `POST` | `/api/v1/trades/{id}/dispute` | `initiate_dispute` | buyer or seller |
| `POST` | `/api/v1/trades/{id}/refund` | `refund_trade` | seller; buyer after deadline; arbiter when disputed |
| `POST` | `/api/v1/trades/{id}/cancel` | `cancel_trade` | buyer or seller (unfunded only) |
| `POST` | `/api/v1/trades/{id}/release` | `release_payment` | buyer/seller after confirmed delivery; arbiter when disputed |

Response `200`:

```json
{
  "transaction": {
    "id": "b7e43303-4e31-4f54-9e84-a60049ac930b",
    "trade_id": "0d7e3b6f-ad67-47e1-9474-cb0ce8ca6d32",
    "kind": "TRADE_CREATION",
    "status": "PENDING",
    "tx_hash": null,
    "unsigned_xdr": "AAAA…",
    "signer_id": "GA7U…",
    "created_at": "…",
    "updated_at": "…"
  },
  "unsigned_xdr": "AAAA…",
  "network_passphrase": "Test SDF Network ; September 2015",
  "escrow_contract_id": "CC2V…",
  "on_chain_trade_id": null,
  "contract_function": "create_trade"
}
```

`unsigned_xdr` is a base64 `TransactionEnvelope` with an empty signature list.
Hand it to `signTransaction` with `network_passphrase`.

Errors: `403` wrong role, `409` wrong status / already registered / deadline not
passed, `503` chain configuration incomplete.

### `POST /api/v1/transactions/{id}/submit`

Body: `{ "signed_xdr": "<base64 envelope signed by the session wallet>" }`.

The backend requires the signed body to be byte-identical to the prepared body,
the source account to be the session actor, and a valid Ed25519 signature by
that actor over the network-bound hash. It then submits to Soroban RPC, polls
for the result, verifies contract storage, and only then marks the transaction
`CONFIRMED` and mirrors the status into the trade.

Response `200`:

```json
{
  "transaction": { "status": "CONFIRMED", "tx_hash": "7319…", "…": "…" },
  "trade": { "status": "CREATED", "on_chain_trade_id": 5, "…": "…" },
  "on_chain": {
    "on_chain_id": 5,
    "buyer": "GA7U…",
    "seller": "GDOA…",
    "arbiter": "GBMD…",
    "token": "CBIEL…",
    "amount_stroops": 12500000,
    "status": "Created",
    "delivery_deadline": 1796659199,
    "delivery_confirmed": false
  }
}
```

Replaying a confirmed transaction id is idempotent and returns the recorded
state. Reusing a hash for a different action returns `409`.

### `GET /api/v1/trades/{id}/chain`

Returns the trade's `on_chain_trade_id`, `escrow_contract_id`, and live
`on_chain` storage read directly from Soroban RPC (or `null` if not registered).

### `GET /api/v1/transactions` and `GET /api/v1/transactions/{id}`

Participant-scoped transaction records. Query params: `trade_id`, `limit`,
`offset`. Each record includes `kind`, `status`, real `tx_hash` once submitted,
`error_message`, and timestamps.

---

## `POST /api/v1/assistant/actions`

Runs one structured assistant action. **Read-only:** returns drafts, status information or unsigned intents. Never signs, submits, persists or sends anything.

The actor is derived from the bearer session; a client-supplied actor field is
ignored. Actions remain informational/draft-only.

Request envelope (with bearer authentication):

```json
{ "action": { "type": "<action>", "...": "params" } }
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

## Failure and trust model

- The API never accepts a client-reported status or a bare transaction hash as
  proof of settlement.
- A lifecycle write is prepared, wallet-signed, verified, submitted, confirmed
  by Soroban RPC, and reconciled against contract storage before PostgreSQL is
  updated.
- The event indexer is a safety net for missed submissions; it stores each RPC
  event id once and applies the same reconciliation.
- The backend holds no signing key. The buyer's delivery confirmation is a human
  attestation, the arbiter is a single configured address, and Testnet USDC is
  test value only.

## Not yet available

- Passkey/smart-wallet authentication and contract-account sessions
- Multi-arbiter or decentralised dispute resolution
- Notifications, rate limiting and a contract audit
