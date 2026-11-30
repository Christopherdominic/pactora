//! Real Testnet end-to-end exerciser for the Pactora API.
//!
//! This is a **client**, exactly like the browser + Freighter flow:
//! 1. signs the SEP-53 login challenge with a local Ed25519 key;
//! 2. asks the backend to prepare each Soroban transaction;
//! 3. signs the returned unsigned XDR on the client side;
//! 4. posts the signed envelope back to the backend for verification/submit.
//!
//! Secrets are read from `BUYER_SECRET`, `SELLER_SECRET` and `ARBITER_SECRET`
//! environment variables and are never printed. Only public addresses and
//! transaction hashes are logged.
//!
//! Run from the repository root with the backend up:
//! ```sh
//! BUYER_SECRET=... SELLER_SECRET=... ARBITER_SECRET=... \
//!   cargo run --manifest-path backend/Cargo.toml --example e2e
//! ```

use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use pactora_backend::stellar::tx;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use stellar_xdr::{
    DecoratedSignature, Hash, Limits, Signature, SignatureHint, Transaction, TransactionEnvelope,
    TransactionSignaturePayload, TransactionSignaturePayloadTaggedTransaction,
    TransactionV1Envelope, WriteXdr,
};

type Error = Box<dyn std::error::Error + Send + Sync>;

const DEFAULT_API: &str = "http://127.0.0.1:8080";
const PASSPHRASE: &str = "Test SDF Network ; September 2015";

struct Party {
    name: &'static str,
    key: SigningKey,
    address: String,
    token: String,
}

impl Party {
    fn from_env(name: &'static str, var: &str) -> Result<Self, Error> {
        let secret = std::env::var(var).map_err(|_| format!("{var} is not set"))?;
        let key = parse_secret(&secret)?;
        let address = address_of(&key);
        Ok(Self {
            name,
            key,
            address,
            token: String::new(),
        })
    }
}

fn parse_secret(secret: &str) -> Result<SigningKey, Error> {
    let secret = secret.trim();
    // Stellar secret seeds are S... strkeys; also accept the raw seed phrase
    // stored by `stellar keys generate` (a 24-word mnemonic).
    let seed: [u8; 32] = if secret.starts_with('S') && secret.len() == 56 {
        stellar_strkey::ed25519::PrivateKey::from_string(secret)
            .map_err(|e| format!("invalid Stellar secret key: {e:?}"))?
            .0
    } else {
        return Err(
            "SELLER_SECRET/BUYER_SECRET/ARBITER_SECRET must be an S... Stellar secret seed".into(),
        );
    };
    Ok(SigningKey::from_bytes(&seed))
}

fn address_of(key: &SigningKey) -> String {
    stellar_strkey::Strkey::PublicKeyEd25519(stellar_strkey::ed25519::PublicKey(
        key.verifying_key().to_bytes(),
    ))
    .to_string()
    .as_str()
    .to_owned()
}

async fn call(
    client: &reqwest::Client,
    method: &str,
    url: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> Result<Value, Error> {
    let mut request = client.request(reqwest::Method::from_bytes(method.as_bytes())?, url);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    let response = request.send().await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        return Err(format!("{method} {url} -> {status}: {text}").into());
    }
    Ok(serde_json::from_str(&text)?)
}

async fn login(client: &reqwest::Client, api: &str, party: &mut Party) -> Result<(), Error> {
    let challenge = call(
        client,
        "POST",
        &format!("{api}/api/v1/auth/challenge"),
        None,
        Some(json!({ "address": party.address })),
    )
    .await?;
    let message = challenge["message"].as_str().unwrap();
    let nonce = challenge["nonce"].as_str().unwrap();

    let mut payload = b"Stellar Signed Message:\n".to_vec();
    payload.extend_from_slice(message.as_bytes());
    let digest = Sha256::digest(payload);
    let signature = party.key.sign(&digest);
    let signature = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());

    let session = call(
        client,
        "POST",
        &format!("{api}/api/v1/auth/login"),
        None,
        Some(json!({
            "address": party.address,
            "nonce": nonce,
            "signature": signature,
        })),
    )
    .await?;
    party.token = session["access_token"]
        .as_str()
        .ok_or("login returned no access_token")?
        .to_owned();
    println!("  signed in {} ({})", party.name, party.address);
    Ok(())
}

fn sign_prepared(tx: &Transaction, key: &SigningKey) -> Result<String, Error> {
    let payload = TransactionSignaturePayload {
        network_id: Hash(Sha256::digest(PASSPHRASE.as_bytes()).into()),
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(tx.clone()),
    };
    let digest = Sha256::digest(payload.to_xdr(Limits::none())?);
    let signature = key.sign(&digest);
    let public = key.verifying_key().to_bytes();
    let envelope = TransactionEnvelope::Tx(TransactionV1Envelope {
        tx: tx.clone(),
        signatures: vec![DecoratedSignature {
            hint: SignatureHint([public[28], public[29], public[30], public[31]]),
            signature: Signature(signature.to_bytes().to_vec().try_into()?),
        }]
        .try_into()?,
    });
    Ok(envelope.to_xdr_base64(Limits::none())?.trim().to_owned())
}

/// Prepare with `path`, sign the returned XDR, submit it, print the outcome.
struct StepResult {
    submitted: Value,
    transaction_id: String,
    signed_xdr: String,
}

async fn step(
    client: &reqwest::Client,
    api: &str,
    trade_id: &str,
    party: &Party,
    path: &str,
    label: &str,
) -> Result<StepResult, Error> {
    let prepared = call(
        client,
        "POST",
        &format!("{api}/api/v1/trades/{trade_id}/{path}"),
        Some(&party.token),
        Some(json!({})),
    )
    .await?;
    let transaction_id = prepared["transaction"]["id"]
        .as_str()
        .ok_or("prepare returned no transaction id")?
        .to_owned();
    let unsigned = prepared["unsigned_xdr"]
        .as_str()
        .ok_or("prepare returned no unsigned_xdr")?;
    let envelope = tx::envelope_from_base64(unsigned)?;
    let transaction = tx::envelope_transaction(&envelope)?;
    let signed = sign_prepared(transaction, &party.key)?;

    let submitted = call(
        client,
        "POST",
        &format!("{api}/api/v1/transactions/{transaction_id}/submit"),
        Some(&party.token),
        Some(json!({ "signed_xdr": &signed })),
    )
    .await?;
    let status = submitted["transaction"]["status"].as_str().unwrap_or("?");
    let hash = submitted["transaction"]["tx_hash"].as_str().unwrap_or("-");
    let chain_status = submitted["on_chain"]["status"].as_str().unwrap_or("-");
    println!("  {label:<18} {status:<9} chain={chain_status:<9} tx={hash}");
    if status != "CONFIRMED" {
        return Err(format!("{label} did not confirm: {submitted}").into());
    }
    Ok(StepResult {
        submitted,
        transaction_id,
        signed_xdr: signed,
    })
}

/// Asserts that a lifecycle action is rejected before anything is submitted.
async fn expect_rejected(
    client: &reqwest::Client,
    api: &str,
    trade_id: &str,
    party: &Party,
    path: &str,
    label: &str,
    expected: &[u16],
) -> Result<(), Error> {
    let response = client
        .post(format!("{api}/api/v1/trades/{trade_id}/{path}"))
        .bearer_auth(&party.token)
        .json(&json!({}))
        .send()
        .await?;
    let status = response.status().as_u16();
    let body = response.text().await?;
    if !expected.contains(&status) {
        return Err(
            format!("{label} expected rejection {expected:?}, got {status}: {body}").into(),
        );
    }
    println!("  {label:<32} rejected ({status})");
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Error> {
    let api = std::env::var("PACTORA_API").unwrap_or_else(|_| DEFAULT_API.to_owned());
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()?;

    println!("Pactora Testnet E2E against {api}");
    let mut buyer = Party::from_env("buyer", "BUYER_SECRET")?;
    let mut seller = Party::from_env("seller", "SELLER_SECRET")?;
    let mut arbiter = Party::from_env("arbiter", "ARBITER_SECRET")?;

    println!("1. Wallet sign-in");
    login(&client, &api, &mut buyer).await?;
    login(&client, &api, &mut seller).await?;
    login(&client, &api, &mut arbiter).await?;

    println!("2. Create off-chain trade");
    let deadline = chrono::Utc::now() + chrono::Duration::days(7);
    let trade = call(
        &client,
        "POST",
        &format!("{api}/api/v1/trades"),
        Some(&buyer.token),
        Some(json!({
            "buyer_id": buyer.address,
            "seller_id": seller.address,
            "description": "E2E integration run: 1.25 USDC escrow on Stellar Testnet",
            "amount": "1.25",
            "asset": "USDC",
            "network": "testnet",
            "delivery_deadline": deadline.to_rfc3339(),
        })),
    )
    .await?;
    let trade_id = trade["id"].as_str().unwrap().to_owned();
    println!("  trade {trade_id} status={}", trade["status"]);

    println!("3. Escrow lifecycle (wallet-signed contract calls)");
    step(
        &client,
        &api,
        &trade_id,
        &buyer,
        "create-escrow",
        "create_trade",
    )
    .await?;

    // Diagnostic hook: stop after the trade is registered on-chain. This is
    // used to drive the remaining steps from a wallet/CLI and confirm the
    // background indexer catches events the backend never submitted.
    if std::env::var("E2E_STOP_AFTER").ok().as_deref() == Some("create") {
        println!("  stopping after escrow creation; trade {trade_id}");
        return Ok(());
    }

    // Authorization checks: wrong wallet, wrong state. These fail before any
    // simulation or signing, and must not change the trade.
    expect_rejected(
        &client,
        &api,
        &trade_id,
        &buyer,
        "accept",
        "buyer cannot accept",
        &[403],
    )
    .await?;
    step(&client, &api, &trade_id, &seller, "accept", "accept_trade").await?;
    expect_rejected(
        &client,
        &api,
        &trade_id,
        &seller,
        "fund",
        "seller cannot fund",
        &[403],
    )
    .await?;
    step(&client, &api, &trade_id, &buyer, "fund", "fund_trade").await?;
    expect_rejected(
        &client,
        &api,
        &trade_id,
        &seller,
        "accept",
        "accept after funding",
        &[409],
    )
    .await?;
    expect_rejected(
        &client,
        &api,
        &trade_id,
        &buyer,
        "release",
        "release before shipping",
        &[409],
    )
    .await?;

    step(&client, &api, &trade_id, &seller, "ship", "mark_shipped").await?;
    expect_rejected(
        &client,
        &api,
        &trade_id,
        &buyer,
        "release",
        "release before delivery confirmation",
        &[409],
    )
    .await?;
    step(
        &client,
        &api,
        &trade_id,
        &buyer,
        "confirm-delivery",
        "confirm_delivery",
    )
    .await?;
    expect_rejected(
        &client,
        &api,
        &trade_id,
        &buyer,
        "confirm-delivery",
        "duplicate delivery confirmation",
        &[409],
    )
    .await?;
    let release = step(
        &client,
        &api,
        &trade_id,
        &buyer,
        "release",
        "release_payment",
    )
    .await?;
    expect_rejected(
        &client,
        &api,
        &trade_id,
        &buyer,
        "release",
        "release after completion",
        &[409],
    )
    .await?;

    // Replaying the exact signed envelope must be idempotent: the backend
    // returns the already-confirmed transaction instead of resubmitting it.
    let replay = call(
        &client,
        "POST",
        &format!(
            "{api}/api/v1/transactions/{}/submit",
            release.transaction_id
        ),
        Some(&buyer.token),
        Some(json!({ "signed_xdr": release.signed_xdr })),
    )
    .await?;
    let replay_hash = replay["transaction"]["tx_hash"].as_str().unwrap_or("-");
    let release_hash = release.submitted["transaction"]["tx_hash"]
        .as_str()
        .unwrap_or("-");
    if replay["transaction"]["status"] != "CONFIRMED" || replay_hash != release_hash {
        return Err(format!("duplicate submission was not idempotent: {replay}").into());
    }
    println!(
        "  {:<18} {:<9} same tx={}",
        "duplicate submit", "CONFIRMED", replay_hash
    );

    println!("4. Verify database and contract state");
    let trade = call(
        &client,
        "GET",
        &format!("{api}/api/v1/trades/{trade_id}"),
        Some(&buyer.token),
        None,
    )
    .await?;
    let chain = call(
        &client,
        "GET",
        &format!("{api}/api/v1/trades/{trade_id}/chain"),
        Some(&buyer.token),
        None,
    )
    .await?;
    let transactions = call(
        &client,
        "GET",
        &format!("{api}/api/v1/transactions?trade_id={trade_id}"),
        Some(&buyer.token),
        None,
    )
    .await?;

    println!(
        "  db status={} on_chain_trade_id={} delivery_confirmed={}",
        trade["status"], trade["on_chain_trade_id"], trade["delivery_confirmed"]
    );
    println!(
        "  chain status={} amount={} token={}",
        chain["on_chain"]["status"],
        chain["on_chain"]["amount_stroops"],
        chain["on_chain"]["token"]
    );
    let confirmed = transactions["transactions"]
        .as_array()
        .map(|items| items.iter().filter(|t| t["status"] == "CONFIRMED").count())
        .unwrap_or(0);
    println!("  confirmed transactions={confirmed}");

    if trade["status"] != "COMPLETED" || chain["on_chain"]["status"] != "Completed" {
        return Err(format!(
            "expected COMPLETED/Completed, got {}/{}",
            trade["status"], chain["on_chain"]["status"]
        )
        .into());
    }
    if confirmed != 6 {
        return Err(format!("expected 6 confirmed transactions, got {confirmed}").into());
    }
    if trade["delivery_confirmed"] != true {
        return Err("delivery_confirmed was not mirrored from contract state".into());
    }
    if chain["on_chain"]["amount_stroops"] != 12_500_000 {
        return Err(format!(
            "expected 12,500,000 base units, got {}",
            chain["on_chain"]["amount_stroops"]
        )
        .into());
    }
    println!("E2E completed successfully.");
    Ok(())
}
