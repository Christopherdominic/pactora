# Pactora architecture

This document explains how Pactora is put together today and how the planned pieces will fit in. Sections are marked **[implemented]**, **[planned]** or **[mock]**.

## System overview

```mermaid
flowchart TB
    subgraph Device["User device"]
        FE["Next.js frontend"]
        WAL["Freighter wallet (G... account)"]
        BFF["Next.js same-origin BFF<br/>HttpOnly session cookie"]
    end

    subgraph Backend["Rust / Axum API"]
        R["routes"] --> H["handlers"] --> S["services"] --> M["models"]
        S --> AS["assistant: actions → authorization → executor"]
        IDX["contract event indexer [implemented]"]
        TXB["unsigned tx builder / verifier [implemented]"]
    end

    DB[("PostgreSQL")]
    RPC["Stellar RPC (Testnet)"]
    ESC["Escrow contract (Soroban)"]
    SAC["USDC Stellar Asset Contract"]

    FE -- "same-origin JSON" --> BFF
    BFF -- "bearer session" --> R
    S --> DB
    FE -- "unsigned XDR" --> WAL
    WAL -- "signed envelope" --> R
    R -- "verify + submit" --> RPC
    RPC --> ESC --> SAC
    TXB -- "simulate" --> RPC
    IDX -- "getEvents" --> RPC
    IDX --> DB
```

## Components

### Frontend [implemented]

Next.js 16 App Router, TypeScript, Tailwind CSS 4.

- **Pages**: `/` landing, `/login`, `/dashboard`, `/trades/new`, `/trades/[id]`, `/transactions`.
- **Data loading** (`lib/trades.ts`): Server Components fetch from the API per request inside `<Suspense>` boundaries (required by Next 16 Cache Components). If the API is unreachable, pages show **demo data with a visible banner**. Live and demo data are never mixed. `?source=demo` forces demo mode.
- **API client** (`lib/api.ts`): typed `fetch` wrapper that turns the API's error shape into `ApiError` (with field details) or `ApiUnreachableError`. Browser requests go through same-origin Route Handlers.
- **Wallet sign-in**: Freighter signs a SEP-53 challenge; the BFF stores the backend session in an HttpOnly, SameSite=Strict cookie. Browser JavaScript never receives the bearer token. Only G... Ed25519 accounts are supported.
- **Types** (`types/`): mirror the Rust models by hand. Keep them in sync (see [API.md](API.md)).
- **Escrow actions** (`components/TradeActions.tsx`): for the signed-in participant, the page calls the prepare endpoint, hands the returned unsigned envelope to Freighter's `signTransaction` with the network passphrase from the API, then posts the signed envelope to `/transactions/{id}/submit`. It shows pending/success/failure states and links the confirmed hash to Stellar Expert. The UI never decides that a transition happened; it re-reads contract state and refreshes server data.
- **Transaction history** (`/transactions` and the trade page) reads live API records and only falls back to labelled demo data when the API is unreachable.

### Backend [implemented]

Rust, Axum 0.8, Tokio, SQLx 0.9 (runtime-checked queries; no compile-time DB required).

```text
routes/    URL → handler mapping, CORS, request tracing
handlers/  extract + validate input, call services, shape responses
services/  business logic and SQL
models/    domain types, validation, TradeStatus state machine
errors/    AppError → { "error": { code, message, details } }
config/    environment configuration
```

- `main.rs` is thin; everything lives in `lib.rs` so integration tests build the exact same router.
- **Validation** follows "parse, don't validate": `CreateTradeRequest::validate()` returns a `NewTrade`, and services accept only `NewTrade`. All field errors are reported at once.
- **Migrations** are embedded with `sqlx::migrate!` and applied at startup.
- **Errors**: database errors are logged server-side and returned as a generic `internal_error`. Extractor rejections (bad JSON, bad UUID) are converted to the same JSON shape.

### Database [implemented]

PostgreSQL stores trades, transactions, users, challenges, and sessions, plus a
`trade_status` enum. A `BEFORE UPDATE` trigger:

- rejects any status change not in the allowed transition list, and
- maintains `updated_at`.

Trade participants are identified by Stellar addresses. Sessions currently
authenticate only G... Ed25519 accounts; C... smart-wallet addresses are not
accepted as login identities. Amounts are `NUMERIC(20,7)` to match Stellar's
7-decimal precision.

### Smart contract [implemented, deployed to Testnet, API-integrated]

See [SMART_CONTRACT_DESIGN.md](SMART_CONTRACT_DESIGN.md).

## Trade lifecycle and where it is enforced

```mermaid
stateDiagram-v2
    [*] --> CREATED
    CREATED --> ACCEPTED: seller accepts
    CREATED --> CANCELLED: buyer/seller
    ACCEPTED --> FUNDED: buyer deposits USDC
    ACCEPTED --> CANCELLED: buyer/seller
    FUNDED --> SHIPPED: seller
    FUNDED --> DISPUTED: buyer/seller
    FUNDED --> REFUNDED: seller, or buyer after deadline
    SHIPPED --> COMPLETED: buyer confirms, payment released
    SHIPPED --> DISPUTED: buyer/seller (before confirmation)
    DISPUTED --> COMPLETED: arbiter releases
    DISPUTED --> REFUNDED: arbiter refunds
    COMPLETED --> [*]
    CANCELLED --> [*]
    REFUNDED --> [*]
```

| Layer | Where | What it guarantees |
| --- | --- | --- |
| Contract | `contracts/escrow/src/lib.rs` | Authoritative for money: signatures + roles + status |
| Database | migration trigger `trades_before_update` | No illegal jumps, even via manual SQL |
| Rust | `TradeStatus::allowed_next` | Same rules for API logic and the assistant |
| UI | `frontend/lib/lifecycle.ts` | Explanation only; never decides |

## On-chain integration [implemented]

**Mapping.** Each trade row stores `on_chain_trade_id`, `escrow_contract_id`,
`token_contract_id`, `arbiter_id`, `delivery_confirmed` and
`chain_updated_at`. The `create_trade` return value is not available through
RPC, so the backend discovers the new id from the confirmed transaction's
`status_changed` event and then reads contract storage.

**Prepare.** For an action, the backend:

1. checks the off-chain role and state (`chain_service::check_action`) before
   spending simulation resources;
2. fetches the actor account sequence and builds an `InvokeHostFunction`
   transaction whose source is the actor;
3. calls `simulateTransaction`, applies the returned footprint/fee/auth, and
   rewrites the source's `Address` auth entry to `SourceAccount` so the single
   wallet signature satisfies `require_auth`;
4. stores the unsigned envelope and returns it with the network passphrase.

**Sign and submit.** The wallet signs the exact envelope. The backend:

1. decodes the signed envelope and requires the transaction body to be
   byte-identical to the prepared body;
2. requires the source account to be the authenticated session actor;
3. verifies an Ed25519 signature from that actor over the network-bound
   transaction hash;
4. rejects a hash already recorded for a different transaction (unique
   constraint), then sends it to Soroban RPC;
5. polls `getTransaction`; only `SUCCESS` proceeds to reconciliation, while
   `ERROR`/`FAILED` mark the transaction failed with the RPC error.

**Reconcile.** On success the backend re-reads contract storage and checks
buyer, seller, arbiter, token, amount, deadline and expected status. Only then
does it advance PostgreSQL (through the legal transition path). `COMPLETED`
therefore means the contract really released funds, not that a client claimed
so.

**Indexer.** A Tokio task polls `getEvents` for the configured contract with a
persisted cursor and `last_ledger`. It inserts each RPC event id once into
`contract_events` (unique key), decodes `status_changed` events, and applies the
same idempotent reconciliation. If the cursor falls outside RPC retention, it
resumes within the lookback window instead of stalling. This catches crashes,
timeouts and direct wallet/CLI use. A bounded sweep of active trades also
re-reads contract storage, covering functions such as `confirm_delivery` that do
not emit an event. A direct Stellar CLI `accept_trade` was observed moving the
database from `CREATED` to `ACCEPTED` within one polling interval.

**Trust assumptions.** The backend never holds a signing key and never signs.
It trusts the wallet for authorization, Soroban RPC for inclusion/status, and
the deployed contract for authoritative state. It does not trust client-reported
success, transaction hashes, or AI recommendations. The buyer's delivery
confirmation is a human attestation; the arbiter is a single configured address;
Testnet USDC has no real value.

**Failure handling.** Preparation is superseded per (trade, kind, signer) so
stale unsigned XDR cannot be replayed. Submission is idempotent: replaying a
confirmed transaction id returns the recorded confirmation and hash; replaying
a signed envelope that was already used elsewhere is rejected. A pending hash
is retained so a retry can verify rather than double-submit.

## AI assistant

**[implemented: safety layer] [planned: LLM]**

```text
LLM tool call / UI button
        │  JSON
        ▼
AssistantAction  (closed enum: 4 variants, serde-validated)
        │
        ▼
authorization::*  (participant? correct role? correct status?)
        │
        ▼
executor::execute (read-only DB access)
        │
        ▼
ActionOutcome: TradeDraft | TradeStatus | PaymentIntent | DeliveryConfirmationRequest
```

Design rules:

1. **Closed action set.** The model can only produce one of four typed actions. There is no generic "call contract function" or "run SQL" tool.
2. **No execution.** Outcomes are drafts, information or *unsigned* intents (`requires_user_signature: true`). Nothing is persisted, sent or submitted.
3. **No secrets reachable.** `AppState` contains only a DB pool. The assistant module has no access to keys because the backend has none.
4. **Authorization outside the model.** Role and status checks are plain Rust functions with unit tests. The contract re-checks everything on-chain.
5. **LLM-independent.** Any provider can be plugged in later by mapping its tool calls to `AssistantAction` JSON.

**Delegated execution (future research).** Permission-limited automation, such as "auto-release if the buyer confirmed", should be built from smart-wallet **policy signers** that bound what can be signed (which contract, which function, which trade, maximum amount, expiry), not by giving an agent a key. See [PASSKEYS_AND_WALLETS.md](PASSKEYS_AND_WALLETS.md).

**Authentication status.** The API verifies single-use SEP-53 Ed25519
signatures for Stellar `G...` accounts and scopes trades/transactions to the
authenticated address. The Next.js BFF keeps the bearer token in an HttpOnly,
SameSite=Strict cookie. Smart-contract `C...` wallets and passkey authentication
are not implemented. Assistant action requests derive the actor from the
session; their output remains informational or unsigned.

**Lifecycle coupling.** The assistant remains read-only and unsigned. It can
describe next steps and draft payment intents, but every state change goes
through the wallet-signed prepare/submit flow above; the assistant cannot move
funds.

## Configuration and secrets

- Configuration comes from environment variables, loaded from the repo-root `.env` by `dotenvy`.
- Required chain settings: `STELLAR_RPC_URL`, `STELLAR_NETWORK_PASSPHRASE`,
  `ESCROW_CONTRACT_ID`, `USDC_CONTRACT_ID`, `ESCROW_TOKEN_SYMBOL`,
  `ESCROW_TOKEN_DECIMALS`, `ESCROW_ARBITER_ADDRESS`. Optional:
  `STELLAR_INCLUSION_FEE`, `STELLAR_INDEXER_INTERVAL_SECONDS`,
  `STELLAR_INDEXER_LOOKBACK_LEDGERS`.
- Chain writes fail closed when the contract, token or arbiter is missing. The
  token address is never defaulted or guessed.
- No variable exists for a signing key. Contract deployment uses the Stellar CLI keystore; user transactions are signed only in the wallet.
- CORS is an explicit origin allowlist.
