//! Stellar-specific value checks.

use stellar_strkey::Strkey;

/// Assets the starter version accepts. USDC on Testnet only; adding an asset
/// should be a deliberate decision (issuer, decimals, SAC address).
pub const SUPPORTED_ASSETS: &[&str] = &["USDC"];

/// Networks the starter version accepts. Mainnet is intentionally rejected
/// while Pactora is experimental and unaudited.
pub const SUPPORTED_NETWORKS: &[&str] = &["testnet"];

/// Returns true for a valid Stellar account address (`G...`) or contract
/// address (`C...`, e.g. a passkey smart wallet). Checksums are verified.
pub fn is_valid_participant_address(s: &str) -> bool {
    matches!(
        Strkey::from_string(s),
        Ok(Strkey::PublicKeyEd25519(_)) | Ok(Strkey::Contract(_))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::trade::tests::{account, contract};
    use stellar_strkey::{Unredacted, ed25519::PrivateKey};

    #[test]
    fn accepts_accounts_and_contracts() {
        assert!(is_valid_participant_address(&account(7)));
        assert!(is_valid_participant_address(&contract(7)));
    }

    #[test]
    fn rejects_bad_checksum_and_garbage() {
        let good = account(7);
        // Flip the last character to break the CRC16 checksum.
        let last = if good.ends_with('A') { "B" } else { "A" };
        let broken = format!("{}{}", &good[..55], last);
        assert!(!is_valid_participant_address(&broken));
        assert!(!is_valid_participant_address("not-an-address"));
        assert!(!is_valid_participant_address(""));
    }

    #[test]
    fn rejects_secret_seeds() {
        // An S... secret must never be accepted (or stored) as an identifier.
        let key = PrivateKey([9; 32]);
        let seed = Unredacted(&key).to_string().as_str().to_owned();
        assert!(seed.starts_with('S'));
        assert!(!is_valid_participant_address(&seed));
    }
}
