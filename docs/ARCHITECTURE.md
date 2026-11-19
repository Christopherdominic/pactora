# Pactora architecture

This document explains how Pactora is put together today and how the planned pieces will fit in. Sections are marked **[implemented]**, **[planned]** or **[mock]**.

## System overview

```mermaid
flowchart TB
    subgraph Device["User device"]
        FE["Next.js frontend"]
        WAL["Wallet / passkey signer [planned]"]
    end

    subgraph Backend["Rust / Axum API"]
        R["routes"] --> H["handlers"] --> S["services"] --> M["models"]
        S --> AS["assistant: actions → authorization → executor"]
        IDX["contract event indexer [planned]"]
        TXB["unsigned tx builder [planned]"]
    end

    DB[("PostgreSQL")]
    RPC["Stellar RPC (Testnet)"]
    ESC["Escrow contract (Soroban)"]
    SAC["USDC Stellar Asset Contract"]

    FE -- "REST/JSON" --> R
    S --> DB
    FE -- "unsigned XDR" --> WAL -- "signed tx" --> RPC --> ESC --> SAC
    TXB -- "simulate" --> RPC
    IDX -- "getEvents" --> RPC
    IDX --> DB
```

## Components

### Frontend [implemented]

Next.js 16 App Router, TypeScript, Tailwind CSS 4.

- **Pages**: `/` landing, `/dashboard`, `/trades/new`, `/trades/[id]`, `/transactions`.
- **Data loading** (`lib/trades.ts`): Server Components fetch from the API per request inside `<Suspense>` boundaries (required by Next 16 Cache Components). If the API is unreachable, pages show **demo data with a visible banner**. Live and demo data are never mixed. `?source=demo` forces demo mode.
- **API client** (`lib/api.ts`): typed `fetch` wrapper that turns the API's error shape into `ApiError` (with field details) or `ApiUnreachableError`.
- **Types** (`types/`): mirror the Rust models by hand. Keep them in sync (see [API.md](API.md)).
- **No wallet code yet.** Lifecycle actions are explained on the trade page, but no buttons are rendered for actions that cannot be performed.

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

One table, `trades`, plus a PostgreSQL enum `trade_status`. A `BEFORE UPDATE` trigger:

- rejects any status change not in the allowed transition list, and
- maintains `updated_at`.

Participants are identified by Stellar address (G… account or C… contract) until a `users` table exists. Amounts are `NUMERIC(20,7)` to match Stellar's 7-decimal precision.

### Smart contract [implemented, not deployed]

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

**Why there is no "update status" endpoint.** Statuses after `CREATED` represent on-chain facts (funds deposited, released, refunded). The planned design is for the backend to *observe* the contract's `StatusChanged` events and record them, so a client can never claim a trade is funded when it isn't.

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

**Known limitation.** Until wallet authentication exists, `actor` is self-declared. This is acceptable only because every outcome is read-only. Executing actions must not be added before authentication.

## Planned: on-chain integration

1. **Unsigned transaction builder.** For a given trade and action, the API calls Stellar RPC `simulateTransaction`, assembles the footprint and fees, and returns base64 XDR. The frontend hands it to the wallet for signing and submission.
2. **Event indexer.** A background task polls RPC `getEvents` for the escrow contract, persists events (with ledger, tx hash and event index for idempotency), and applies status transitions to `trades`. The DB trigger rejects any out-of-order transition.
3. **Mapping.** Off-chain `trades.id` (UUID) ↔ on-chain `trade_id` (u64), plus `escrow_contract_id`, stored in new columns.

## Configuration and secrets

- Configuration comes from environment variables, loaded from the repo-root `.env` by `dotenvy`.
- No variable exists for a signing key. Contract deployment uses the Stellar CLI keystore.
- CORS is an explicit origin allowlist.
