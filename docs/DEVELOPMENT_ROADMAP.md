# Development roadmap

Milestones are ordered by dependency. Each one should end with `make check` passing and the README's "Current development status" updated. No dates are committed.

## ✅ Milestone 0: Foundation (current)

- [x] Monorepo, Docker Compose PostgreSQL, Makefile, `.env.example`
- [x] Axum API: health, list/get/create trades, structured errors, validation
- [x] `trades` migration with a status-transition trigger
- [x] Soroban escrow contract with 22 unit tests
- [x] Next.js app: landing, dashboard, create trade, trade details, transactions (demo)
- [x] Assistant action layer with authorization (read-only, no LLM)
- [ ] Upgrade Stellar CLI to ≥ 25.2.0 and confirm `make contract-build`
- [ ] CI pipeline running `make check` (GitHub Actions with a Postgres service)

## Milestone 1: On-chain escrow on Testnet

**Goal:** a trade created in Pactora can be accepted, funded, shipped, confirmed and released on Testnet, with the database following the chain.

1. Deploy the escrow contract to Testnet; record `ESCROW_CONTRACT_ID` and `USDC_CONTRACT_ID`.
2. Migration: add `onchain_trade_id`, `escrow_contract_id`, `arbiter_id` to `trades`; add a `trade_events` table (ledger, tx hash, event index, status; unique on `(tx_hash, event_index)`).
3. Backend: a Stellar RPC client module (simulate, getEvents, getTransaction) using `stellar-xdr`/`stellar-rpc-client` crates. Pin versions after checking compatibility.
4. `POST /api/v1/trades/{id}/transactions` returns **unsigned XDR** for a requested contract call, after authorization checks.
5. Event indexer task: poll `getEvents`, persist events idempotently, and apply status transitions (the DB trigger guards ordering).
6. Replace demo transaction history with `GET /api/v1/trades/{id}/transactions` and `GET /api/v1/transactions`.
7. Frontend: connect a standard Stellar wallet (e.g. Freighter) to sign XDR for testing, before passkeys arrive.

## Milestone 2: Identity and passkey wallets

1. Wallet-based authentication (challenge/response) → short-lived sessions.
2. Authorization on every endpoint: users see and act on only their own trades.
3. Passkey smart-wallet onboarding and signing per [PASSKEYS_AND_WALLETS.md](PASSKEYS_AND_WALLETS.md).
4. Remove the self-declared `actor` from the assistant API; derive it from the session.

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
