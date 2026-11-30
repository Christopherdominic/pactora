//! Minimal typed Soroban JSON-RPC client.
//!
//! Only the methods Pactora needs:
//! * `getLatestLedger` / `getNetwork` — configuration sanity checks
//! * `getLedgerEntries` — read account sequence numbers and escrow storage
//! * `simulateTransaction` — build resource footprint and auth entries
//! * `sendTransaction` — forward a user-signed envelope
//! * `getTransaction` — verify the submitted hash
//! * `getEvents` — index authoritative contract events
//!
//! This client is intentionally thin: it never signs and holds no secrets.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Error
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum RpcError {
    #[error("Soroban RPC HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Soroban RPC returned an error ({code}): {message}")]
    Protocol { code: i64, message: String },
    #[error("Soroban RPC response parsing failed: {0}")]
    Parse(String),
}

// ---------------------------------------------------------------------------
// Generic JSON-RPC envelope
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct RpcRequest<'a, P: Serialize> {
    jsonrpc: &'a str,
    id: u32,
    method: &'a str,
    params: P,
}

#[derive(Deserialize)]
struct RpcResponse<R> {
    result: Option<R>,
    error: Option<RpcErrorBody>,
}

#[derive(Deserialize)]
struct RpcErrorBody {
    code: i64,
    message: String,
}

async fn call<P: Serialize, R: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    rpc_url: &str,
    id: u32,
    method: &str,
    params: P,
) -> Result<R, RpcError> {
    let req = RpcRequest {
        jsonrpc: "2.0",
        id,
        method,
        params,
    };
    let resp: RpcResponse<R> = client.post(rpc_url).json(&req).send().await?.json().await?;
    if let Some(e) = resp.error {
        return Err(RpcError::Protocol {
            code: e.code,
            message: e.message,
        });
    }
    resp.result
        .ok_or_else(|| RpcError::Parse("missing 'result' field".into()))
}

// ---------------------------------------------------------------------------
// getLatestLedger
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct LatestLedgerResponse {
    pub sequence: u32,
}

pub async fn get_latest_ledger(
    client: &reqwest::Client,
    rpc_url: &str,
) -> Result<LatestLedgerResponse, RpcError> {
    call(client, rpc_url, 1, "getLatestLedger", serde_json::json!({})).await
}

// ---------------------------------------------------------------------------
// getTransaction
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct GetTransactionResponse {
    /// "SUCCESS", "FAILED", or "NOT_FOUND"
    pub status: String,
    #[serde(rename = "resultMetaXdr")]
    pub result_meta_xdr: Option<String>,
    #[serde(rename = "resultXdr")]
    pub result_xdr: Option<String>,
    pub ledger: Option<u32>,
    #[serde(rename = "createdAt")]
    pub created_at: Option<String>,
}

#[derive(Serialize)]
struct GetTransactionParams {
    hash: String,
}

pub async fn get_transaction(
    client: &reqwest::Client,
    rpc_url: &str,
    tx_hash: &str,
) -> Result<GetTransactionResponse, RpcError> {
    call(
        client,
        rpc_url,
        2,
        "getTransaction",
        GetTransactionParams {
            hash: tx_hash.to_owned(),
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// getLedgerEntries
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct GetLedgerEntriesParams {
    keys: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct GetLedgerEntriesResponse {
    pub entries: Option<Vec<LedgerEntry>>,
    #[serde(rename = "latestLedger")]
    pub latest_ledger: u32,
}

#[derive(Debug, Deserialize)]
pub struct LedgerEntry {
    /// Base64-encoded LedgerEntryData XDR.
    pub xdr: String,
    #[serde(rename = "lastModifiedLedgerSeq")]
    pub last_modified_ledger_seq: Option<u32>,
}

pub async fn get_ledger_entries(
    client: &reqwest::Client,
    rpc_url: &str,
    keys: &[String],
) -> Result<GetLedgerEntriesResponse, RpcError> {
    call(
        client,
        rpc_url,
        3,
        "getLedgerEntries",
        GetLedgerEntriesParams {
            keys: keys.to_vec(),
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// simulateTransaction
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SimulateTransactionResponse {
    #[serde(rename = "transactionData")]
    pub transaction_data: Option<String>,
    #[serde(rename = "minResourceFee")]
    pub min_resource_fee: Option<String>,
    pub results: Option<Vec<SimulateResult>>,
    /// Present when simulation failed (e.g. contract error, insufficient balance).
    pub error: Option<String>,
    #[serde(rename = "latestLedger")]
    pub latest_ledger: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct SimulateResult {
    pub auth: Option<Vec<String>>,
    pub xdr: String,
}

#[derive(Serialize)]
struct SimulateTransactionParams {
    transaction: String,
}

pub async fn simulate_transaction(
    client: &reqwest::Client,
    rpc_url: &str,
    transaction_xdr: &str,
) -> Result<SimulateTransactionResponse, RpcError> {
    call(
        client,
        rpc_url,
        4,
        "simulateTransaction",
        SimulateTransactionParams {
            transaction: transaction_xdr.to_owned(),
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// sendTransaction
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct SendTransactionResponse {
    /// "PENDING", "DUPLICATE", "TRY_AGAIN_LATER" or "ERROR".
    pub status: String,
    pub hash: String,
    #[serde(rename = "errorResultXdr")]
    pub error_result_xdr: Option<String>,
    #[serde(rename = "latestLedger")]
    pub latest_ledger: Option<u32>,
}

#[derive(Serialize)]
struct SendTransactionParams {
    transaction: String,
}

pub async fn send_transaction(
    client: &reqwest::Client,
    rpc_url: &str,
    signed_xdr: &str,
) -> Result<SendTransactionResponse, RpcError> {
    call(
        client,
        rpc_url,
        5,
        "sendTransaction",
        SendTransactionParams {
            transaction: signed_xdr.to_owned(),
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// getEvents
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EventFilter {
    #[serde(rename = "type")]
    pub type_: String,
    pub contract_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
    pub limit: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetEventsParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    start_ledger: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_ledger: Option<u32>,
    filters: Vec<EventFilter>,
    pagination: Pagination,
}

#[derive(Debug, Deserialize)]
pub struct GetEventsResponse {
    pub events: Vec<ContractEvent>,
    pub cursor: Option<String>,
    #[serde(rename = "latestLedger")]
    pub latest_ledger: u32,
    #[serde(rename = "oldestLedger")]
    pub oldest_ledger: Option<u32>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ContractEvent {
    pub id: String,
    pub ledger: u32,
    #[serde(rename = "txHash")]
    pub tx_hash: String,
    #[serde(rename = "transactionIndex")]
    pub transaction_index: Option<u32>,
    #[serde(rename = "operationIndex")]
    pub operation_index: Option<u32>,
    /// Base64-encoded `ScVal` values.
    pub topic: Vec<String>,
    /// Base64-encoded `ScVal`.
    pub value: String,
}

pub async fn get_events(
    client: &reqwest::Client,
    rpc_url: &str,
    start_ledger: Option<u32>,
    end_ledger: Option<u32>,
    cursor: Option<String>,
    contract_id: &str,
    limit: u32,
) -> Result<GetEventsResponse, RpcError> {
    call(
        client,
        rpc_url,
        6,
        "getEvents",
        GetEventsParams {
            start_ledger,
            end_ledger,
            filters: vec![EventFilter {
                type_: "contract".into(),
                contract_ids: vec![contract_id.to_owned()],
            }],
            pagination: Pagination { limit, cursor },
        },
    )
    .await
}
