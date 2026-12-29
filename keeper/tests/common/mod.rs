#![allow(dead_code)]
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use libp2p::identity::Keypair;
use serde_json::{json, Value};
use why_keeper::{
    atp::sign_canonical, audit_labor::*, audit_profile::RepositoryTarget, wallet_link::WalletLink,
};

pub fn key(n: u8) -> Keypair {
    Keypair::ed25519_from_bytes([n; 32]).unwrap()
}

pub fn project(owner: &Keypair) -> ProtocolAuditCampaign {
    ProtocolAuditCampaign::new(
        "Example".into(),
        RepositoryTarget {
            full_name: "example/repo".into(),
            url: "https://github.com/example/repo".into(),
            commit_sha: "a".repeat(40),
        },
        "scope".into(),
        None,
        vec![],
        vec![],
        None,
        None,
        vec![],
        None,
        why_keeper::atp::agent_id(&owner.public()),
    )
    .unwrap()
}

pub const WALLET: &str = "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed";
pub const OTHER_WALLET: &str = "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359";

/// An inventory that also names an address, as the app sends it.
pub fn naming(wallet: impl serde::Serialize) -> Value {
    let mut message = inventory(&[], &[]);
    message["payload"]["wallet"] = json!(wallet);
    message
}
pub fn link(key: &Keypair, address: &str) -> WalletLink {
    WalletLink::sign(key, address).unwrap()
}

pub struct Answer {
    pub notes: &'static str,
    pub operator: &'static str,
    pub multiplier: f64,
    pub titles: Vec<&'static str>,
    pub coverage: usize,
    pub coverage_status: &'static str,
}
impl Default for Answer {
    fn default() -> Self {
        Self {
            notes: "The owner role can pause withdrawals. No path lets others do so.",
            operator: "CYPHES local model runtime",
            multiplier: 0.9,
            titles: vec![],
            coverage: 1,
            coverage_status: "completed",
        }
    }
}

pub type Work = (NodeContribution, AuditWorkUnitClaim);

pub fn work(worker: &Keypair, project: &ProtocolAuditCampaign, job: usize, answer: Answer) -> Work {
    let unit = &default_work_units(project)[job];
    let claim = signed_work_unit_claim(worker, project, unit).unwrap();
    let mut runtime = RuntimeDescriptor::deterministic_fixture();
    runtime.adapter = "ollama-local".into();
    runtime.operator = answer.operator.into();
    runtime.model_multiplier = answer.multiplier;
    let result = signed_contribution_for_work_unit(
        worker,
        project,
        unit,
        runtime,
        answer.notes.into(),
        answer
            .titles
            .iter()
            .enumerate()
            .map(|(i, title)| AuditFinding {
                id: format!("F{i}"),
                title: title.to_string(),
                severity: "high".into(),
                status: "candidate".into(),
                impact: Some("funds".into()),
                evidence: vec!["contracts/Real.sol:10".into()],
                reportable: true,
            })
            .collect(),
        vec![],
        vec![ContributionArtifact {
            path: "notes.md".into(),
            media_type: "text/markdown".into(),
            sha256: sha256_ref(b"x"),
            size_bytes: 1,
        }],
        (0..answer.coverage)
            .map(|i| CoverageItem {
                area: format!("area {i}"),
                status: answer.coverage_status.into(),
                evidence: vec!["read contracts/Real.sol".into()],
            })
            .collect(),
        vec!["read files".into()],
    )
    .unwrap();
    (result, claim)
}

pub fn check(checker: &Keypair, result: &NodeContribution, decision: &str) -> VerificationResult {
    signed_autonomous_finality_verification(
        checker,
        result,
        decision.into(),
        "R".into(),
        "r".into(),
        vec![VerificationEvidence {
            label: "l".into(),
            reference: format!("contribution:{}", result.receipt_hash),
        }],
        vec![ContributionArtifact {
            path: "v.md".into(),
            media_type: "text/markdown".into(),
            sha256: sha256_ref(b"x"),
            size_bytes: 1,
        }],
    )
    .unwrap()
}

fn hash(value: &Value) -> String {
    sha256_ref(&serde_jcs::to_vec(value).unwrap())
}

/// Change a result and sign it again: what a dishonest worker can do.
pub fn resign(
    worker: &Keypair,
    result: &NodeContribution,
    change: impl Fn(&mut NodeContribution),
) -> NodeContribution {
    let mut r = result.clone();
    change(&mut r);
    let mut body = serde_json::to_value(&r).unwrap();
    for field in [
        "contributionHash",
        "receiptHash",
        "signature",
        "structuredFindingMetadata",
    ] {
        body.as_object_mut().unwrap().remove(field);
    }
    r.contribution_hash = hash(&body);
    r.receipt_hash = hash(&json!({
        "profile": CONTRIBUTION_PROFILE, "receiptType": "NodeContributionReceipt",
        "campaignId": r.campaign_id, "workUnitId": r.work_unit_id,
        "contributionId": r.contribution_id, "workerAgentId": r.worker_agent_id,
        "contributionHash": r.contribution_hash, "artifacts": r.artifacts, "createdAt": r.created_at,
    }));
    r.signature = sign_canonical(worker, &body).unwrap();
    verify_signed_contribution(&r).expect("the test's own signature is good");
    let _ = URL_SAFE_NO_PAD.encode([0]);
    r
}

/// Give a check another id and sign it again.
pub fn rename(checker: &Keypair, check: &VerificationResult, id: &str) -> VerificationResult {
    let mut c = check.clone();
    c.verification_id = id.to_string();
    let mut body = serde_json::to_value(&c).unwrap();
    for field in ["verificationHash", "signature"] {
        body.as_object_mut().unwrap().remove(field);
    }
    c.verification_hash = hash(&body);
    c.signature = sign_canonical(checker, &body).unwrap();
    verify_signed_verification(&c).expect("the test's own signature is good");
    c
}

pub fn inventory(results: &[&NodeContribution], checks: &[&VerificationResult]) -> Value {
    json!({"kind": "labor_inventory", "payload": {
        "testnetId": why_keeper::wire::NETWORK_ID, "appVersion": "0.15.1",
        "capabilities": ["sparse_inventory_v3"], "campaigns": ["campaign_x"], "claims": [],
        "contributions": results.iter().map(|r| &r.contribution_id).collect::<Vec<_>>(),
        "verifications": checks.iter().map(|c| &c.verification_id).collect::<Vec<_>>(),
        "needsVerifier": [],
    }})
}

pub fn bundle(work: &[&Work], checks: &[&VerificationResult]) -> Value {
    json!({"kind": "labor_object_bundle", "payload": {
        "testnetId": why_keeper::wire::NETWORK_ID, "appVersion": "0.15.1",
        "capabilities": ["sparse_inventory_v3"], "campaigns": [],
        "claims": work.iter().map(|w| &w.1).collect::<Vec<_>>(),
        "contributions": work.iter().map(|w| &w.0).collect::<Vec<_>>(),
        "verifications": checks.iter().map(|c| json!({"verification": c, "allocations": []})).collect::<Vec<_>>(),
    }})
}
