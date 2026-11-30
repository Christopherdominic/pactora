//! Soroban transaction construction, assembly and signature verification.
//!
//! The backend **builds** the exact transaction a wallet must sign, but never
//! signs it. `prepare` returns base64 `TransactionEnvelope` XDR with empty
//! signatures; the user's wallet (Freighter) signs it; `submit` decodes the
//! signed envelope, checks that the transaction body is byte-for-byte the one
//! that was prepared, verifies the authenticated actor's Ed25519 signature, and
//! only then forwards it to Soroban RPC.
//!
//! This means:
//! * the backend cannot change a user's transaction after they approve it;
//! * a client cannot swap the contract, function or arguments at submit time;
//! * a client cannot submit unsigned or differently-signed XDR.

use base64::Engine as _;
use sha2::{Digest, Sha256};
use stellar_xdr::{
    AccountId, ContractId, DecoratedSignature, Hash, HostFunction, Int128Parts, InvokeContractArgs,
    InvokeHostFunctionOp, Limits, Memo, MuxedAccount, Operation, OperationBody, Preconditions,
    PublicKey, ReadXdr, ScAddress, ScSymbol, ScVal, SequenceNumber, SignatureHint,
    SorobanAuthorizationEntry, SorobanCredentials, SorobanTransactionData, StringM, Transaction,
    TransactionEnvelope, TransactionExt, TransactionSignaturePayload,
    TransactionSignaturePayloadTaggedTransaction, TransactionV1Envelope, Uint256, VecM, WriteXdr,
};

use super::OnChainStatus;
use crate::errors::AppError;

const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::STANDARD;

// ---------------------------------------------------------------------------
// Small value constructors
// ---------------------------------------------------------------------------

pub fn symbol(s: &str) -> Result<ScSymbol, AppError> {
    let bytes: Vec<u8> = s.as_bytes().to_vec();
    StringM::<32>::try_from(bytes)
        .map(ScSymbol)
        .map_err(|_| AppError::Internal(format!("'{s}' exceeds the Soroban symbol limit")))
}

pub fn address_scval(address: &str) -> Result<ScAddress, AppError> {
    match stellar_strkey::Strkey::from_string(address) {
        Ok(stellar_strkey::Strkey::PublicKeyEd25519(key)) => Ok(ScAddress::Account(AccountId(
            PublicKey::PublicKeyTypeEd25519(Uint256(key.0)),
        ))),
        Ok(stellar_strkey::Strkey::Contract(contract)) => {
            Ok(ScAddress::Contract(ContractId(Hash(contract.0))))
        }
        _ => Err(AppError::BadRequest(format!(
            "'{address}' is not a Stellar account (G...) or contract (C...) address"
        ))),
    }
}

pub fn account_hash(address: &str) -> Result<Hash, AppError> {
    use std::str::FromStr as _;
    match stellar_strkey::Strkey::from_str(address) {
        Ok(stellar_strkey::Strkey::PublicKeyEd25519(key)) => Ok(Hash(key.0)),
        _ => Err(AppError::BadRequest(format!(
            "'{address}' is not a Stellar G... account address"
        ))),
    }
}

pub fn i128_scval(value: i128) -> ScVal {
    ScVal::I128(Int128Parts {
        hi: (value >> 64) as i64,
        lo: value as u64,
    })
}

// ---------------------------------------------------------------------------
// Transaction building
// ---------------------------------------------------------------------------

/// Builds an unsigned Soroban contract-invocation transaction.
///
/// `source` must be the account whose implicit authorization the contract
/// requires (buyer, seller, or arbiter for the given action). Using the actor
/// as the transaction source means only one signature is required.
pub fn build_transaction(
    source: &str,
    sequence: i64,
    fee: u32,
    network_passphrase: &str,
    contract_id: &str,
    function: &str,
    args: Vec<ScVal>,
) -> Result<Transaction, AppError> {
    let network_id = Hash(Sha256::digest(network_passphrase.as_bytes()).into());
    let _ = network_id; // kept for readability; used by `hash_hex`
    let source_hash = account_hash(source)?;
    let contract_address = address_scval(contract_id)?;
    let args: VecM<ScVal> = args
        .try_into()
        .map_err(|_| AppError::Internal("too many contract arguments".into()))?;
    let op = Operation {
        source_account: None,
        body: OperationBody::InvokeHostFunction(InvokeHostFunctionOp {
            host_function: HostFunction::InvokeContract(InvokeContractArgs {
                contract_address,
                function_name: symbol(function)?,
                args,
            }),
            auth: VecM::default(),
        }),
    };
    Ok(Transaction {
        source_account: MuxedAccount::Ed25519(Uint256(source_hash.0)),
        fee,
        seq_num: SequenceNumber(sequence),
        cond: Preconditions::None,
        memo: Memo::None,
        operations: vec![op]
            .try_into()
            .map_err(|_| AppError::Internal("operation list overflow".into()))?,
        ext: TransactionExt::V0,
    })
}

/// Wraps a transaction in an empty-signature envelope. This is the format
/// Freighter (and Soroban RPC `simulateTransaction`) expect.
pub fn unsigned_envelope(tx: Transaction) -> TransactionEnvelope {
    TransactionEnvelope::Tx(TransactionV1Envelope {
        tx,
        signatures: VecM::default(),
    })
}

pub fn unsigned_envelope_to_base64(tx: &Transaction) -> Result<String, AppError> {
    let envelope = unsigned_envelope(tx.clone());
    envelope_to_base64(&envelope)
}

pub fn transaction_to_base64(tx: &Transaction) -> Result<String, AppError> {
    tx.to_xdr_base64(Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode transaction: {e}")))
}

pub fn transaction_from_base64(xdr: &str) -> Result<Transaction, AppError> {
    let bytes = B64
        .decode(xdr.trim())
        .map_err(|_| AppError::BadRequest("transaction XDR is not valid base64".into()))?;
    Transaction::from_xdr(&bytes, Limits::none())
        .map_err(|e| AppError::BadRequest(format!("could not decode transaction XDR: {e}")))
}

pub fn envelope_from_base64(xdr: &str) -> Result<TransactionEnvelope, AppError> {
    let bytes = B64
        .decode(xdr.trim())
        .map_err(|_| AppError::BadRequest("signed XDR is not valid base64".into()))?;
    TransactionEnvelope::from_xdr(&bytes, Limits::none())
        .map_err(|e| AppError::BadRequest(format!("could not decode signed envelope: {e}")))
}

pub fn envelope_to_base64(envelope: &TransactionEnvelope) -> Result<String, AppError> {
    envelope
        .to_xdr_base64(Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode envelope: {e}")))
}

/// Returns the transaction body of a signed envelope, rejecting fee bumps.
pub fn envelope_transaction(envelope: &TransactionEnvelope) -> Result<&Transaction, AppError> {
    match envelope {
        TransactionEnvelope::Tx(TransactionV1Envelope { tx, .. }) => Ok(tx),
        _ => Err(AppError::BadRequest(
            "only standard (non-fee-bump) transaction envelopes are supported".into(),
        )),
    }
}

fn signature_payload(tx: &Transaction, network_passphrase: &str) -> TransactionSignaturePayload {
    TransactionSignaturePayload {
        network_id: Hash(Sha256::digest(network_passphrase.as_bytes()).into()),
        tagged_transaction: TransactionSignaturePayloadTaggedTransaction::Tx(tx.clone()),
    }
}

/// Stellar transaction hash: SHA-256 over the signature payload, hex encoded.
pub fn transaction_hash_hex(
    tx: &Transaction,
    network_passphrase: &str,
) -> Result<String, AppError> {
    let payload = signature_payload(tx, network_passphrase);
    let bytes = payload
        .to_xdr(Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode signature payload: {e}")))?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

/// Verifies that the envelope carries a valid Ed25519 signature by `actor`.
///
/// Returns the transaction hash on success. The signature hint is matched
/// first (wallets use the last four bytes of the public key), then the
/// signature is verified against the Stellar network-bound payload.
pub fn verify_actor_signature(
    envelope: &TransactionEnvelope,
    actor: &str,
    network_passphrase: &str,
) -> Result<String, AppError> {
    let (tx, signatures) = match envelope {
        TransactionEnvelope::Tx(TransactionV1Envelope { tx, signatures }) => (tx, signatures),
        _ => {
            return Err(AppError::BadRequest(
                "only standard (non-fee-bump) transaction envelopes are supported".into(),
            ));
        }
    };
    let public_key = account_hash(actor)?;
    let hint = SignatureHint([
        public_key.0[28],
        public_key.0[29],
        public_key.0[30],
        public_key.0[31],
    ]);
    let payload = signature_payload(tx, network_passphrase);
    let payload_bytes = payload
        .to_xdr(Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode signature payload: {e}")))?;
    let digest = Sha256::digest(&payload_bytes);
    let verifying_key = ed25519_dalek::VerifyingKey::from_bytes(&public_key.0)
        .map_err(|_| AppError::BadRequest("actor public key is invalid".into()))?;

    let mut saw_hint = false;
    for DecoratedSignature { hint: h, signature } in signatures.iter() {
        if *h != hint {
            continue;
        }
        saw_hint = true;
        let Ok(sig) = ed25519_dalek::Signature::from_slice(signature.as_ref()) else {
            continue;
        };
        if verifying_key.verify_strict(&digest, &sig).is_ok() {
            return transaction_hash_hex(tx, network_passphrase);
        }
    }
    Err(AppError::Forbidden(if saw_hint {
        "the transaction signature does not match the signed-in wallet".into()
    } else {
        "the transaction is not signed by the signed-in wallet".into()
    }))
}

// ---------------------------------------------------------------------------
// Simulation result assembly
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SimulationResult {
    pub transaction_data_xdr: String,
    pub min_resource_fee: i64,
    /// Base64 `SorobanAuthorizationEntry` values.
    pub auth: Vec<String>,
}

/// Applies a simulation result to the unsigned transaction:
/// * sets `SorobanTransactionData` (footprint, resources, resource fee);
/// * sets the total fee (resource fee + inclusion fee);
/// * replaces address credentials for the transaction source with
///   `SourceAccount`, which is what makes implicit authorization work.
pub fn apply_simulation(
    tx: &mut Transaction,
    simulation: &SimulationResult,
    source: &str,
    inclusion_fee: u32,
) -> Result<(), AppError> {
    let data_bytes = B64
        .decode(&simulation.transaction_data_xdr)
        .map_err(|_| AppError::Internal("simulation returned invalid transactionData".into()))?;
    let data = SorobanTransactionData::from_xdr(&data_bytes, Limits::none())
        .map_err(|e| AppError::Internal(format!("could not decode transactionData: {e}")))?;

    let resource_fee = u32::try_from(simulation.min_resource_fee)
        .map_err(|_| AppError::Internal("simulation resource fee does not fit u32".into()))?;
    tx.fee = resource_fee
        .checked_add(inclusion_fee)
        .ok_or_else(|| AppError::Internal("transaction fee overflow".into()))?;
    tx.ext = TransactionExt::V1(data);

    let source_addr = address_scval(source)?;
    let mut entries: Vec<SorobanAuthorizationEntry> = Vec::with_capacity(simulation.auth.len());
    for raw in &simulation.auth {
        let bytes = B64
            .decode(raw)
            .map_err(|_| AppError::Internal("simulation returned invalid auth entry".into()))?;
        let mut entry = SorobanAuthorizationEntry::from_xdr(&bytes, Limits::none())
            .map_err(|e| AppError::Internal(format!("could not decode auth entry: {e}")))?;
        match &entry.credentials {
            SorobanCredentials::Address(creds) | SorobanCredentials::AddressV2(creds) => {
                if creds.address != source_addr {
                    return Err(AppError::BadRequest(format!(
                        "this action needs an additional signature from {} which this flow does not support; sign in as that account",
                        scaddress_to_string(&creds.address)?
                    )));
                }
                entry.credentials = SorobanCredentials::SourceAccount;
            }
            SorobanCredentials::SourceAccount => {}
            _ => {
                return Err(AppError::BadRequest(
                    "unsupported Soroban authorization credential type".into(),
                ));
            }
        }
        entries.push(entry);
    }
    let entries: VecM<SorobanAuthorizationEntry> = entries
        .try_into()
        .map_err(|_| AppError::Internal("too many auth entries".into()))?;

    let mut operations: Vec<Operation> = tx.operations.iter().cloned().collect();
    let op = operations
        .first_mut()
        .ok_or_else(|| AppError::Internal("prepared transaction has no operation".into()))?;
    match &mut op.body {
        OperationBody::InvokeHostFunction(invoke) => invoke.auth = entries,
        _ => {
            return Err(AppError::Internal(
                "prepared transaction is not an invocation".into(),
            ));
        }
    }
    tx.operations = operations
        .try_into()
        .map_err(|_| AppError::Internal("operation list overflow".into()))?;
    Ok(())
}

fn scaddress_to_string(address: &ScAddress) -> Result<String, AppError> {
    match address {
        ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(bytes)))) => Ok(
            stellar_strkey::Strkey::PublicKeyEd25519(stellar_strkey::ed25519::PublicKey(*bytes))
                .to_string()
                .as_str()
                .to_owned(),
        ),
        ScAddress::Contract(ContractId(Hash(bytes))) => Ok(stellar_strkey::Strkey::Contract(
            stellar_strkey::Contract(*bytes),
        )
        .to_string()
        .as_str()
        .to_owned()),
        _ => Err(AppError::Internal(
            "unsupported Stellar address type".into(),
        )),
    }
}

/// Decodes the symbol the contract stores for a status (e.g. "Shipped").
pub fn status_symbol(status: &OnChainStatus) -> &'static str {
    match status {
        OnChainStatus::Created => "Created",
        OnChainStatus::Accepted => "Accepted",
        OnChainStatus::Funded => "Funded",
        OnChainStatus::Shipped => "Shipped",
        OnChainStatus::Completed => "Completed",
        OnChainStatus::Cancelled => "Cancelled",
        OnChainStatus::Disputed => "Disputed",
        OnChainStatus::Refunded => "Refunded",
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use stellar_strkey::Strkey;
    use stellar_xdr::Signature;

    const PASSPHRASE: &str = "Test SDF Network ; September 2015";
    const CONTRACT: &str = "CC2VEPUDIWAF76O3WLPBOF2KT5B5WM2KGY6B66KFGYMBS5N4HDHHQDNE";

    fn address(seed: u8) -> String {
        Strkey::PublicKeyEd25519(stellar_strkey::ed25519::PublicKey([seed; 32]))
            .to_string()
            .as_str()
            .to_owned()
    }

    #[test]
    fn builds_invoke_transaction() {
        let tx = build_transaction(
            &address(1),
            42,
            100,
            PASSPHRASE,
            CONTRACT,
            "accept_trade",
            vec![ScVal::U64(7)],
        )
        .unwrap();
        assert_eq!(tx.seq_num.0, 42);
        assert_eq!(tx.fee, 100);
        let OperationBody::InvokeHostFunction(invoke) = &tx.operations[0].body else {
            panic!("wrong operation");
        };
        let HostFunction::InvokeContract(args) = &invoke.host_function else {
            panic!("wrong host function");
        };
        assert_eq!(
            <ScSymbol as AsRef<[u8]>>::as_ref(&args.function_name),
            b"accept_trade"
        );
        assert_eq!(args.args[0], ScVal::U64(7));
        assert!(matches!(tx.ext, TransactionExt::V0));
    }

    #[test]
    fn hash_is_stable_and_verifiable() {
        let tx = build_transaction(
            &address(1),
            1,
            100,
            PASSPHRASE,
            CONTRACT,
            "accept_trade",
            vec![ScVal::U64(1)],
        )
        .unwrap();
        let hash_a = transaction_hash_hex(&tx, PASSPHRASE).unwrap();
        let hash_b = transaction_hash_hex(&tx, PASSPHRASE).unwrap();
        assert_eq!(hash_a, hash_b);
        assert_eq!(hash_a.len(), 64);

        let other = build_transaction(
            &address(1),
            2,
            100,
            PASSPHRASE,
            CONTRACT,
            "accept_trade",
            vec![ScVal::U64(1)],
        )
        .unwrap();
        assert_ne!(hash_a, transaction_hash_hex(&other, PASSPHRASE).unwrap());
    }

    #[test]
    fn verifies_only_the_actors_signature() {
        let signing_key = SigningKey::from_bytes(&[7; 32]);
        let actor = Strkey::PublicKeyEd25519(stellar_strkey::ed25519::PublicKey(
            signing_key.verifying_key().to_bytes(),
        ))
        .to_string()
        .as_str()
        .to_owned();
        let tx = build_transaction(
            &actor,
            1,
            100,
            PASSPHRASE,
            CONTRACT,
            "accept_trade",
            vec![ScVal::U64(1)],
        )
        .unwrap();
        let payload = signature_payload(&tx, PASSPHRASE)
            .to_xdr(Limits::none())
            .unwrap();
        let digest = Sha256::digest(&payload);
        let signature = signing_key.sign(&digest);
        let public = signing_key.verifying_key().to_bytes();
        let envelope = TransactionEnvelope::Tx(TransactionV1Envelope {
            tx: tx.clone(),
            signatures: vec![DecoratedSignature {
                hint: SignatureHint([public[28], public[29], public[30], public[31]]),
                signature: Signature(signature.to_bytes().to_vec().try_into().unwrap()),
            }]
            .try_into()
            .unwrap(),
        });

        let hash = verify_actor_signature(&envelope, &actor, PASSPHRASE).unwrap();
        assert_eq!(hash, transaction_hash_hex(&tx, PASSPHRASE).unwrap());

        // A different account must not be treated as the signer.
        let err = verify_actor_signature(&envelope, &address(9), PASSPHRASE).unwrap_err();
        assert!(matches!(err, AppError::Forbidden(_)));
    }

    #[test]
    fn rejects_a_tampered_transaction_body() {
        let signing_key = SigningKey::from_bytes(&[7; 32]);
        let actor = Strkey::PublicKeyEd25519(stellar_strkey::ed25519::PublicKey(
            signing_key.verifying_key().to_bytes(),
        ))
        .to_string()
        .as_str()
        .to_owned();
        let tx = build_transaction(
            &actor,
            1,
            100,
            PASSPHRASE,
            CONTRACT,
            "accept_trade",
            vec![ScVal::U64(1)],
        )
        .unwrap();
        let digest = Sha256::digest(
            signature_payload(&tx, PASSPHRASE)
                .to_xdr(Limits::none())
                .unwrap(),
        );
        let signature = signing_key.sign(&digest);
        let public = signing_key.verifying_key().to_bytes();

        // Same signature, different transaction body (fee changed): the
        // network-bound hash no longer matches, so verification must fail.
        let mut tampered = tx.clone();
        tampered.fee += 1;
        let envelope = TransactionEnvelope::Tx(TransactionV1Envelope {
            tx: tampered,
            signatures: vec![DecoratedSignature {
                hint: SignatureHint([public[28], public[29], public[30], public[31]]),
                signature: Signature(signature.to_bytes().to_vec().try_into().unwrap()),
            }]
            .try_into()
            .unwrap(),
        });

        let err = verify_actor_signature(&envelope, &actor, PASSPHRASE).unwrap_err();
        assert!(matches!(err, AppError::Forbidden(_)));
    }

    #[test]
    fn rejects_unsigned_envelope() {
        let tx = build_transaction(
            &address(1),
            1,
            100,
            PASSPHRASE,
            CONTRACT,
            "accept_trade",
            vec![ScVal::U64(1)],
        )
        .unwrap();
        let envelope = TransactionEnvelope::Tx(TransactionV1Envelope {
            tx,
            signatures: VecM::default(),
        });
        assert!(verify_actor_signature(&envelope, &address(1), PASSPHRASE).is_err());
    }

    #[test]
    fn i128_encoding_round_trips() {
        for value in [0i128, 1, 15_000_000_000, i64::MAX as i128, i128::MAX] {
            let ScVal::I128(parts) = i128_scval(value) else {
                panic!("wrong ScVal");
            };
            let decoded = (parts.hi as i128) * (1i128 << 64) + (parts.lo as i128);
            assert_eq!(decoded, value);
        }
    }
}
