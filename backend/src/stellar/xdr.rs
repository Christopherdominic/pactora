//! XDR encoding/decoding for the escrow contract's storage layout.
//!
//! The contract stores each trade under `DataKey::Trade(u64)` as a persistent
//! contract-data ledger entry. The value is the `Trade` struct encoded as an
//! `ScVal::Map`. This module encodes ledger keys and decodes trade values.

use base64::Engine as _;
use stellar_xdr::{
    AccountId, ContractDataDurability, ContractId, Hash, Int128Parts, LedgerEntryData, LedgerKey,
    LedgerKeyAccount, LedgerKeyContractData, Limits, PublicKey, ReadXdr, ScAddress, ScMap,
    ScMapEntry, ScSymbol, ScVal, ScVec, StringM, Uint256, WriteXdr,
};

use super::{OnChainStatus, OnChainTrade};
use crate::errors::AppError;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Build an `ScVal::Symbol` from a string literal that is known to be ≤ 32 bytes.
fn symbol(s: &str) -> ScVal {
    let bytes: Vec<u8> = s.as_bytes().to_vec();
    let sm: StringM<32> = bytes
        .try_into()
        .unwrap_or_else(|_| panic!("'{s}' exceeds ScSymbol 32-byte limit"));
    ScVal::Symbol(ScSymbol(sm))
}

/// Extract the UTF-8 string from an `ScSymbol`.
fn symbol_str(sym: &ScSymbol) -> String {
    String::from_utf8_lossy(sym.as_ref()).into_owned()
}

// ---------------------------------------------------------------------------
// Key encoding: DataKey::Trade(u64)
// ---------------------------------------------------------------------------

/// Encodes `DataKey::Trade(id)` as an `ScVal`.
///
/// Soroban `#[contracttype]` tuple variants serialize as a two-element vector:
/// `[ScSymbol("<VariantName>"), <WrappedValue>]`.
pub fn encode_trade_key(trade_id: u64) -> ScVal {
    let v: Vec<ScVal> = vec![symbol("Trade"), ScVal::U64(trade_id)];
    ScVal::Vec(Some(ScVec(v.try_into().expect("2 elements fits ScVec"))))
}

/// Encodes a full `LedgerKey::ContractData` as base64 XDR, suitable for
/// passing to the `getLedgerEntries` Soroban RPC method.
pub fn encode_ledger_key(contract_id: &str, trade_id: u64) -> Result<String, AppError> {
    let hash = strkey_to_hash(contract_id)?;
    let key = LedgerKey::ContractData(LedgerKeyContractData {
        contract: ScAddress::Contract(ContractId(hash)),
        key: encode_trade_key(trade_id),
        durability: ContractDataDurability::Persistent,
    });
    key.to_xdr_base64(Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode ledger key: {e}")))
}

/// Encodes a `LedgerKey::Account` for a G... address as base64 XDR.
pub fn encode_account_ledger_key(address: &str) -> Result<String, AppError> {
    let key = match stellar_strkey::Strkey::from_string(address) {
        Ok(stellar_strkey::Strkey::PublicKeyEd25519(key)) => key,
        _ => {
            return Err(AppError::BadRequest(format!(
                "'{address}' is not a valid Stellar account (G...)"
            )));
        }
    };
    let ledger_key = LedgerKey::Account(LedgerKeyAccount {
        account_id: AccountId(PublicKey::PublicKeyTypeEd25519(Uint256(key.0))),
    });
    ledger_key
        .to_xdr_base64(Limits::none())
        .map_err(|e| AppError::Internal(format!("could not encode account ledger key: {e}")))
}

/// Decodes the sequence number from a `getLedgerEntries` account entry.
pub fn decode_account_sequence(entry_xdr: &str) -> Result<i64, AppError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(entry_xdr)
        .map_err(|e| AppError::Internal(format!("account entry base64 decode failed: {e}")))?;
    let entry = LedgerEntryData::from_xdr(&bytes, Limits::none())
        .map_err(|e| AppError::Internal(format!("account entry XDR decode failed: {e}")))?;
    match entry {
        LedgerEntryData::Account(account) => Ok(account.seq_num.0),
        _ => Err(AppError::BadRequest(
            "the supplied address does not exist on this network".into(),
        )),
    }
}

/// Parses a `C...` strkey into an XDR `Hash`.
pub fn strkey_to_hash(contract_id: &str) -> Result<Hash, AppError> {
    use std::str::FromStr as _;
    let sc = stellar_strkey::Contract::from_str(contract_id).map_err(|_| {
        AppError::BadRequest(format!(
            "'{contract_id}' is not a valid contract address (C...)"
        ))
    })?;
    Ok(Hash(sc.0))
}

// ---------------------------------------------------------------------------
// Value decoding: Trade struct
// ---------------------------------------------------------------------------

fn get_map(val: &ScVal) -> Result<&ScMap, AppError> {
    match val {
        ScVal::Map(Some(m)) => Ok(m),
        other => Err(AppError::Internal(format!(
            "expected ScVal::Map for trade entry, got {}",
            other.name()
        ))),
    }
}

fn get_field<'a>(m: &'a ScMap, key: &str) -> Result<&'a ScVal, AppError> {
    for ScMapEntry { key: k, val: v } in m.0.iter() {
        if let ScVal::Symbol(s) = k {
            if symbol_str(s) == key {
                return Ok(v);
            }
        }
    }
    Err(AppError::Internal(format!(
        "trade map missing expected field '{key}'"
    )))
}

/// Contract enums are encoded as `Vec([Symbol(variant)])`; accept a bare
/// symbol too for forward/backward compatibility.
fn decode_status_value(val: &ScVal) -> Result<OnChainStatus, AppError> {
    let name = match val {
        ScVal::Symbol(s) => symbol_str(s),
        ScVal::Vec(Some(v)) => match v.0.first() {
            Some(ScVal::Symbol(s)) => symbol_str(s),
            other => {
                return Err(AppError::Internal(format!(
                    "trade.status vector: unexpected {:?}",
                    other
                )));
            }
        },
        other => {
            return Err(AppError::Internal(format!(
                "trade.status: expected enum Vec or Symbol, got {}",
                other.name()
            )));
        }
    };
    OnChainStatus::from_symbol(&name)
        .ok_or_else(|| AppError::Internal(format!("unknown contract status: '{name}'")))
}

fn decode_address(val: &ScVal) -> Result<String, AppError> {
    match val {
        ScVal::Address(ScAddress::Account(AccountId(PublicKey::PublicKeyTypeEd25519(
            Uint256(bytes),
        )))) => Ok(
            stellar_strkey::Strkey::PublicKeyEd25519(stellar_strkey::ed25519::PublicKey(*bytes))
                .to_string()
                .as_str()
                .to_owned(),
        ),
        ScVal::Address(ScAddress::Contract(ContractId(Hash(bytes)))) => Ok(
            stellar_strkey::Strkey::Contract(stellar_strkey::Contract(*bytes))
                .to_string()
                .as_str()
                .to_owned(),
        ),
        other => Err(AppError::Internal(format!(
            "expected ScVal::Address, got {}",
            other.name()
        ))),
    }
}

/// Decodes an i128 from an `Int128Parts { hi: i64, lo: u64 }`.
fn decode_i128(parts: &Int128Parts) -> i128 {
    // The XDR encoding is big-endian sign-extended: hi is the signed upper 64
    // bits, lo is the unsigned lower 64 bits.
    (parts.hi as i128) * (1i128 << 64) + (parts.lo as i128)
}

/// Decodes a `getLedgerEntries` base64 `LedgerEntry` XDR into an `OnChainTrade`.
/// Returns `Ok(None)` if the entry is not `ContractData`.
pub fn decode_trade_from_ledger_entry(
    entry_xdr: &str,
    trade_id: u64,
) -> Result<Option<OnChainTrade>, AppError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(entry_xdr)
        .map_err(|e| AppError::Internal(format!("ledger entry base64 decode failed: {e}")))?;
    let entry = LedgerEntryData::from_xdr(&bytes, Limits::none())
        .map_err(|e| AppError::Internal(format!("ledger entry XDR decode failed: {e}")))?;
    let val = match entry {
        LedgerEntryData::ContractData(cd) => cd.val,
        _ => return Ok(None),
    };
    decode_trade_from_scval(&val, trade_id).map(Some)
}

/// Decodes the contract's `Trade` struct (stored as `ScVal::Map`) into an
/// `OnChainTrade`. Fails with `AppError::Internal` if any field is absent or
/// has the wrong type, or if the decoded id does not match `trade_id`.
pub fn decode_trade_from_scval(val: &ScVal, trade_id: u64) -> Result<OnChainTrade, AppError> {
    let m = get_map(val)?;

    let id = match get_field(m, "id")? {
        ScVal::U64(v) => *v,
        other => {
            return Err(AppError::Internal(format!(
                "trade.id: expected U64, got {}",
                other.name()
            )));
        }
    };
    if id != trade_id {
        return Err(AppError::Internal(format!(
            "trade id mismatch: expected {trade_id}, decoded {id}"
        )));
    }

    let status = decode_status_value(get_field(m, "status")?)?;

    let amount_stroops = match get_field(m, "amount")? {
        ScVal::I128(parts) => decode_i128(parts),
        other => {
            return Err(AppError::Internal(format!(
                "trade.amount: expected I128, got {}",
                other.name()
            )));
        }
    };

    let delivery_deadline = match get_field(m, "delivery_deadline")? {
        ScVal::U64(v) => *v,
        other => {
            return Err(AppError::Internal(format!(
                "trade.delivery_deadline: expected U64, got {}",
                other.name()
            )));
        }
    };

    let delivery_confirmed = matches!(get_field(m, "delivery_confirmed")?, ScVal::Bool(true));

    Ok(OnChainTrade {
        on_chain_id: id,
        buyer: decode_address(get_field(m, "buyer")?)?,
        seller: decode_address(get_field(m, "seller")?)?,
        arbiter: decode_address(get_field(m, "arbiter")?)?,
        token: decode_address(get_field(m, "token")?)?,
        amount_stroops,
        status,
        delivery_deadline,
        delivery_confirmed,
    })
}

// ---------------------------------------------------------------------------
// Contract event decoding
// ---------------------------------------------------------------------------

fn decode_scval_base64(raw: &str) -> Result<ScVal, AppError> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw)
        .map_err(|e| AppError::Internal(format!("event ScVal base64 decode failed: {e}")))?;
    ScVal::from_xdr(&bytes, Limits::none())
        .map_err(|e| AppError::Internal(format!("event ScVal XDR decode failed: {e}")))
}

/// Decodes a `StatusChanged` contract event.
///
/// Topics: `[Symbol("status_changed"), U64(trade_id)]`
/// Value:  `Map { "status": Vec([Symbol(status)]) }`
///
/// Returns `None` for any other event (including token transfer events emitted
/// by the SAC during funding/release), which the indexer records but does not
/// interpret.
pub fn decode_status_event(
    topics: &[String],
    value: &str,
) -> Result<Option<(u64, String)>, AppError> {
    if topics.len() < 2 {
        return Ok(None);
    }
    let topic0 = decode_scval_base64(&topics[0])?;
    let is_status_changed = matches!(
        &topic0,
        ScVal::Symbol(s) if symbol_str(s) == "status_changed"
    );
    if !is_status_changed {
        return Ok(None);
    }
    let trade_id = match decode_scval_base64(&topics[1])? {
        ScVal::U64(id) => id,
        other => {
            return Err(AppError::Internal(format!(
                "status_changed trade id: expected U64, got {}",
                other.name()
            )));
        }
    };
    let value = decode_scval_base64(value)?;
    let map = get_map(&value)?;
    let status_val = get_field(map, "status")?;
    let status = match status_val {
        ScVal::Vec(Some(v)) => match v.0.first() {
            Some(ScVal::Symbol(s)) => symbol_str(s),
            other => {
                return Err(AppError::Internal(format!(
                    "status_changed status vector: unexpected {:?}",
                    other
                )));
            }
        },
        ScVal::Symbol(s) => symbol_str(s),
        other => {
            return Err(AppError::Internal(format!(
                "status_changed status: expected Vec or Symbol, got {}",
                other.name()
            )));
        }
    };
    Ok(Some((trade_id, status)))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn account_addr(seed: u8) -> String {
        stellar_strkey::Strkey::PublicKeyEd25519(stellar_strkey::ed25519::PublicKey([seed; 32]))
            .to_string()
            .as_str()
            .to_owned()
    }

    fn contract_addr(seed: u8) -> (String, [u8; 32]) {
        let bytes = [seed; 32];
        (
            stellar_strkey::Strkey::Contract(stellar_strkey::Contract(bytes))
                .to_string()
                .as_str()
                .to_owned(),
            bytes,
        )
    }

    fn trade_scval() -> ScVal {
        let (_, seller_hash) = contract_addr(2);
        let (_, token_hash) = contract_addr(9);
        let mut e: Vec<ScMapEntry> = Vec::new();
        let mut p = |k: ScVal, v: ScVal| e.push(ScMapEntry { key: k, val: v });
        p(symbol("id"), ScVal::U64(7));
        p(
            symbol("buyer"),
            ScVal::Address(ScAddress::Account(AccountId(
                PublicKey::PublicKeyTypeEd25519(Uint256([1u8; 32])),
            ))),
        );
        p(
            symbol("seller"),
            ScVal::Address(ScAddress::Contract(ContractId(Hash(seller_hash)))),
        );
        p(
            symbol("arbiter"),
            ScVal::Address(ScAddress::Account(AccountId(
                PublicKey::PublicKeyTypeEd25519(Uint256([3u8; 32])),
            ))),
        );
        p(
            symbol("token"),
            ScVal::Address(ScAddress::Contract(ContractId(Hash(token_hash)))),
        );
        p(
            symbol("amount"),
            ScVal::I128(Int128Parts {
                hi: 0,
                lo: 15_000_000_000,
            }),
        );
        p(
            symbol("status"),
            ScVal::Vec(Some(ScVec(vec![symbol("Funded")].try_into().unwrap()))),
        );
        p(symbol("delivery_deadline"), ScVal::U64(1_800_000_000));
        p(symbol("delivery_confirmed"), ScVal::Bool(false));
        ScVal::Map(Some(ScMap(e.try_into().unwrap())))
    }

    #[test]
    fn decodes_trade_scval() {
        let trade = decode_trade_from_scval(&trade_scval(), 7).unwrap();
        assert_eq!(trade.on_chain_id, 7);
        assert_eq!(trade.buyer, account_addr(1));
        assert_eq!(trade.seller, contract_addr(2).0);
        assert_eq!(trade.arbiter, account_addr(3));
        assert_eq!(trade.token, contract_addr(9).0);
        assert_eq!(trade.status, OnChainStatus::Funded);
        assert_eq!(trade.amount_stroops, 15_000_000_000);
        assert!(!trade.delivery_confirmed);
        assert_eq!(trade.delivery_deadline, 1_800_000_000);
    }

    #[test]
    fn wrong_id_rejected() {
        assert!(decode_trade_from_scval(&trade_scval(), 99).is_err());
    }

    #[test]
    fn encode_trade_key_shape() {
        let key = encode_trade_key(42);
        let ScVal::Vec(Some(v)) = &key else {
            panic!("expected ScVal::Vec");
        };
        assert_eq!(v.0.len(), 2);
        assert!(matches!(&v.0[0], ScVal::Symbol(s) if symbol_str(s) == "Trade"));
        assert!(matches!(v.0[1], ScVal::U64(42)));
    }

    #[test]
    fn ledger_key_round_trips() {
        let (cid, _) = contract_addr(5);
        let b64 = encode_ledger_key(&cid, 3).unwrap();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(&b64)
            .unwrap();
        let key = LedgerKey::from_xdr(&bytes, Limits::none()).unwrap();
        assert!(matches!(
            key,
            LedgerKey::ContractData(cd) if matches!(cd.durability, ContractDataDurability::Persistent)
        ));
    }

    #[test]
    fn decode_i128_handles_negative_hi() {
        let parts = Int128Parts { hi: -1, lo: 0 };
        assert_eq!(decode_i128(&parts), -1i128 << 64);
    }

    #[test]
    fn decode_i128_positive() {
        let parts = Int128Parts {
            hi: 0,
            lo: 15_000_000_000,
        };
        assert_eq!(decode_i128(&parts), 15_000_000_000);
    }
}
