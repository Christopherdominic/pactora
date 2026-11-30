use crate::config::Config;
use sqlx::PgPool;
use std::sync::Arc;

use crate::stellar::rpc::StellarRpc;

/// Shared application state, cloned cheaply into every handler.
///
/// Note what is *not* here: no signing keys, no wallet secrets. The backend
/// never signs Stellar transactions on behalf of users.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    /// Network, contract and token configuration.
    pub stellar: StellarConfig,
    /// Read-only/submit-only Soroban RPC client (it never holds a secret).
    pub rpc: Arc<StellarRpc>,
}

/// Network and contract configuration derived from environment variables.
/// Cloned cheaply (all fields are String clones).
#[derive(Clone)]
pub struct StellarConfig {
    pub rpc_url: String,
    pub network_passphrase: String,
    pub network: String,
    pub escrow_contract_id: String,
    pub usdc_contract_id: String,
    pub escrow_token_symbol: String,
    pub escrow_token_decimals: u32,
    pub escrow_arbiter_address: String,
    pub inclusion_fee: u32,
    pub indexer_interval_seconds: u64,
    pub indexer_lookback_ledgers: u32,
}

impl StellarConfig {
    pub fn chain_writes_enabled(&self) -> bool {
        !self.escrow_contract_id.is_empty()
            && !self.usdc_contract_id.is_empty()
            && !self.escrow_arbiter_address.is_empty()
    }
}

impl AppState {
    pub fn new(db: PgPool, config: &Config) -> Self {
        let stellar = StellarConfig {
            rpc_url: config.stellar_rpc_url.clone(),
            network_passphrase: config.stellar_network_passphrase.clone(),
            network: config.stellar_network.clone(),
            escrow_contract_id: config.escrow_contract_id.clone(),
            usdc_contract_id: config.usdc_contract_id.clone(),
            escrow_token_symbol: config.escrow_token_symbol.clone(),
            escrow_token_decimals: config.escrow_token_decimals,
            escrow_arbiter_address: config.escrow_arbiter_address.clone(),
            inclusion_fee: config.stellar_inclusion_fee,
            indexer_interval_seconds: config.stellar_indexer_interval_seconds,
            indexer_lookback_ledgers: config.stellar_indexer_lookback_ledgers,
        };
        Self {
            db,
            rpc: Arc::new(StellarRpc::new(stellar.clone())),
            stellar,
        }
    }
}
