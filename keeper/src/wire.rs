//! Answers to the app's messages. Field names follow `src-tauri/src/p2p.rs`.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    audit_labor::{AuditWorkUnitClaim, NodeContribution, VerificationResult},
    book::{Book, Taken},
};

pub const PROTOCOL: &str = "/why/atp/1";
pub const NAMESPACE: &str = "why.mainnet.v1";
pub const NETWORK_ID: &str = "why-mainnet-v1";
const WIRE_VERSION: &str = "0.15.1";
/// Only what the keeper really does. Leaving out the checking and settlement
/// abilities tells the app not to ask for them.
const CAPABILITIES: [&str; 2] = ["audit_labor_inventory_v2", "sparse_inventory_v3"];
/// The app fills a bundle with results before checks and stops at 1.2 MB, so a
/// long wish list would bring one check per round. A short one arrives whole.
pub const ASK_PER_ROUND: usize = 16;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Inventory {
    testnet_id: String,
    capabilities: Vec<String>,
    contributions: Vec<String>,
    verifications: Vec<String>,
    needs_verifier: Vec<String>,
}
impl Default for Inventory {
    fn default() -> Self {
        Self {
            testnet_id: String::new(),
            capabilities: vec![],
            contributions: vec![],
            verifications: vec![],
            needs_verifier: vec![],
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Bundle {
    testnet_id: String,
    campaigns: Vec<Value>,
    // Read one by one: a single odd record must not cost the whole bundle.
    claims: Vec<Value>,
    contributions: Vec<Value>,
    verifications: Vec<Value>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Head {
    accepted: bool,
    testnet_id: &'static str,
    app_version: &'static str,
    capabilities: [&'static str; 2],
    reason: Option<String>,
}

fn head(refused: Option<&str>) -> Value {
    serde_json::to_value(Head {
        accepted: refused.is_none(),
        testnet_id: NETWORK_ID,
        app_version: WIRE_VERSION,
        capabilities: CAPABILITIES,
        reason: refused.map(str::to_string),
    })
    .expect("plain data")
}

fn with(mut base: Value, more: Value) -> Value {
    if let (Some(base), Value::Object(more)) = (base.as_object_mut(), more) {
        base.extend(more);
    }
    base
}

fn reply(kind: &str, payload: Value) -> Option<Value> {
    Some(json!({ "kind": kind, "payload": payload }))
}

fn read<T: serde::de::DeserializeOwned>(value: Value) -> Option<T> {
    serde_json::from_value(value).ok()
}

/// Answer one message. `None` means: close without an answer.
pub fn answer(book: &mut Book, message: Value, now_ms: i64) -> Result<Option<Value>, String> {
    let kind = message["kind"].as_str().unwrap_or("").to_string();
    let payload = match message {
        Value::Object(mut map) => map.remove("payload").unwrap_or(Value::Null),
        _ => return Ok(None),
    };
    Ok(match kind.as_str() {
        "labor_inventory" => {
            // Only a keeper that takes addresses looks for one, and it looks at it
            // raw, so that an odd one does not cost the whole message. Any other
            // keeper reads the message exactly as before.
            let named = match &payload {
                Value::Object(fields) if book.takes_wallets() => {
                    fields.get("wallet").cloned().unwrap_or(Value::Null)
                }
                _ => Value::Null,
            };
            let Some(list) = read::<Inventory>(payload) else {
                return Ok(None);
            };
            let refused = if list.testnet_id != NETWORK_ID {
                Some("different network")
            } else if !list.capabilities.iter().any(|c| c == CAPABILITIES[1]) {
                Some("app version too old")
            } else {
                None
            };
            let (mut results, mut checks) = (vec![], vec![]);
            let mut wallet = json!({});
            if refused.is_none() {
                if !named.is_null() {
                    wallet = match book.take_wallet(named, now_ms)? {
                        Ok(address) => json!({ "walletOnRecord": address }),
                        Err(reason) => json!({ "walletRefused": reason }),
                    };
                }
                let mut offered = list.contributions;
                offered.extend(list.needs_verifier);
                results = book.wanted_results(&offered, ASK_PER_ROUND)?;
                checks = book.wanted_checks(&list.verifications, ASK_PER_ROUND)?;
            }
            reply(
                "labor_inventory",
                with(
                    with(head(refused), wallet),
                    json!({
                        "missingCampaigns": [], "missingClaims": [],
                        "missingContributions": results, "missingVerifications": checks,
                    }),
                ),
            )
        }
        "labor_object_bundle" => {
            let Some(bundle) = read::<Bundle>(payload) else {
                return Ok(None);
            };
            let refused = (bundle.testnet_id != NETWORK_ID).then_some("different network");
            let (mut results, mut checks, mut skipped) = (0, 0, 0);
            if refused.is_none() {
                let claims: Vec<AuditWorkUnitClaim> =
                    bundle.claims.into_iter().filter_map(read).collect();
                let mut tally = |taken: Taken, stored: &mut usize| match taken {
                    Taken::Stored => *stored += 1,
                    Taken::Skipped(_) => skipped += 1,
                };
                for result in bundle.contributions.into_iter().filter_map(read) {
                    tally(book.take_result(&result, &claims, now_ms)?, &mut results);
                }
                for check in bundle.verifications {
                    if let Some(check) = read::<VerificationResult>(check["verification"].clone()) {
                        tally(book.take_check(&check, now_ms)?, &mut checks);
                    }
                }
            }
            reply(
                "labor_object_bundle_ack",
                with(
                    head(refused),
                    json!({
                        "campaigns": bundle.campaigns.len(), "claims": 0,
                        "contributions": results, "verifications": checks,
                        "queued": 0, "skipped": skipped,
                    }),
                ),
            )
        }
        // A check sent on its own, right after it was made.
        "verification_result" => {
            let Some(check) = read::<VerificationResult>(payload["verification"].clone()) else {
                return Ok(None);
            };
            book.take_check(&check, now_ms)?;
            reply(
                "verification_result",
                json!({
                    "accepted": true, "campaign_id": check.campaign_id,
                    "verification_id": check.verification_id, "credit_total": 0, "reason": null,
                }),
            )
        }
        // A result on its own comes without its job claim, so it cannot be
        // judged yet. The sender also lists it, and then the claim comes along.
        "contribution" => read::<NodeContribution>(payload).and_then(|result| {
            reply(
                "contribution",
                json!({
                    "accepted": true, "campaign_id": result.campaign_id,
                    "contribution_id": result.contribution_id,
                    "receipt_hash": result.receipt_hash, "reason": null,
                }),
            )
        }),
        "campaign" => reply(
            "campaign",
            json!({ "accepted": true, "campaign_id": payload["campaignId"], "reason": null }),
        ),
        "work_unit_claim" => reply(
            "work_unit_claim",
            json!({
                "accepted": true, "campaign_id": payload["campaignId"],
                "work_unit_id": payload["workUnitId"], "claim_id": payload["claimId"],
                "reason": null,
            }),
        ),
        // The keeper never hands out records and never issues checks.
        "labor_object_request" => {
            let mut empty = head(None);
            let fields = empty.as_object_mut().expect("object");
            fields.remove("accepted");
            fields.remove("reason");
            reply(
                "labor_object_bundle",
                with(
                    empty,
                    json!({ "campaigns": [], "claims": [], "contributions": [], "verifications": [] }),
                ),
            )
        }
        "settlement_rescue" => reply(
            "settlement_rescue",
            with(
                head(None),
                json!({ "statuses": [], "issuedVerifications": 0 }),
            ),
        ),
        _ => None,
    })
}
