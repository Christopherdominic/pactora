# Pactora contracts

Cargo workspace for Pactora's Soroban smart contracts.

| Contract | Description | Status |
| --- | --- | --- |
| [`escrow`](escrow) | Trade escrow: create, accept, fund, ship, confirm, release, dispute, refund, cancel | Unit-tested; deployed to Testnet; connected to the API; **not audited** |

Testnet contract: `CC2VEPUDIWAF76O3WLPBOF2KT5B5WM2KGY6B66KFGYMBS5N4HDHHQDNE`.
Deployment transaction: [34fe9955c7f497c5cae051262a4c4a140e0337fb737f01518205d37fdfa6baea](https://stellar.expert/explorer/testnet/tx/34fe9955c7f497c5cae051262a4c4a140e0337fb737f01518205d37fdfa6baea).

## Requirements

- Rust with the `wasm32v1-none` target: `rustup target add wasm32v1-none`
- **Stellar CLI ≥ 25.2.0** for `stellar contract build` (soroban-sdk 29 refuses to build with older CLIs)

## Commands (from the repo root)

```bash
make contract-test     # unit tests (native, no CLI needed)
make contract-lint     # rustfmt + clippy
make contract-build    # WASM → contracts/target/wasm32v1-none/release/pactora_escrow.wasm
```

## Why a separate workspace?

Contracts need a size-optimised release profile (`opt-level = "z"`, `lto`, `panic = "abort"`, `overflow-checks = true`) and the `soroban-sdk` dependency tree. Keeping them apart from `backend/` avoids applying those settings to the API server.

Design notes: [docs/SMART_CONTRACT_DESIGN.md](../docs/SMART_CONTRACT_DESIGN.md).
