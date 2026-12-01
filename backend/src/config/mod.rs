//! Configuration loaded from environment variables (see `.env.example`).
use std::env;

#[derive(Debug, Clone)]
pub struct Config {
    pub database_url: String,
    pub database_max_connections: u32,
    pub host: String,
    pub port: u16,
    /// Browser origins allowed to call the API (the Next.js frontend).
    pub cors_allowed_origins: Vec<String>,
    /// Stellar network: "testnet" or "mainnet". Only testnet is accepted.
    pub stellar_network: String,
    /// Soroban RPC endpoint (e.g. https://soroban-testnet.stellar.org).
    pub stellar_rpc_url: String,
    /// Stellar network passphrase used for transaction signing & verification.
    pub stellar_network_passphrase: String,
    /// Deployed escrow contract id (C...). Empty until deployed.
    pub escrow_contract_id: String,
    /// SEP-41 token contract id used for escrow. USDC SAC on Testnet.
    pub usdc_contract_id: String,
    /// Human-readable token symbol (display only; never an on-chain authority).
    pub escrow_token_symbol: String,
    /// Token base-unit decimals. Stellar assets use 7.
    pub escrow_token_decimals: u32,
    /// Trusted dispute/refund arbiter address for new trades.
    pub escrow_arbiter_address: String,
    /// Extra stroops added to the simulated resource fee.
    pub stellar_inclusion_fee: u32,
    /// How often the contract event indexer polls, in seconds.
    pub stellar_indexer_interval_seconds: u64,
    /// Maximum number of ledgers the indexer tries to scan on first start.
    pub stellar_indexer_lookback_ledgers: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required environment variable {0}")]
    Missing(&'static str),
    #[error("invalid value for {name}: {reason}")]
    Invalid { name: &'static str, reason: String },
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        let database_url =
            env::var("DATABASE_URL").map_err(|_| ConfigError::Missing("DATABASE_URL"))?;

        let stellar_network = env::var("STELLAR_NETWORK").unwrap_or_else(|_| "testnet".into());
        let stellar_rpc_url = env::var("STELLAR_RPC_URL")
            .unwrap_or_else(|_| "https://soroban-testnet.stellar.org".into());
        let stellar_network_passphrase = env::var("STELLAR_NETWORK_PASSPHRASE")
            .unwrap_or_else(|_| "Test SDF Network ; September 2015".into());
        let escrow_arbiter_address = env::var("ESCROW_ARBITER_ADDRESS").unwrap_or_default();

        // Managed platforms (Render, Railway, Fly, Heroku) inject a dynamic
        // `PORT` and expect the process to bind `0.0.0.0`. Honour explicit
        // `BACKEND_HOST`/`BACKEND_PORT` overrides, otherwise fall back to the
        // platform port and a public bind when one is present, and to the local
        // loopback defaults when it is not.
        let platform_port = env::var("PORT").ok();
        let host = env::var("BACKEND_HOST").unwrap_or_else(|_| {
            if platform_port.is_some() {
                "0.0.0.0".into()
            } else {
                "127.0.0.1".into()
            }
        });
        let port = match env::var("BACKEND_PORT") {
            Ok(raw) => raw.parse::<u16>().map_err(|e| ConfigError::Invalid {
                name: "BACKEND_PORT",
                reason: e.to_string(),
            })?,
            Err(_) => match platform_port {
                Some(raw) => raw.parse::<u16>().map_err(|e| ConfigError::Invalid {
                    name: "PORT",
                    reason: e.to_string(),
                })?,
                None => 8080,
            },
        };

        Ok(Self {
            database_url,
            database_max_connections: parse_or("DATABASE_MAX_CONNECTIONS", 10)?,
            host,
            port,
            cors_allowed_origins: env::var("CORS_ALLOWED_ORIGINS")
                .unwrap_or_else(|_| "http://localhost:3000".into())
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            stellar_network,
            stellar_rpc_url,
            stellar_network_passphrase,
            escrow_contract_id: env::var("ESCROW_CONTRACT_ID").unwrap_or_default(),
            usdc_contract_id: env::var("USDC_CONTRACT_ID").unwrap_or_default(),
            escrow_token_symbol: env::var("ESCROW_TOKEN_SYMBOL")
                .unwrap_or_else(|_| "USDC".into())
                .trim()
                .to_uppercase(),
            escrow_token_decimals: parse_or("ESCROW_TOKEN_DECIMALS", 7)?,
            escrow_arbiter_address,
            stellar_inclusion_fee: parse_or("STELLAR_INCLUSION_FEE", 100_000)?,
            stellar_indexer_interval_seconds: parse_or("STELLAR_INDEXER_INTERVAL_SECONDS", 5)?,
            stellar_indexer_lookback_ledgers: parse_or("STELLAR_INDEXER_LOOKBACK_LEDGERS", 500)?,
        })
    }

    pub fn socket_addr(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }

    /// Returns true if the escrow contract has been configured.
    pub fn has_escrow_contract(&self) -> bool {
        !self.escrow_contract_id.is_empty()
    }

    /// Returns true if chain writes are fully configured.
    pub fn chain_writes_enabled(&self) -> bool {
        self.has_escrow_contract()
            && !self.usdc_contract_id.is_empty()
            && !self.escrow_arbiter_address.is_empty()
    }
}

fn parse_or<T: std::str::FromStr>(name: &'static str, default: T) -> Result<T, ConfigError>
where
    T::Err: std::fmt::Display,
{
    match env::var(name) {
        Ok(raw) => raw.parse().map_err(|e: T::Err| ConfigError::Invalid {
            name,
            reason: e.to_string(),
        }),
        Err(_) => Ok(default),
    }
}
