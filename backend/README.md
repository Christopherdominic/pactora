# Pactora backend

Rust / Axum API for Pactora trade records and the assistant action layer.

> Experimental. No authentication yet; do not expose publicly.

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
| POST | `/api/v1/assistant/actions` | Run a structured, read-only assistant action |

Full reference: [docs/API.md](../docs/API.md).

## Layout

```text
src/
├── main.rs                 config → DB pool → migrations → serve
├── lib.rs                  module root (used by tests/api.rs too)
├── config/                 env vars → Config
├── state.rs                AppState { db }  (no keys, ever)
├── routes/                 router, CORS, tracing
├── handlers/               health, trades, assistant
├── models/
│   ├── trade.rs            Trade, CreateTradeRequest → NewTrade, TradeStatus state machine
│   └── stellar.rs          strkey validation, supported assets/networks
├── services/
│   ├── trade_service.rs    SQL (runtime-checked, bind parameters only)
│   └── assistant/          actions (types), authorization (rules), executor
└── errors/                 AppError → JSON
migrations/                 sqlx migrations
tests/api.rs                HTTP integration tests (#[sqlx::test])
```

## Conventions

- **Validation returns a new type.** Services take `NewTrade`, never raw requests.
- **SQL must be a `&'static str`.** sqlx 0.9 rejects runtime-built query strings; use `concat!` with the `trade_columns!()` macro and bind parameters.
- **No status-setting endpoint.** Status changes will come from verified contract events (see [ARCHITECTURE.md](../docs/ARCHITECTURE.md)).
- **New migrations only.** Never edit an applied migration; add a new timestamped file.

## Test

```bash
make backend-test   # 18 unit + 9 integration tests; needs `make db-up`
make backend-lint   # rustfmt + clippy -D warnings
```

Integration tests create an isolated temporary database per test via `#[sqlx::test]`, using `DATABASE_URL` from `.env`.
