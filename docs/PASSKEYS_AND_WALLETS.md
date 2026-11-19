# Passkeys and smart wallets: integration requirements

> **Status: research only. Nothing in this document is implemented.** It records what the integration needs before any code is written.

## Goal

Let a trader sign up and approve escrow actions with a device passkey (Face ID, fingerprint, device PIN), with no seed phrase and no password, while Pactora's servers never hold anything that can move user funds.

## What we found (checked 2026-11-19)

- **Passkey Kit** is a TypeScript SDK for Stellar passkey smart wallets. A wallet is a Soroban contract (`C…` address) whose signers can be passkeys (secp256r1/WebAuthn), Ed25519 keys or **policy** contracts.
- The original repository `kalepail/passkey-kit` was **archived on 2026-07-31**; development continues at **`stellar/passkey-kit`**. Pin to a release from the new location.
- The project's own README warns users to review the contract and SDK themselves before holding meaningful value, and lists caveats including front-running of wallet deployment and the importance of keeping a durable admin signer.
- Components:
  - `PasskeyKit` (browser): create/connect a wallet, sign, manage signers. Holds no secrets.
  - `PasskeyServer` (server only): submits signed transactions through a **relayer** and queries an **indexer**. Holds the relayer API key.
  - Relayer: fee-sponsored submission (OpenZeppelin Relayer Channels on testnet in the docs), so users don't need XLM for fees.
  - Indexer: hosted Mercury passkey indexer, which maps passkey credential ids to wallet contract ids.
  - Peer dependency on `@stellar/stellar-sdk`.

Re-verify all of this against the current `stellar/passkey-kit` README before implementing. The ecosystem moves quickly.

## Requirements for Pactora

### Functional

1. **Onboarding**: create a passkey and deploy a smart wallet on Testnet; store only the wallet `C…` address and the public passkey credential id.
2. **Login**: authenticate by proving control of the wallet (challenge signed by the passkey; SEP-10/SEP-45-style web auth for contract accounts), then issue a short-lived API session.
3. **Signing escrow actions**: the API returns unsigned XDR for `fund_trade`, `accept_trade` and so on; the browser signs with the passkey; submission goes through the relayer.
4. **Recovery**: at least one additional signer (a second device passkey or an Ed25519 recovery key held by the user). Without this, a lost device means lost funds.
5. **Funding**: users need testnet USDC (and a USDC trustline/balance on the wallet). Document the faucet path for testers.

### Security

- The **relayer API key** is the only new server secret. It must live in a secrets manager or the deployment environment, never in the repo or the browser. A per-client proxy (as Passkey Kit suggests) avoids exposing it.
- The backend must **never** be able to produce a passkey signature. It may build and simulate transactions, not authorise them.
- Verify the relayer cannot alter transaction contents (it only pays fees for already-authorised invocations).
- Pin smart-wallet WASM hashes and verify them before trusting a wallet as a participant.
- Rate-limit wallet creation to limit sponsored-fee abuse.

### Delegated, permission-limited execution (for the AI assistant)

A smart-wallet **policy signer** can authorise narrowly scoped actions without the user being present, for example:

> "Allow `release_payment` on escrow contract `C…` for trade `#42` only, up to 18,400 USDC, until 2026-12-31."

That is the intended route for agentic payments: the policy contract enforces the limits on-chain, and the assistant (or a backend job) can only trigger what the user pre-approved. **Open research items:**

- the policy contract interface in the current Passkey Kit release;
- how to show the user exactly what a policy allows before they approve it;
- revocation UX and expiry;
- audit status of the policy and wallet contracts.

### Infrastructure checklist

| Item | Testnet | Notes |
| --- | --- | --- |
| Stellar RPC | `https://soroban-testnet.stellar.org` | already in `.env.example` |
| Smart-wallet WASM hash | from the passkey-kit deployments doc | pin it |
| Relayer | provider account + API key | server-side secret |
| Indexer | hosted Mercury passkey indexer | or run our own |
| WebAuthn RP ID | Pactora domain | `localhost` works for development |

## Decision

Integrate **after** the escrow contract is deployed on Testnet and the API can build unsigned transactions (roadmap milestone 2). Until then, the API accepts both `G…` and `C…` addresses so any Stellar wallet can be used in testing.
