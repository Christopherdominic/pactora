# Pactora backend

Rust / Axum API for Pactora trade records and the assistant action layer.

> Experimental. API requests require wallet-signed sessions for Stellar Ed25519
> `G...` accounts. Soroban `C...` wallets and passkeys are not supported yet.
> Escrow calls are prepared by the API, signed by the wallet, and only applied
> after Soroban RPC confirms success and contract storage is re-read. The
> contract is unaudited and Testnet USDC has no real value.

## Run

```bash
make db-up          # from the repo root
make backend-run    # http://localhost:8080, applies migrations on startup
```

Configuration is read from the repo-root `.env` (see `.env.example`).

## Endpoints

| Method | Path | Description |
| --- | --- | --- |
| GET | `/health` | API + database health |
| GET | `/api/v1/trades` | List trades (`limit`, `offset`, `status`) |
| GET | `/api/v1/trades/{id}` | Get one trade |
| POST | `/api/v1/trades` | Create a trade (status `CREATED`) |
| POST | `/api/v1/auth/challenge` | Create a one-time wallet-signing challenge |
| POST | `/api/v1/auth/login` | Verify challenge and issue a 24-hour bearer session |
| GET | `/api/v1/auth/session` | Get the authenticated wallet address |
| POST | `/api/v1/auth/logout` | Revoke the current bearer session |
| POST | `/api/v1/trades/{id}/{action}` | Prepare an unsigned Soroban call (create-escrow, accept, fund, ship, confirm-delivery, dispute, refund, cancel, release) |
| POST | `/api/v1/transactions/{id}/submit` | Verify and submit the wallet-signed envelope |
| GET | `/api/v1/trades/{id}/chain` | Live contract storage for the trade |
| GET | `/api/v1/transactions` | Participant-scoped transaction records |
| GET | `/api/v1/transactions/{id}` | One transaction record |
| POST | `/api/v1/assistant/actions` | Run a structured, read-only assistant action |

Full reference: [docs/API.md](../docs/API.md).

All trade and transaction reads are scoped to the authenticated participant.
Lifecycle writes are prepared as unsigned XDR, signed in the wallet, verified,
submitted to Soroban RPC, and reconciled against contract storage before
PostgreSQL changes. No status is advanced based only on a client-supplied hash.

## Layout

```text
src/
├── main.rs                 config → DB pool → migrations → serve
├── lib.rs                  module root (used by tests/api.rs too)
├── config/                 env vars → Config
├── state.rs                AppState { db, Stellar network config } (no signing keys)
├── routes/                 router, CORS, tracing
├── handlers/               health, trades, assistant
├── models/
│   ├── trade.rs            Trade (incl. chain fields), TradeStatus state machine
│   ├── transaction.rs      Transaction record + kind/status enums
│   └── stellar.rs          strkey validation, supported assets/networks
├── services/
│   ├── trade_service.rs    SQL (runtime-checked, bind parameters only)
│   ├── chain_service.rs    prepare → verify signature → submit → reconcile
│   └── assistant/          actions (types), authorization (rules), executor
├── stellar/
│   ├── http_rpc.rs         Soroban RPC JSON-RPC calls
│   ├── rpc.rs              sequence, simulate, send, poll, storage reads
│   ├── tx.rs               XDR assembly + Ed25519 signature verification
│   ├── xdr.rs              account/event/trade codecs
│   └── indexer.rs          idempotent event ingestion + reconciliation sweep
└── errors/                 AppError → JSON
migrations/                 sqlx migrations
tests/api.rs                HTTP integration tests (#[sqlx::test])
examples/e2e.rs             real Testnet lifecycle client
```

## Conventions

- **Validation returns a new type.** Services take `NewTrade`, never raw requests.
- **SQL must be a `&'static str`.** sqlx 0.9 rejects runtime-built query strings; use `concat!` with the `trade_columns!()` macro and bind parameters.
- **No signing key in the backend.** It returns unsigned XDR, verifies the
  signed body and actor signature, then submits. Never accept a client-reported
  status or a bare hash as proof.
- **New migrations only.** Never edit an applied migration; add a new timestamped file.

## Test

```bash
make backend-test   # 37 unit + 13 integration tests; needs `make db-up`
make backend-lint   # rustfmt + clippy -D warnings
```

Integration tests create an isolated temporary database per test via `#[sqlx::test]`, using `DATABASE_URL` from `.env`.
