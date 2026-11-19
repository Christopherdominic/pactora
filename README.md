# Pactora

**Trade agreed. Payments protected.**

Pactora is an open-source, programmable trade settlement platform for African businesses. It links cross-border trade agreements to stablecoin escrow on [Stellar](https://stellar.org), so a buyer's payment is released only when the agreed conditions are met. The first target corridor is **Nigeria ⇄ Ghana**.

> [!WARNING]
> **Pactora is experimental software and is not production-ready.** It runs on Stellar **Testnet** only. The smart contract has **not been audited**. Do not use it to hold or move real funds.

---

## Table of contents

- [Problem](#problem)
- [Our solution](#our-solution)
- [How Pactora works](#how-pactora-works)
- [Key features](#key-features)
- [Stellar integrations](#stellar-integrations)
- [Technology stack](#technology-stack)
- [Architecture overview](#architecture-overview)
- [Repository structure](#repository-structure)
- [Local installation](#local-installation)
- [Environment configuration](#environment-configuration)
- [Running the frontend and backend](#running-the-frontend-and-backend)
- [Running tests](#running-tests)
- [Stellar Testnet setup](#stellar-testnet-setup)
- [Current development status](#current-development-status)
- [Security considerations](#security-considerations)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)

---

## Problem

Small and medium-sized businesses that trade across African borders face a basic trust problem:

- **Buyers** risk paying suppliers they have never met for goods that never arrive, arrive late, or don't match what was agreed.
- **Sellers** risk shipping goods and never being paid.
- **Payment rails move money, but they don't coordinate it with fulfilment.** Once a transfer is sent, nothing ties it back to the commercial agreement it was meant to settle.

The usual workarounds (letters of credit, trusted intermediaries, paying in instalments) are slow, expensive, or simply unavailable to smaller firms.

## Our solution

Pactora connects three things that are normally separate:

1. **The trade agreement**: who is buying what, from whom, for how much, by when.
2. **The payment**: a USDC stablecoin payment on Stellar.
3. **The fulfilment conditions**: rules for when that payment is released, refunded or disputed.

The payment sits in a **Soroban smart-contract escrow** that neither party can take unilaterally. Funds move only through explicit, authorised steps that both sides can read in advance.

## How Pactora works

```text
CREATED ──▶ ACCEPTED ──▶ FUNDED ──▶ SHIPPED ──▶ COMPLETED
   │            │           │          │
   └─ CANCELLED ┘           ├─ DISPUTED ─▶ COMPLETED | REFUNDED
                            └─ REFUNDED
```

1. **Agree**: the buyer proposes terms (goods, amount in USDC, delivery deadline). The seller accepts.
2. **Fund**: the buyer signs a transaction that moves USDC into the escrow contract.
3. **Ship**: the seller marks the goods as shipped.
4. **Confirm and settle**: the buyer confirms delivery and the escrow releases payment to the seller.
5. **If something goes wrong**: either party can open a dispute, which freezes the funds until an arbiter decides; the seller can refund voluntarily; and if the seller never ships, the buyer can reclaim the funds after the deadline.

> Delivery confirmation is a **human attestation by the buyer**. Pactora does not automatically verify that physical goods arrived.

## Key features

| Feature | Status |
| --- | --- |
| Trade records in PostgreSQL with create / list / get API | ✅ Implemented |
| Trade lifecycle state machine (Rust, DB trigger, contract) | ✅ Implemented |
| Request validation, including checksum validation of Stellar addresses | ✅ Implemented |
| Soroban escrow contract with authorization checks and unit tests | ✅ Implemented (unaudited, not deployed) |
| Web app: landing, dashboard, create trade, trade details, transactions | ✅ Implemented (transactions page is demo data) |
| AI assistant action layer (structured actions + authorization, no LLM) | 🟡 Foundation only |
| Backend ↔ escrow contract integration (build/submit/index transactions) | ⏳ Planned |
| USDC funding and settlement on Testnet | ⏳ Planned |
| Passkey smart-wallet onboarding | ⏳ Planned (requirements documented) |
| User accounts and authentication | ⏳ Planned |
| LLM integration for the assistant | ⏳ Planned |

## Stellar integrations

Pactora's design rests on four Stellar capabilities. Their real status today:

### 1. Soroban smart contracts: *contract written and tested, not yet deployed or integrated*

[`contracts/escrow`](contracts/escrow) implements `create_trade`, `accept_trade`, `fund_trade`, `mark_shipped`, `confirm_delivery`, `release_payment`, `initiate_dispute`, `refund_trade` and `cancel_trade`. Every transition checks both a signature (`require_auth`) and the caller's role, and invalid transitions are rejected. 22 unit tests cover success paths, unauthorized callers, missing signatures and illegal transitions. See [docs/SMART_CONTRACT_DESIGN.md](docs/SMART_CONTRACT_DESIGN.md).

### 2. Payments and stablecoins: *planned*

The escrow is token-agnostic (any SEP-41 token) and will use the **USDC Stellar Asset Contract on Testnet**. The API stores amounts as exact decimals with Stellar's 7-decimal precision. Transaction-hash tracking is designed but not yet built; the transaction history page shows demo data.

### 3. Passkeys and smart wallets: *researched, not implemented*

The plan is passwordless onboarding with passkey-controlled smart wallets (contract accounts, `C…` addresses), which the API already accepts as participant identifiers. Integration requirements, open questions and the current state of the Stellar passkey tooling are recorded in [docs/PASSKEYS_AND_WALLETS.md](docs/PASSKEYS_AND_WALLETS.md). Signing always happens on the user's device, never on the backend.

### 4. Agentic payments: *safety foundation implemented, no AI model connected*

`POST /api/v1/assistant/actions` accepts a **closed set** of structured actions (`create_trade_draft`, `check_trade_status`, `prepare_payment`, `request_delivery_confirmation`). Each passes through an authorization layer, and the endpoint only ever returns drafts, status information or **unsigned** payment intents. The assistant has no access to keys and cannot submit transactions. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#ai-assistant).

## Technology stack

| Layer | Technology |
| --- | --- |
| Frontend | Next.js 16 (App Router), React 19, TypeScript, Tailwind CSS 4 |
| Backend | Rust (edition 2024), Axum 0.8, Tokio, Serde, SQLx 0.9 |
| Database | PostgreSQL 17 (Docker) |
| Smart contracts | Rust, `soroban-sdk` 29.0.1, target `wasm32v1-none` |
| Network | Stellar Testnet |
| Tooling | Docker Compose, GNU Make, sqlx-cli, Stellar CLI |

## Architecture overview

```mermaid
flowchart LR
    subgraph Client["User device"]
        FE["Next.js frontend"]
        W["Stellar wallet<br/>(passkey smart wallet, planned)"]
    end

    subgraph Server["Pactora backend"]
        API["Rust / Axum API"]
        AI["AI trade assistant<br/>(structured actions)"]
        TOOLS["Restricted payment tools<br/>(drafts & unsigned intents only)"]
        AUTHZ["Authorization layer<br/>(role + status rules)"]
    end

    DB[("PostgreSQL")]

    subgraph Stellar["Stellar network (Testnet)"]
        ESC["Soroban escrow contract"]
        TOK["Stellar token contract<br/>(USDC SAC)"]
    end

    FE -->|"REST / JSON"| API
    API --> DB
    FE -->|"build & request signature"| W
    W -->|"signed transactions"| ESC
    ESC -->|"transfer"| TOK
    AI --> TOOLS --> AUTHZ --> API
    ESC -. "events (planned indexing)" .-> API
```

**Key decisions**

- **The backend never holds user keys.** It records agreements and (in future) prepares unsigned transactions and indexes contract events. Users sign on their own device.
- **The contract is the source of truth for money.** The database mirrors on-chain state for querying, and status changes will come from verified contract events, not from client claims. For that reason there is deliberately no "set status" endpoint.
- **Defence in depth on state transitions.** The same lifecycle is enforced in Rust (`TradeStatus::allowed_next`), by a PostgreSQL trigger, and by the contract.

More detail is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Repository structure

```text
pactora/
├── backend/                  Rust/Axum API
│   ├── src/
│   │   ├── main.rs           Entry point: config, DB pool, migrations, server
│   │   ├── lib.rs            Library root (shared with integration tests)
│   │   ├── config/           Environment configuration
│   │   ├── routes/           Router, CORS, tracing middleware
│   │   ├── handlers/         HTTP handlers (health, trades, assistant)
│   │   ├── models/           Trade model, validation, state machine, Stellar checks
│   │   ├── services/         DB access + assistant (actions, authorization, executor)
│   │   ├── errors/           Structured JSON errors
│   │   └── state.rs          Shared application state
│   ├── migrations/           SQL migrations (sqlx)
│   └── tests/api.rs          HTTP integration tests against PostgreSQL
├── contracts/                Cargo workspace for Soroban contracts
│   └── escrow/               Escrow contract + unit tests
├── frontend/                 Next.js app
│   ├── app/                  Routes: /, /dashboard, /trades/new, /trades/[id], /transactions
│   ├── components/           Reusable UI components
│   ├── lib/                  API client, data loading, formatting, demo data
│   └── types/                API contract types (mirror the Rust models)
├── docs/                     Architecture, API, contract design, wallets, roadmap
├── .env.example              Configuration template (placeholders only)
├── docker-compose.yml        PostgreSQL for local development
└── Makefile                  Developer commands (`make help`)
```

> `contracts/` is a separate Cargo workspace from `backend/` because contracts compile to WASM with a size-optimised release profile that shouldn't apply to the API server.

## Local installation

### Prerequisites

| Tool | Version used | Needed for |
| --- | --- | --- |
| Rust (rustup) | 1.85+ (tested on 1.97) | backend, contracts |
| `wasm32v1-none` target | `rustup target add wasm32v1-none` | building contract WASM |
| Node.js | 20.9+ (tested on 22) | frontend |
| Docker + Compose | recent | PostgreSQL |
| sqlx-cli | 0.9 (optional) | `make db-migrate` |
| Stellar CLI | **≥ 25.2.0** | building and deploying the contract |

### Steps

```bash
git clone <your-fork-url> pactora && cd pactora
make setup        # creates .env and frontend/.env.local, installs npm deps
make db-up        # starts PostgreSQL on localhost:5433
```

## Environment configuration

All configuration lives in the repo-root `.env`, created from [`.env.example`](.env.example) by `make setup`. **Never commit `.env`.**

| Variable | Default | Purpose |
| --- | --- | --- |
| `DATABASE_URL` | `postgres://pactora:…@localhost:5433/pactora` | Backend database connection |
| `POSTGRES_PORT` | `5433` | Host port for the Docker database (avoids clashing with a local 5432) |
| `BACKEND_HOST` / `BACKEND_PORT` | `127.0.0.1` / `8080` | API bind address |
| `CORS_ALLOWED_ORIGINS` | `http://localhost:3000` | Comma-separated browser origins allowed to call the API |
| `RUST_LOG` | `pactora_backend=info,tower_http=info` | Log filter |
| `NEXT_PUBLIC_API_BASE_URL` | `http://localhost:8080` | API URL used by the frontend (copied to `frontend/.env.local`) |
| `STELLAR_*`, `ESCROW_CONTRACT_ID`, `USDC_CONTRACT_ID` | (placeholders) | Reserved for the upcoming contract integration; not read yet |

There is intentionally **no variable for a signing secret**. Deployer identities live in the Stellar CLI keystore.

## Running the frontend and backend

```bash
make db-up          # PostgreSQL
make backend-run    # API on http://localhost:8080 (applies migrations on start)
make frontend-dev   # Web app on http://localhost:3000
```

If port 3000 is taken, run `make frontend-dev FRONTEND_PORT=3100` and add `http://localhost:3100` to `CORS_ALLOWED_ORIGINS`.

Quick check:

```bash
curl http://localhost:8080/health
# {"status":"ok","database":"ok","version":"0.1.0"}
```

If the API is not running, the dashboard falls back to clearly labelled **demo data**. You can also view demo data on purpose with `/dashboard?source=demo`.

## Running tests

```bash
make test            # contract unit tests + backend unit & integration tests
make lint            # rustfmt, clippy (-D warnings), ESLint, Prettier, tsc
make check           # lint + test + production frontend build
```

| Suite | Command | Count |
| --- | --- | --- |
| Escrow contract (soroban-sdk testutils) | `make contract-test` | 22 |
| Backend unit tests (validation, state machine, assistant authorization) | `make backend-test` | 18 |
| Backend HTTP integration tests (real PostgreSQL, isolated DB per test) | `make backend-test` | 9 |

Backend integration tests use `#[sqlx::test]`, which creates and drops a temporary database for each test, so `make db-up` must be running.

## Stellar Testnet setup

The starter API does not talk to Stellar yet. These steps prepare for contract work:

```bash
# 1. Stellar CLI >= 25.2.0 is required by soroban-sdk 29
stellar --version
cargo install --locked stellar-cli    # or upgrade via your package manager

# 2. Build the contract
make contract-build                   # -> contracts/target/wasm32v1-none/release/pactora_escrow.wasm

# 3. Create and fund a testnet deployer identity (stored in the CLI keystore, not in this repo)
stellar keys generate pactora-deployer --network testnet --fund

# 4. Deploy the escrow contract
stellar contract deploy \
  --wasm contracts/target/wasm32v1-none/release/pactora_escrow.wasm \
  --source-account pactora-deployer \
  --network testnet

# 5. Find the USDC Stellar Asset Contract id on testnet
#    (get the current testnet USDC issuer from Circle's developer docs)
stellar contract id asset --network testnet --asset USDC:<ISSUER_G_ADDRESS>
```

Put the resulting contract ids in `.env` (`ESCROW_CONTRACT_ID`, `USDC_CONTRACT_ID`) for the upcoming integration work.

## Current development status

**Working and tested**

- `GET /health`, `GET /api/v1/trades`, `GET /api/v1/trades/{id}`, `POST /api/v1/trades` backed by PostgreSQL.
- Validation with field-level errors; Stellar addresses are checksum-validated; amounts use exact decimals.
- Trade lifecycle enforced in Rust and by a database trigger.
- Soroban escrow contract with 22 passing unit tests.
- `POST /api/v1/assistant/actions` with role- and status-based authorization (read-only outcomes).
- Frontend pages wired to the live API, with honest demo-data fallback.

**Mocked or incomplete**

- **Transaction history** is demo data; hashes are placeholders that do not exist on-chain.
- **No authentication.** Anyone who can reach the API can create and read trades. The assistant's `actor` is self-declared.
- **No on-chain integration.** Trades created via the API are not deployed to the escrow contract; status never advances past `CREATED` through the API.
- **Contract WASM build** requires Stellar CLI ≥ 25.2.0; the contract has not been deployed to Testnet.
- **Passkey wallets** and **LLM integration** are not implemented.

## Security considerations

- **Experimental and unaudited.** Testnet only. Mainnet is rejected by API validation.
- **No custody of keys.** The backend has no access to private keys or seed phrases and never signs user transactions. Secret seeds (`S…`) are explicitly rejected as identifiers.
- **No secrets in the repo.** `.env` and key material are git-ignored; `.env.example` contains placeholders only.
- **The AI cannot move funds.** Assistant actions are a closed, typed set; outcomes are drafts or unsigned intents; every payment requires the user's wallet signature and the contract's own checks.
- **No unchecked state changes.** There is no endpoint that sets trade status; transitions are validated in three layers.
- **SQL injection.** All queries use bind parameters; sqlx 0.9 rejects runtime-built SQL strings at compile time.
- **Known gaps before any real use:** authentication and per-user authorization, rate limiting, a contract audit, a real dispute-resolution process (the arbiter is a single trusted address), and verification of delivery beyond buyer attestation.

Please report security issues privately to the maintainers rather than opening a public issue.

## Roadmap

See [docs/DEVELOPMENT_ROADMAP.md](docs/DEVELOPMENT_ROADMAP.md). In short:

1. **Foundation** (this release): API, database, contract, UI, assistant safety layer.
2. **On-chain escrow on Testnet**: deploy the contract, prepare unsigned transactions in the API, index contract events into PostgreSQL.
3. **Wallets and identity**: passkey smart wallets, wallet-based authentication (SEP-10/SEP-45 style), per-user views.
4. **Assistant**: LLM adapter over the existing structured actions, with user confirmation flows.
5. **Hardening**: audit, dispute process, notifications, rate limiting, observability.

## Contributing

Contributions are welcome. Pactora is early, so please open an issue to discuss larger changes first.

1. Fork and create a feature branch.
2. Run `make check` before opening a pull request. It must pass.
3. Keep the API contract in sync: Rust models (`backend/src/models`), TypeScript types (`frontend/types`) and [docs/API.md](docs/API.md).
4. If you change the trade lifecycle, update all three enforcement points (Rust state machine, SQL trigger in a **new** migration, and the contract) plus their tests.
5. Never commit secrets, `.env` files, private keys or seed phrases.
6. Don't describe a feature as working unless it is implemented and tested. Label mocks and demo data clearly.

## License

[MIT](LICENSE)
