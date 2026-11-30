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
| Trade records in PostgreSQL with wallet-authenticated, participant-scoped create / list / get API | ✅ Implemented |
| Trade lifecycle state machine (Rust, DB trigger, contract) | ✅ Implemented and enforced on-chain |
| Request validation, including checksum validation of Stellar addresses | ✅ Implemented |
| Soroban escrow contract with authorization checks and unit tests | ✅ Deployed to Testnet (unaudited) and connected to the API |
| Web app: landing, wallet sign-in, dashboard, create trade, trade details, transactions | ✅ Implemented, including Freighter transaction signing |
| AI assistant action layer (session-scoped structured actions, no LLM) | 🟡 Foundation only |
| Backend ↔ escrow contract integration (prepare/submit/verify/index transactions) | ✅ Implemented |
| USDC funding and settlement on Testnet | ✅ Verified end-to-end with real Testnet USDC |
| Passkey smart-wallet onboarding | ⏳ Planned (requirements documented) |
| Freighter wallet sign-in for Stellar G... accounts | ✅ SEP-53 challenge flow; backend session held in HttpOnly cookie |
| Passkey/contract-wallet authentication | ⏳ Planned |
| LLM integration for the assistant | ⏳ Planned |

## Stellar integrations

Pactora's design rests on four Stellar capabilities. Their real status today:

### 1. Soroban smart contracts: *deployed to Testnet and integrated*

[`contracts/escrow`](contracts/escrow) implements `create_trade`, `accept_trade`, `fund_trade`, `mark_shipped`, `confirm_delivery`, `release_payment`, `initiate_dispute`, `refund_trade` and `cancel_trade`. Every transition checks both a signature (`require_auth`) and the caller's role, and invalid transitions are rejected. 23 unit tests cover success paths, unauthorized callers, missing signatures, insufficient balance and illegal transitions. The WASM was built using the verified Stellar CLI 25.2.0 release and deployed to Testnet as `CC2VEPUDIWAF76O3WLPBOF2KT5B5WM2KGY6B66KFGYMBS5N4HDHHQDNE` ([deployment transaction](https://stellar.expert/explorer/testnet/tx/34fe9955c7f497c5cae051262a4c4a140e0337fb737f01518205d37fdfa6baea)). The deployed WASM SHA-256 matches the current source. The contract has not been audited.

The backend now simulates and assembles each call, returns unsigned XDR, verifies the wallet signature over the exact prepared body, submits it through Soroban RPC, waits for confirmation, and only then reconciles contract storage into PostgreSQL. A background indexer persists contract events idempotently and catches missed submissions. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#on-chain-integration-implemented).

### 2. Payments and stablecoins: *implemented on Testnet*

The escrow is token-agnostic (any SEP-41 token), but this deployment is configured for the Circle-issued **Testnet USDC** asset:

- Issuer: `GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5`
- Stellar Asset Contract (SAC): `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`
- SAC metadata queried on Testnet: `symbol = "USDC"`, `decimals = 7`

These addresses are network-specific and must never be reused for Mainnet. The backend does not invent or default a token address: `USDC_CONTRACT_ID` is required, and the token symbol/decimals are explicit configuration. Amounts are stored as exact `NUMERIC(20,7)` decimals and converted to `i128` base units for the contract. The API records every prepared/submitted/confirmed transaction with its real Stellar hash; the transaction pages read live data and fall back to clearly labelled demo data only when the API is unreachable.

**Real Testnet verification (2026-11-30, on-chain trade #7, 1.25 USDC):**

| Step | Ledger | Transaction |
| --- | --- | --- |
| `create_trade` (buyer) | 6007948 | [`bebeada4…7fcf5`](https://stellar.expert/explorer/testnet/tx/bebeada4d19d8f7ceb4e147c1c3b0f8539e6a33fff1d6c7068b81976fe47fcf5) |
| `accept_trade` (seller) | 6007949 | [`547190dd…9ce7f`](https://stellar.expert/explorer/testnet/tx/547190dd5a5ee1c25fea601c3c0599ff75435e36d3f9081a337d8b66d2e9ce7f) |
| `fund_trade` (buyer) | 6007950 | [`b064e7b5…c41ad`](https://stellar.expert/explorer/testnet/tx/b064e7b5d9bf8834ddebadae72454f5016d8c4ae9324bc89522e93e01f0c41ad) |
| `mark_shipped` (seller) | 6007951 | [`c6494cde…15534`](https://stellar.expert/explorer/testnet/tx/c6494cdeb7908914d479f75a6e0307012f1f40754e78c76b66a06e2f67415534) |
| `confirm_delivery` (buyer) | 6007952 | [`e879fbfa…7ff30`](https://stellar.expert/explorer/testnet/tx/e879fbfa4de939b132a61d2512167ec043c45f277114b40666ca593b3ce7ff30) |
| `release_payment` (buyer) | 6007953 | [`3b382fb0…0f770a3`](https://stellar.expert/explorer/testnet/tx/3b382fb060b24fa7a76c5c9c90afa803455a98dd2b356470ac4c382bd0f770a3) |

Horizon reports every hash as successful, with buyer/seller source accounts as
expected. The database ended at `COMPLETED`, contract storage at `Completed`, and
the 23 indexed contract events were stored exactly once. The same run rejected
wrong-role and wrong-state calls (buyer accepting, seller funding, accept after
funding, release before shipment, release before delivery confirmation, repeat
delivery confirmation, release after completion) and replayed a submitted
envelope idempotently with the same hash.

**Missed-event recovery (2026-11-30):** a separate trade (#8,
`fe54dec3-880b-49f0-9b06-351865c6561a`) was registered through the API, then
`accept_trade` was invoked directly with the Stellar CLI
([`fd9fcd5e…f341`](https://stellar.expert/explorer/testnet/tx/fd9fcd5e2182eb49ec9fee65dfda10d3cfb9c26b9e5fb13827b42fcbee25f341),
ledger 6010394) without telling the backend. The indexer detected the
`status_changed` event and moved the database from `CREATED` to `ACCEPTED`
within one polling interval, proving that contract events — not only backend
submissions — drive synchronization.

Horizon reports every hash as successful, with buyer/seller source accounts as expected. The database ended at `COMPLETED`, contract storage at `Completed`, and the 13 indexed contract events were stored exactly once.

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
        W["Freighter wallet<br/>(G... Ed25519 account)"]
    end

    subgraph Server["Pactora backend"]
        BFF["Next.js same-origin BFF<br/>(HttpOnly session cookie)"]
        API["Rust / Axum API"]
        AI["AI trade assistant<br/>(structured actions)"]
        TOOLS["Restricted payment tools<br/>(drafts & unsigned intents only)"]
        AUTHZ["Authorization layer<br/>(role + status rules)"]
    end

    DB[("PostgreSQL")]

    subgraph Stellar["Stellar network (Testnet)"]
        ESC["Soroban escrow contract"]
        TOK["SEP-41 asset<br/>(Testnet USDC SAC)"]
    end

    FE -->|"same-origin JSON"| BFF
    BFF -->|"bearer session"| API
    API --> DB
    FE -->|"SEP-53 sign-in"| W
    W -->|"signs prepared XDR"| FE
    FE -->|"signed envelope"| API
    API -->|"simulate + submit"| ESC
    ESC -->|"transfer"| TOK
    AI --> TOOLS --> AUTHZ --> API
    ESC -. "events (indexed)" .-> API
```

**Key decisions**

- **The backend never holds user keys.** It records agreements, prepares unsigned transactions, verifies the wallet's signature, submits the exact signed envelope, and indexes contract events. Users sign on their own device.
- **The contract is the source of truth for money.** The database mirrors on-chain state for querying, and status changes come from verified contract storage and events, not from client claims. For that reason there is deliberately no "set status" endpoint.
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
| `CORS_ALLOWED_ORIGINS` | `http://localhost:3000` | Comma-separated origins for direct browser API clients; normal frontend traffic uses the same-origin BFF |
| `RUST_LOG` | `pactora_backend=info,tower_http=info` | Log filter |
| `NEXT_PUBLIC_API_BASE_URL` | `http://localhost:8080` | API URL used by the frontend (copied to `frontend/.env.local`) |
| `STELLAR_NETWORK` / `STELLAR_NETWORK_PASSPHRASE` | `testnet` / Testnet passphrase | Network configuration; passphrase binds wallet sign-in challenges |
| `STELLAR_RPC_URL`, `ESCROW_CONTRACT_ID`, `USDC_CONTRACT_ID` | Testnet RPC / empty | Read into backend configuration, but not yet used for contract calls; only set token IDs after verifying the issuer |

There is intentionally **no variable for a signing secret**. Deployer identities live in the Stellar CLI keystore.

## Running the frontend and backend

```bash
make db-up          # PostgreSQL
make backend-run    # API on http://localhost:8080 (applies migrations on start)
make frontend-dev   # Web app on http://localhost:3000
```

If port 3000 is taken, run `make frontend-dev FRONTEND_PORT=3100`. The BFF keeps browser API traffic same-origin, so no CORS change is needed for the frontend.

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
| Escrow contract (soroban-sdk testutils) | `make contract-test` | 23 |
| Backend unit tests (validation, XDR, transaction assembly/signature checks, role/state rules, assistant authorization) | `make backend-test` | 37 |
| Backend HTTP integration tests (real PostgreSQL, isolated DB per test) | `make backend-test` | 13 |
| Real Testnet end-to-end run (`backend/examples/e2e.rs`) | `cargo run --example e2e` | full lifecycle + negative authorization + duplicate submission |

Backend integration tests use `#[sqlx::test]`, which creates and drops a temporary database for each test, so `make db-up` must be running.

## Stellar Testnet setup

The escrow contract is deployed to Testnet and the API is configured to use it.
The required variables are:

```bash
STELLAR_NETWORK=testnet
STELLAR_RPC_URL=https://soroban-testnet.stellar.org
STELLAR_NETWORK_PASSPHRASE="Test SDF Network ; September 2015"
ESCROW_CONTRACT_ID=CC2VEPUDIWAF76O3WLPBOF2KT5B5WM2KGY6B66KFGYMBS5N4HDHHQDNE
USDC_CONTRACT_ID=CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA
ESCROW_TOKEN_SYMBOL=USDC
ESCROW_TOKEN_DECIMALS=7
ESCROW_ARBITER_ADDRESS=G...   # a third address, distinct from buyer and seller
```

Building a new contract instance:

```bash
# 1. Stellar CLI >= 25.2.0 is required by soroban-sdk 29.
#    Install a prebuilt binary from the official release and verify its published digest:
#    https://github.com/stellar/stellar-cli/releases/tag/v25.2.0
stellar --version

# 2. Build the contract
make contract-build                   # -> contracts/target/wasm32v1-none/release/pactora_escrow.wasm

# 3. Create and fund a testnet deployer identity (stored in the CLI keystore, not in this repo)
stellar keys generate pactora-deployer --network testnet --fund

# 4. Deploy a new escrow instance only if you intend to create another contract.
stellar contract deploy \
  --wasm contracts/target/wasm32v1-none/release/pactora_escrow.wasm \
  --source-account pactora-deployer \
  --network testnet \
  --alias pactora-escrow-v1-testnet

# Current deployed test contract (already confirmed on Testnet):
# CC2VEPUDIWAF76O3WLPBOF2KT5B5WM2KGY6B66KFGYMBS5N4HDHHQDNE

# 5. Configure the token SAC only after verifying the issuer and querying the
#    SAC's symbol/decimals on the target network.
```

**Never invent a token address or reuse a Mainnet address on Testnet.** The
backend fails closed when `USDC_CONTRACT_ID` or `ESCROW_ARBITER_ADDRESS` is
missing, and it rejects lifecycle calls before simulation when the off-chain
role/state is invalid.

### Run the real Testnet lifecycle

With the backend up and the three test identities funded (buyer, seller,
arbiter), run the end-to-end client. It signs in with SEP-53, asks the backend to
prepare every Soroban call, signs the exact XDR locally, submits it back, and
asserts the database/contract end state. It also checks wrong-role and
wrong-state rejections and duplicate-submission idempotency:

```bash
export BUYER_SECRET="$(stellar keys secret pactora-buyer)"
export SELLER_SECRET="$(stellar keys secret pactora-seller)"
export ARBITER_SECRET="$(stellar keys secret pactora-arbiter)"
cargo run --manifest-path backend/Cargo.toml --example e2e
```

Secrets are read from the environment and never printed or stored by the
backend.

Set `E2E_STOP_AFTER=create` to register the trade on-chain and stop. The
remaining steps can then be driven directly from the Stellar CLI (for example
`stellar contract invoke --source pactora-seller -- accept_trade --trade_id N`)
to verify that the indexer reconciles events the backend never submitted.

## Current development status

**Working and tested**

- `GET /health`, `GET /api/v1/trades`, `GET /api/v1/trades/{id}`, `POST /api/v1/trades` backed by PostgreSQL.
- Validation with field-level errors; Stellar addresses are checksum-validated; amounts use exact decimals.
- Full lifecycle: prepare → Freighter sign → verify → submit → poll → reconcile contract storage → mirror status.
- Idempotent contract-event indexer with a persisted cursor; event IDs are unique and replay-safe.
- Real Testnet settlement in USDC, including role/state rejection and duplicate-submission replay checks.
- Soroban escrow contract with 23 passing unit tests; backend with 37 unit + 13 HTTP integration tests.
- `POST /api/v1/assistant/actions` with role- and status-based authorization (read-only outcomes).
- Frontend pages wired to the live API, with honest demo-data fallback.

**Incomplete (not mocked as working)**

- **Authentication is partial.** Freighter sign-in supports SEP-53 Ed25519 `G...` accounts; the Next.js BFF stores the backend session in an HttpOnly, SameSite=Strict cookie. `C...` smart wallets/passkeys are unsupported.
- **Browser signing was verified with local Testnet keypairs, not an automated Freighter extension.** The client signs the exact backend-prepared XDR and posts it back; the browser uses the same `signTransaction` API. Freighter itself cannot be automated in this environment.
- **Contract WASM build** requires Stellar CLI ≥ 25.2.0. The WASM has been built and the contract deployed to Testnet, but the environment's default CLI remains 25.0.0.
- **Passkey wallets** and **LLM integration** are not implemented.
- **The arbiter is a single trusted Testnet address.** There is no multi-arbiter or decentralised dispute process yet.

## Security considerations

- **Experimental and unaudited.** Testnet only. Mainnet is rejected by API validation.
- **No custody of keys.** The backend has no access to private keys or seed phrases and never signs user transactions. Secret seeds (`S…`) are explicitly rejected as identifiers.
- **No secrets in the repo.** `.env` and key material are git-ignored; `.env.example` contains placeholders only.
- **The AI cannot move funds.** Assistant actions are a closed, typed set; outcomes are drafts or unsigned intents; every payment requires the user's wallet signature and the contract's own checks.
- **No unchecked state changes.** There is no endpoint that sets trade status. The backend prepares an exact XDR, verifies that the signed body is byte-identical, checks an Ed25519 signature from the session actor over the network-bound hash, submits it, waits for `SUCCESS`, and then re-reads contract storage before updating PostgreSQL. The DB trigger rejects illegal transitions.
- **Trust assumptions.** The wallet is the only signer; the backend never holds a key. The backend trusts Soroban RPC for inclusion/status and the deployed contract for authoritative state. The buyer's delivery confirmation is a human attestation, not physical proof. The configured arbiter is a single trusted address. Testnet USDC is test value only.
- **SQL injection.** All queries use bind parameters; sqlx 0.9 rejects runtime-built SQL strings at compile time.
- **Known gaps before any real use:** smart-wallet/passkey support, rate limiting, a contract audit, a decentralised dispute process, notification delivery, and verification of delivery beyond buyer attestation.

Please report security issues privately to the maintainers rather than opening a public issue.

## Roadmap

See [docs/DEVELOPMENT_ROADMAP.md](docs/DEVELOPMENT_ROADMAP.md). In short:

1. **Foundation**: API, database, contract, UI, assistant safety layer.
2. **On-chain escrow on Testnet** (done): prepare unsigned transactions in the API, verify wallet signatures, submit, reconcile contract storage, and index events idempotently.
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
