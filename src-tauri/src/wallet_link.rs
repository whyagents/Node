//! The record that names the Ethereum address one computer's earnings go to.
//!
//! The computer signs it with its own network key, so nobody else can name an
//! address for it. No Ethereum key is involved. Shared with the record keeper.

use libp2p::identity::Keypair;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tiny_keccak::{Hasher, Keccak};

use crate::atp::{agent_id, public_key_of, sign_canonical, verify_canonical};

const PROFILE: &str = "why.wallet-link/1";
const NETWORK: &str = "why-mainnet-v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WalletLink {
    pub profile: String,
    pub network: String,
    pub computer: String,
    pub address: String,
    pub signature: String,
}

impl WalletLink {
    pub fn sign(key: &Keypair, address: &str) -> Result<Self, String> {
        let mut link = Self {
            profile: PROFILE.to_string(),
            network: NETWORK.to_string(),
            computer: agent_id(&key.public()),
            address: checked_address(address)?,
            signature: String::new(),
        };
        link.signature = sign_canonical(key, &link.signed_part())?;
        Ok(link)
    }

    pub fn verify(&self) -> Result<(), String> {
        if self.profile != PROFILE || self.network != NETWORK {
            return Err("this is another kind of record".to_string());
        }
        if checked_address(&self.address)? != self.address {
            return Err("the address is not written with its checksum".to_string());
        }
        let key = public_key_of(&self.computer)?;
        verify_canonical(&key, &self.signed_part(), &self.signature)
    }

    fn signed_part(&self) -> serde_json::Value {
        json!({
            "profile": self.profile, "network": self.network,
            "computer": self.computer, "address": self.address,
        })
    }
}

/// The address with its checksum (EIP-55): the capitals say whether it was
/// copied right, so an address with wrong ones is refused. One without any
/// cannot be checked, and is refused too.
pub fn checked_address(text: &str) -> Result<String, String> {
    let text = text.trim();
    let letters = text
        .strip_prefix("0x")
        .filter(|hex| hex.len() == 40 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("An Ethereum address is 0x and 40 letters and digits.")?;
    if letters.bytes().all(|b| b == b'0') {
        return Err("This address belongs to nobody.".to_string());
    }
    let small = letters.to_ascii_lowercase();
    let mut hash = [0u8; 32];
    let mut keccak = Keccak::v256();
    keccak.update(small.as_bytes());
    keccak.finalize(&mut hash);
    let right: String = small
        .char_indices()
        .map(|(i, c)| {
            let half = if i % 2 == 0 {
                hash[i / 2] >> 4
            } else {
                hash[i / 2] & 15
            };
            if half >= 8 {
                c.to_ascii_uppercase()
            } else {
                c
            }
        })
        .collect();
    if right != letters {
        return Err(
            "This address has a mistake in it. Copy it from your wallet again.".to_string(),
        );
    }
    Ok(format!("0x{right}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed";

    #[test]
    fn only_an_address_with_its_checksum_is_taken() {
        for good in [
            GOOD,
            "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
            "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
            "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
        ] {
            assert_eq!(checked_address(&format!(" {good}\n")).unwrap(), good);
        }
        for bad in [
            &GOOD.to_lowercase(),
            &GOOD.replace("0x", "0X"),
            &GOOD.replace("aAeb", "Aaeb"),
            &GOOD.replace("5a", "6a"),
            &GOOD[2..],
            &GOOD[..41],
            &format!("{GOOD}0"),
            &GOOD.replace("5a", "é"),
            &format!("0x{}", "0".repeat(40)),
            "",
        ] {
            assert!(checked_address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_record_holds_only_as_its_computer_signed_it() {
        let key = Keypair::generate_ed25519();
        let good = WalletLink::sign(&key, GOOD).unwrap();
        good.verify().unwrap();
        let other = agent_id(&Keypair::generate_ed25519().public());
        let changes: [fn(&mut WalletLink, &str); 6] = [
            |link, _| link.profile = "why.other/1".into(),
            |link, _| link.network = "why-other".into(),
            |link, other| link.computer = other.into(),
            |link, _| link.address = "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359".into(),
            |link, _| link.address = link.address.to_lowercase(),
            |link, _| link.signature = "AAAA".into(),
        ];
        for change in changes {
            let mut link = good.clone();
            change(&mut link, &other);
            assert!(link.verify().is_err(), "{link:?}");
        }
    }
}
