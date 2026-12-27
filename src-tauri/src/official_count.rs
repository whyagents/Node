//! The official WHY count, as the record keeper publishes it.
//!
//! The count comes over the open web, so where it comes from proves nothing. The
//! keeper signs it, and the key that has to match is built into the app.

use serde::Serialize;
use serde_json::Value;
use std::{sync::Mutex, time::Duration};

use crate::atp::{agent_id, public_key_from_raw_ed25519, verify_canonical};

const COUNT_URL: &str = "https://cyphes-atp-network.fly.dev/";
/// The record keeper's key, as its network identity. Changing the keeper means
/// changing this line in a release.
const KEEPER: &str = "urn:libp2p:12D3KooWQ1twwRbWsgbpBeRDzGAdiyTrhaLxzuMG4jRx1v461brS";
const NETWORK: &str = crate::store::ATP_STORE_TESTNET_ID;
/// An older statement may be genuine and still no longer true.
const MAX_AGE_MS: i64 = 24 * 60 * 60 * 1000;
const MAX_BYTES: usize = 8 * 1024 * 1024;

/// The most payments seen so far. The keeper only ever adds, so fewer means that
/// somebody is showing an old statement.
static MOST_PAID: Mutex<u64> = Mutex::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfficialCount {
    /// What this computer has on the official count.
    pub credits: u64,
    pub as_of: String,
}

pub async fn fetch(local_agent_id: &str) -> Result<OfficialCount, String> {
    let response = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|error| error.to_string())?
        .get(COUNT_URL)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|error| format!("the official count is not reachable: {error}"))?;
    let body = response.bytes().await.map_err(|error| error.to_string())?;
    if body.len() > MAX_BYTES {
        return Err("the official count is too large".to_string());
    }
    let now = crate::store::now_millis() as i64;
    let mut most_paid = MOST_PAID.lock().map_err(|error| error.to_string())?;
    let (count, paid) = read(&body, KEEPER, local_agent_id, now, *most_paid)?;
    *most_paid = paid;
    Ok(count)
}

fn read(
    body: &[u8],
    keeper: &str,
    local_agent_id: &str,
    now_ms: i64,
    most_paid: u64,
) -> Result<(OfficialCount, u64), String> {
    let mut statement: Value =
        serde_json::from_slice(body).map_err(|_| "the official count is not readable")?;
    let signature = statement
        .as_object_mut()
        .and_then(|fields| fields.remove("signature"))
        .and_then(|signature| signature.as_str().map(str::to_string))
        .ok_or("the official count is not signed")?;
    verify_canonical(&keeper_key(keeper)?, &statement, &signature)
        .map_err(|_| "the official count is not signed by the WHY record keeper")?;
    if statement["network"] != NETWORK {
        return Err("the official count is for another network".to_string());
    }
    let as_of = statement["asOf"].as_str().unwrap_or_default().to_string();
    let made = chrono::DateTime::parse_from_rfc3339(&as_of)
        .map_err(|_| "the official count has no date")?
        .timestamp_millis();
    if (now_ms - made).abs() > MAX_AGE_MS {
        return Err("the official count is out of date".to_string());
    }
    let paid = statement["jobsPaid"]
        .as_u64()
        .ok_or("the official count is not complete")?;
    if paid < most_paid {
        return Err("the official count went backwards".to_string());
    }
    let credits = statement["computers"]
        .as_array()
        .ok_or("the official count is not complete")?
        .iter()
        .find(|entry| entry["computer"] == local_agent_id)
        .and_then(|entry| entry["credits"].as_u64())
        .unwrap_or(0);
    Ok((OfficialCount { credits, as_of }, paid))
}

/// A network identity of this kind holds the public key itself.
fn keeper_key(agent: &str) -> Result<libp2p::identity::PublicKey, String> {
    let peer = agent
        .strip_prefix("urn:libp2p:")
        .and_then(|id| id.parse::<libp2p::PeerId>().ok())
        .ok_or("the record keeper's identity is not valid")?;
    let bytes = peer.to_bytes();
    let raw = bytes
        .get(bytes.len().saturating_sub(32)..)
        .unwrap_or_default();
    let key = public_key_from_raw_ed25519(raw)?;
    if agent_id(&key) != agent {
        return Err("the record keeper's identity is not valid".to_string());
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atp::sign_canonical;
    use libp2p::identity::Keypair;
    use serde_json::json;

    const NOW: i64 = 1_798_340_000_000;

    fn statement(paid: u64) -> Value {
        json!({
            "network": NETWORK, "asOf": "2026-12-27T02:53:20.000Z", "jobsPaid": paid,
            "computers": [{"computer": "urn:libp2p:me", "credits": 140}],
        })
    }

    fn signed(key: &Keypair, mut statement: Value) -> Vec<u8> {
        let signature = sign_canonical(key, &statement).unwrap();
        statement["signature"] = json!(signature);
        serde_json::to_vec(&statement).unwrap()
    }

    #[test]
    fn the_built_in_keeper_identity_is_a_key() {
        assert_eq!(agent_id(&keeper_key(KEEPER).unwrap()), KEEPER);
    }

    #[test]
    fn only_the_keepers_own_fresh_statement_counts() {
        let keeper = Keypair::generate_ed25519();
        let id = agent_id(&keeper.public());
        let read = |body: &[u8], seen| read(body, &id, "urn:libp2p:me", NOW, seen);
        let good = signed(&keeper, statement(3));
        let (count, paid) = read(&good, 3).unwrap();
        assert_eq!((count.credits, paid), (140, 3));

        // Someone else's signature, a raised number, no signature at all.
        let forged = signed(&Keypair::generate_ed25519(), statement(3));
        let raised = String::from_utf8(good.clone())
            .unwrap()
            .replace("140", "999");
        let unsigned = serde_json::to_vec(&statement(3)).unwrap();
        for bad in [forged, raised.into_bytes(), unsigned, b"<html>".to_vec()] {
            assert!(read(&bad, 0).is_err());
        }
        // Genuine but old, for another network, or with fewer payments than before.
        let mut old = statement(3);
        old["asOf"] = json!("2026-12-20T00:00:00.000Z");
        let mut other = statement(3);
        other["network"] = json!("another");
        assert!(read(&signed(&keeper, old), 0).is_err());
        assert!(read(&signed(&keeper, other), 0).is_err());
        assert!(read(&good, 4).is_err());
    }

    #[test]
    fn a_computer_that_is_not_on_the_list_has_zero() {
        let keeper = Keypair::generate_ed25519();
        let body = signed(&keeper, statement(1));
        let id = agent_id(&keeper.public());
        let (count, _) = read(&body, &id, "urn:libp2p:new", NOW, 0).unwrap();
        assert_eq!(count.credits, 0);
    }
}
