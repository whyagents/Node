//! WHY record keeper.
//!
//! It answers the messages of the released WHY Node app, stores finished work,
//! and keeps one official count. It has no checker, no worker and no local
//! discovery, and it never offers a record to another computer.
//!
//! Four files are shared with the app, so signatures are judged exactly alike.

#[allow(dead_code)]
#[path = "../../src-tauri/src/atp.rs"]
pub mod atp;
#[allow(dead_code)]
#[path = "../../src-tauri/src/audit_labor.rs"]
pub mod audit_labor;
#[allow(dead_code)]
#[path = "../../src-tauri/src/audit_profile.rs"]
pub mod audit_profile;
#[allow(dead_code)]
#[path = "../../src-tauri/src/wallet_link.rs"]
pub mod wallet_link;
/// The one constant `audit_labor.rs` takes from the app's AI code.
mod audit_runtime {
    pub const UNVERIFIED_CLOUD_MULTIPLIER_CEILING: f64 = 3.0;
}

pub mod book;
pub mod desk;
pub mod network;
pub mod rules;
pub mod wire;
