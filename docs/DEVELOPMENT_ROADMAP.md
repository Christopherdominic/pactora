# Development roadmap

Milestones are ordered by dependency. Each one should end with `make check` passing and the README's "Current development status" updated. No dates are committed.

## ✅ Milestone 0: Foundation

- [x] Monorepo, Docker Compose PostgreSQL, Makefile, `.env.example`
- [x] Axum API: health, list/get/create trades, structured errors, validation
- [x] `trades` migration with a status-transition trigger
- [x] Soroban escrow contract with 23 unit tests
- [x] Next.js app: landing, dashboard, create trade, trade details, transactions (demo)
- [x] Assistant action layer with authorization (read-only, no LLM)
- [x] Build contract WASM with the verified Stellar CLI 25.2.0 release (the default CLI in this environment remains 25.0.0)
- [ ] CI pipeline running `make check` (GitHub Actions with a Postgres service)

## ✅ Milestone 1: On-chain escrow on Testnet

**Goal:** a trade created in Pactora can be accepted, funded, shipped, confirmed and released on Testnet, with the database following the chain.

1. [x] Deploy the escrow contract to Testnet and record `ESCROW_CONTRACT_ID`. Configure the Circle-issued Testnet USDC SAC (`CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA`) after verifying its symbol/decimals; keep the address network-specific.
2. [x] Migration: add `on_chain_trade_id`, `escrow_contract_id`, `arbiter_id`, `token_contract_id`, `delivery_confirmed`, `chain_updated_at` to `trades`; add `contract_events` (unique RPC event id) and `indexer_state`.
3. [x] Backend: Stellar RPC client (account sequence, simulate, send, getTransaction, getEvents) with `stellar-xdr` transaction assembly and Ed25519 verification.
4. [x] Per-action prepare routes return **unsigned XDR** after off-chain role/state checks; `POST /transactions/{id}/submit` verifies the signed body and signature.
5. [x] Event indexer task: poll `getEvents`, persist events idempotently, apply the same contract-state reconciliation.
6. [x] Live transaction history via `GET /api/v1/transactions` and the trade page; demo fallback is clearly labelled.
7. [x] Frontend: Freighter `signTransaction` on the prepared envelope, submit, show pending/success/failure and verified contract state.
8. [x] Real Testnet end-to-end run through the API with buyer, seller and arbiter identities, including negative authorization and duplicate-submission checks.

## Milestone 2: Identity and passkey wallets

1. [x] Wallet-based authentication (SEP-53 challenge/response) → short-lived sessions; frontend uses Freighter and an HttpOnly BFF cookie.
2. [x] Authorization on trade reads and create; users see and create only within their participant scope.
3. Passkey smart-wallet onboarding and signing per [PASSKEYS_AND_WALLETS.md](PASSKEYS_AND_WALLETS.md).
4. [x] Remove the self-declared `actor` from the assistant API; derive it from the session.

## Milestone 3: AI trade assistant

1. Provider-agnostic adapter: LLM tool definitions generated from `AssistantAction`.
2. Chat UI with explicit confirmation for every draft or intent.
3. `prepare_payment` returns real unsigned XDR (from milestone 1).
4. Research spike: policy signers for bounded, delegated execution; threat model before any automation.

## Milestone 4: Hardening

- Contract: replace the single-arbiter model, add a buyer auto-confirm window, property and fuzz tests, external audit.
- API: rate limiting, request size limits, structured audit log, OpenAPI spec generated from code.
- Notifications (email/SMS/WhatsApp) for counterparty actions.
- Observability: metrics, tracing export, alerting.
- Mainnet readiness review. Mainnet stays disabled until this milestone is complete.

## Ideas (unscheduled)

- Milestone or partial payments
- Local-currency on/off-ramps via SEP-24/SEP-31 anchors (NGN, GHS)
- Logistics or oracle integrations for delivery evidence
- Trade document attachments (invoices, bills of lading) with content hashes stored on-chain
