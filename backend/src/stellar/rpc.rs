//! High-level Stellar RPC operations used by handlers, services and indexer.
//!
//! The client still never signs. It builds/simulates unsigned transactions,
//! forwards already-signed XDR, verifies outcomes and reads contract state.

use reqwest::Client;
use std::time::Duration;

use super::http_rpc::{self, ContractEvent, GetTransactionResponse};
use super::tx::{self, SimulationResult};
use super::{OnChainTrade, TxStatus};
use crate::errors::AppError;
use crate::state::StellarConfig;

/// A thin wrapper around an HTTP client and network config, cheap to clone.
#[derive(Clone)]
pub struct StellarRpc {
    client: Client,
    cfg: StellarConfig,
}

impl StellarRpc {
    pub fn new(cfg: StellarConfig) -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .expect("reqwest client init"),
            cfg,
        }
    }

    pub fn config(&self) -> &StellarConfig {
        &self.cfg
    }

    pub async fn latest_ledger(&self) -> Result<u32, AppError> {
        http_rpc::get_latest_ledger(&self.client, &self.cfg.rpc_url)
            .await
            .map(|r| r.sequence)
            .map_err(|e| AppError::Internal(format!("Soroban RPC error: {e}")))
    }

    /// Returns the account's current sequence number.
    pub async fn account_sequence(&self, address: &str) -> Result<i64, AppError> {
        let key = super::xdr::encode_account_ledger_key(address)?;
        let resp = http_rpc::get_ledger_entries(&self.client, &self.cfg.rpc_url, &[key])
            .await
            .map_err(|e| AppError::Internal(format!("Soroban RPC error: {e}")))?;
        match resp.entries.as_deref().and_then(|e| e.first()) {
            Some(entry) => super::xdr::decode_account_sequence(&entry.xdr),
            None => Err(AppError::BadRequest(format!(
                "account {address} does not exist on this network or has no funds"
            ))),
        }
    }

    /// Simulates an unsigned transaction and returns the parts needed to
    /// assemble the final XDR the wallet will sign.
    pub async fn simulate(&self, unsigned_xdr: &str) -> Result<SimulationResult, AppError> {
        let resp = http_rpc::simulate_transaction(&self.client, &self.cfg.rpc_url, unsigned_xdr)
            .await
            .map_err(|e| AppError::Internal(format!("Soroban RPC error: {e}")))?;
        if let Some(error) = resp.error.as_deref().filter(|e| !e.is_empty()) {
            return Err(AppError::BadRequest(format!(
                "transaction simulation failed: {error}"
            )));
        }
        let transaction_data = resp
            .transaction_data
            .ok_or_else(|| AppError::Internal("simulation returned no transactionData".into()))?;
        let min_fee: i64 = resp
            .min_resource_fee
            .as_deref()
            .ok_or_else(|| AppError::Internal("simulation returned no minResourceFee".into()))?
            .parse()
            .map_err(|_| AppError::Internal("simulation returned an invalid fee".into()))?;
        // Simulation can succeed with empty results for pure auth-free calls,
        // but our invocations always have one operation.
        let auth = resp
            .results
            .as_ref()
            .and_then(|r| r.first())
            .and_then(|r| r.auth.clone())
            .unwrap_or_default();
        Ok(SimulationResult {
            transaction_data_xdr: transaction_data,
            min_resource_fee: min_fee,
            auth,
        })
    }

    /// Builds, simulates and assembles an unsigned invocation transaction.
    pub async fn prepare_invocation(
        &self,
        source: &str,
        contract_id: &str,
        function: &str,
        args: Vec<stellar_xdr::ScVal>,
    ) -> Result<String, AppError> {
        let sequence = self.account_sequence(source).await? + 1;
        let mut transaction = tx::build_transaction(
            source,
            sequence,
            100,
            &self.cfg.network_passphrase,
            contract_id,
            function,
            args,
        )?;
        let simulation_xdr = tx::unsigned_envelope_to_base64(&transaction)?;
        let simulation = self.simulate(&simulation_xdr).await?;
        tx::apply_simulation(
            &mut transaction,
            &simulation,
            source,
            self.cfg.inclusion_fee,
        )?;
        tx::unsigned_envelope_to_base64(&transaction)
    }

    /// Forwards a user-signed envelope. Returns the RPC status and hash.
    pub async fn send_signed(
        &self,
        signed_xdr: &str,
    ) -> Result<http_rpc::SendTransactionResponse, AppError> {
        http_rpc::send_transaction(&self.client, &self.cfg.rpc_url, signed_xdr)
            .await
            .map_err(|e| AppError::Internal(format!("Soroban RPC error: {e}")))
    }

    pub async fn transaction(&self, tx_hash: &str) -> Result<GetTransactionResponse, AppError> {
        http_rpc::get_transaction(&self.client, &self.cfg.rpc_url, tx_hash)
            .await
            .map_err(|e| AppError::Internal(format!("Soroban RPC error: {e}")))
    }

    /// Checks whether a submitted Stellar transaction was successful.
    pub async fn check_transaction(&self, tx_hash: &str) -> Result<TxStatus, AppError> {
        if tx_hash.len() != 64 || !tx_hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(AppError::BadRequest(
                "tx_hash must be a 64-character hex string".into(),
            ));
        }
        let resp = self.transaction(tx_hash).await?;
        Ok(match resp.status.as_str() {
            "SUCCESS" => TxStatus::Success,
            "FAILED" => TxStatus::Failed,
            _ => TxStatus::NotFound,
        })
    }

    /// Polls `getTransaction` until it reaches a final state.
    pub async fn wait_for_transaction(
        &self,
        tx_hash: &str,
        attempts: u32,
    ) -> Result<GetTransactionResponse, AppError> {
        for attempt in 0..attempts {
            let resp = self.transaction(tx_hash).await?;
            if resp.status == "SUCCESS" || resp.status == "FAILED" {
                return Ok(resp);
            }
            let delay = if attempt < 4 { 1 } else { 2 };
            tokio::time::sleep(Duration::from_secs(delay)).await;
        }
        Err(AppError::Unavailable(
            "the transaction was submitted but is not yet confirmed; retry status shortly".into(),
        ))
    }

    /// Reads contract events, optionally within a ledger range.
    pub async fn contract_events(
        &self,
        start_ledger: Option<u32>,
        end_ledger: Option<u32>,
        cursor: Option<String>,
        limit: u32,
    ) -> Result<http_rpc::GetEventsResponse, AppError> {
        http_rpc::get_events(
            &self.client,
            &self.cfg.rpc_url,
            start_ledger,
            end_ledger,
            cursor,
            &self.cfg.escrow_contract_id,
            limit,
        )
        .await
        .map_err(|e| AppError::Internal(format!("Soroban RPC error: {e}")))
    }

    /// Reads the escrow contract's storage for `on_chain_id` and returns the
    /// on-chain trade state. Returns `Ok(None)` if the contract is not
    /// configured or the entry is absent.
    pub async fn get_on_chain_trade(
        &self,
        on_chain_id: u64,
    ) -> Result<Option<OnChainTrade>, AppError> {
        if self.cfg.escrow_contract_id.is_empty() {
            return Ok(None);
        }
        let key = super::xdr::encode_ledger_key(&self.cfg.escrow_contract_id, on_chain_id)?;
        let resp = http_rpc::get_ledger_entries(&self.client, &self.cfg.rpc_url, &[key])
            .await
            .map_err(|e| AppError::Internal(format!("Soroban RPC error: {e}")))?;
        let entries = match resp.entries {
            Some(e) if !e.is_empty() => e,
            _ => return Ok(None),
        };
        super::xdr::decode_trade_from_ledger_entry(&entries[0].xdr, on_chain_id)
    }

    /// Finds the on-chain trade id created by `tx_hash` by reading the
    /// `status_changed` event emitted in the transaction's ledger.
    pub async fn find_created_trade_id(&self, tx_hash: &str, ledger: u32) -> Result<u64, AppError> {
        // `endLedger` is exclusive on Soroban RPC.
        let response = self
            .contract_events(Some(ledger), Some(ledger + 1), None, 100)
            .await?;
        for event in &response.events {
            if !event.tx_hash.eq_ignore_ascii_case(tx_hash) {
                continue;
            }
            if let Some((trade_id, _)) =
                super::xdr::decode_status_event(&event.topic, &event.value)?
            {
                return Ok(trade_id);
            }
        }
        Err(AppError::Internal(format!(
            "transaction {tx_hash} succeeded but no status_changed event was found in ledger {ledger}"
        )))
    }

    /// Reads all events for a transaction hash within a ledger range.
    pub async fn events_for_transaction(
        &self,
        tx_hash: &str,
        start_ledger: u32,
        end_ledger: u32,
    ) -> Result<Vec<ContractEvent>, AppError> {
        let response = self
            .contract_events(Some(start_ledger), Some(end_ledger), None, 100)
            .await?;
        Ok(response
            .events
            .into_iter()
            .filter(|e| e.tx_hash.eq_ignore_ascii_case(tx_hash))
            .collect())
    }
}
