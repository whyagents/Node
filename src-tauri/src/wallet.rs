//! The wallet address this computer names for its earnings.
//!
//! Prepared, and switched off: nothing is shown, stored or sent until `OPEN` is
//! true. The app only ever holds the address. It has no wallet and no Ethereum
//! key, and never sends a transaction.

use libp2p::identity::Keypair;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
    sync::Mutex,
};

use crate::{store::data_dir, wallet_link::WalletLink};

/// Turned on in the release that comes with token payouts. See payout/README.md.
pub const OPEN: bool = false;
const FILE: &str = "wallet.json";
/// The person and the record keeper's answer may both want to write.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Wallet {
    /// Every address this computer named, the newest last.
    links: Vec<WalletLink>,
    /// The address the record keeper holds for this computer. It stays.
    on_record: Option<String>,
    /// Why the record keeper did not take the address yet.
    refused: Option<String>,
}

/// What the app shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletView {
    pub address: Option<String>,
    pub on_record: bool,
    pub refused: Option<String>,
}

impl Wallet {
    fn load(folder: &Path, computer: &str) -> Result<Self, String> {
        let wallet: Self = match fs::read(folder.join(FILE)) {
            // A damaged file must not lock the person out. The address is asked for
            // again, and what is on record comes back with the keeper's next answer.
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                tracing::warn!("the saved wallet address is not readable: {error}");
                Self::default()
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => Self::default(),
            Err(error) => return Err(error.to_string()),
        };
        // A copied folder with another key: that computer has named nothing yet.
        let ours = |link: &WalletLink| link.computer == computer && link.verify().is_ok();
        Ok(if wallet.links.iter().all(ours) {
            wallet
        } else {
            Self::default()
        })
    }

    /// Written beside the old file and then put in its place, so that a power cut
    /// never leaves half a file.
    fn store(&self, folder: &Path) -> Result<(), String> {
        let fresh = folder.join("wallet.json.new");
        let text = serde_json::to_vec_pretty(self).map_err(|error| error.to_string())?;
        fs::File::create(&fresh)
            .and_then(|mut file| file.write_all(&text).and_then(|()| file.sync_all()))
            .and_then(|()| fs::rename(&fresh, folder.join(FILE)))
            .map_err(|error| error.to_string())
    }

    fn name(&mut self, key: &Keypair, address: &str) -> Result<(), String> {
        let link = WalletLink::sign(key, address)?;
        if let Some(address) = &self.on_record {
            return if *address == link.address {
                Ok(())
            } else {
                Err("This computer's address is on the official record and stays.".to_string())
            };
        }
        self.links.retain(|earlier| earlier.address != link.address);
        self.links.push(link);
        self.refused = None;
        Ok(())
    }

    /// The one to send: what is on record, else the newest.
    fn link(&self) -> Option<&WalletLink> {
        let on_record = |link: &&WalletLink| self.on_record.as_ref() == Some(&link.address);
        self.links
            .iter()
            .find(on_record)
            .or_else(|| self.links.last())
    }

    fn view(&self) -> WalletView {
        let named = self.links.last().map(|link| &link.address);
        WalletView {
            address: self.on_record.as_ref().or(named).cloned(),
            on_record: self.on_record.is_some(),
            refused: self.refused.clone(),
        }
    }
}

/// `None` while token payouts are switched off.
pub fn view(computer: &str) -> Result<Option<WalletView>, String> {
    if !OPEN {
        return Ok(None);
    }
    Wallet::load(&data_dir()?, computer).map(|wallet| Some(wallet.view()))
}

pub fn name(key: &Keypair, address: &str) -> Result<WalletView, String> {
    if !OPEN {
        return Err("Token payouts are not switched on.".to_string());
    }
    let folder = data_dir()?;
    let _turn = ONE_AT_A_TIME.lock().map_err(|error| error.to_string())?;
    let mut wallet = Wallet::load(&folder, &crate::atp::agent_id(&key.public()))?;
    wallet.name(key, address)?;
    wallet.store(&folder)?;
    Ok(wallet.view())
}

/// Sent along every time, also when it is on record: a keeper that had to be
/// restored from yesterday's copy gets it back that way.
pub fn to_send(computer: &str) -> Option<WalletLink> {
    if !OPEN {
        return None;
    }
    let wallet = Wallet::load(&data_dir().ok()?, computer).ok()?;
    wallet.link().cloned()
}

/// What the record keeper said about it.
pub fn answered(computer: &str, on_record: Option<String>, refused: Option<String>) {
    if !OPEN || (on_record.is_none() && refused.is_none()) {
        return;
    }
    let (Ok(folder), Ok(_turn)) = (data_dir(), ONE_AT_A_TIME.lock()) else {
        return;
    };
    let Ok(mut wallet) = Wallet::load(&folder, computer) else {
        return;
    };
    let before = wallet.clone();
    (wallet.on_record, wallet.refused) = (on_record.or(wallet.on_record), refused);
    if wallet != before {
        if let Err(error) = wallet.store(&folder) {
            tracing::warn!("the wallet address could not be saved: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atp::agent_id;

    const FIRST: &str = "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed";
    const SECOND: &str = "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359";

    #[test]
    fn an_address_can_be_corrected_until_it_is_on_record() {
        let folder = std::env::temp_dir().join(format!("why-wallet-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).unwrap();
        let key = Keypair::generate_ed25519();
        let me = agent_id(&key.public());
        let load = || Wallet::load(&folder, &me).unwrap();

        assert_eq!(load(), Wallet::default());
        let mut wallet = load();
        assert!(wallet.name(&key, "0x123").is_err());
        wallet.name(&key, FIRST).unwrap();
        wallet.name(&key, SECOND).unwrap();
        wallet.store(&folder).unwrap();
        assert_eq!(load().link().unwrap().address, SECOND);
        assert!(!load().view().on_record);

        // The first one was faster: it is what is shown and what is sent.
        wallet.on_record = Some(FIRST.to_string());
        wallet.store(&folder).unwrap();
        assert!(load().name(&key, SECOND).is_err());
        assert!(load().name(&key, FIRST).is_ok());
        assert_eq!(load().view().address.as_deref(), Some(FIRST));
        assert_eq!(load().link().unwrap().address, FIRST);
        // One from before the file was lost: the record cannot be signed again, so
        // the newest goes along, in case the keeper has to be restored.
        wallet.on_record = Some("0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB".to_string());
        assert_eq!(wallet.link().unwrap().address, SECOND);

        // Another computer that got a copy of this file has named nothing.
        assert_eq!(
            Wallet::load(&folder, "urn:libp2p:other").unwrap(),
            Wallet::default()
        );

        // Half a file, after a power cut on a disk that does not keep its word.
        fs::write(folder.join(FILE), "{").unwrap();
        assert_eq!(load(), Wallet::default());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn nothing_happens_while_it_is_switched_off() {
        if OPEN {
            return;
        }
        let key = Keypair::generate_ed25519();
        let me = agent_id(&key.public());
        assert_eq!(view(&me), Ok(None));
        assert!(name(&key, FIRST).is_err());
        assert!(to_send(&me).is_none());
    }
}
