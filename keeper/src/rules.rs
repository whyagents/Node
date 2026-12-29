//! Rule 4: only checked work with a readable AI answer counts, and pay never
//! follows a number the worker wrote about itself.

use serde::{Deserialize, Serialize};

use crate::audit_labor::{copies_the_instructions, NodeContribution};

/// Flat pay for one check of a paid result.
pub const CHECK_CREDITS: u32 = 40;

/// The seven jobs every project has, and the flat pay for each. These are the
/// app's own base amounts (100, or 135 for the three harder jobs), without the
/// model multiplier, finding and coverage bonuses, which the worker writes.
const JOBS: [(&str, u32); 7] = [
    ("01-scope-mapping", 100),
    ("02-repo-inventory", 100),
    ("03-dependency-config-review", 100),
    ("04-defi-exploit-class-pass", 135),
    ("05-finding-validation", 135),
    ("06-peer-verification", 135),
    ("07-final-report-section", 100),
];

/// Pay for a job, or `None` when the project has no such job.
pub fn job_credits(campaign_id: &str, work_unit_id: &str) -> Option<u32> {
    let job = work_unit_id.strip_prefix(campaign_id)?.strip_prefix('-')?;
    JOBS.iter()
        .find(|(name, _)| *name == job)
        .map(|(_, credits)| *credits)
}

/// Why a result has no readable AI answer; `None` means it has one.
///
/// This reads the text itself wherever it can. The flags the worker sets can
/// only make a result unpaid, never paid.
pub fn unreadable(result: &NodeContribution) -> Option<&'static str> {
    let notes = result.notes_markdown.trim();
    let abstained = result
        .coverage
        .iter()
        .any(|item| item.status == "abstained_source_absent");
    if abstained
        || notes.starts_with("# Target source absent")
        || result.runtime.operator == "CYPHES source-availability guard"
        || result.runtime.adapter == "cyphes-deterministic-fixture"
    {
        return Some("no AI answer: the AI was never asked");
    }
    let fallback = notes.contains("CYPHES parser note: model output was not valid structured JSON")
        || result.commands.iter().any(|line| {
            line.to_ascii_lowercase()
                .contains("structured parse failed")
        })
        || result.coverage.iter().any(|item| {
            item.area.eq_ignore_ascii_case("local model output")
                && item.status.eq_ignore_ascii_case("needs_review")
        })
        || result
            .cognition_proof
            .as_ref()
            .is_some_and(|proof| proof.quality.parser_fallback);
    if fallback {
        return Some("the AI answer could not be read");
    }
    if notes.is_empty() {
        return Some("the AI answer is empty");
    }
    if copies_the_instructions(notes, &result.findings) {
        return Some("the AI copied the example from its instructions");
    }
    None
}

/// What a reference computer found when it read an answer with the agreed model.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Recheck {
    /// Pieces of text the model would have written just so.
    pub same: u32,
    /// The others: where in the text, and how much likelier the model's own choice
    /// was than what is written there (the difference of the logarithms).
    pub misses: Vec<(u32, f64)>,
    /// How much likelier it was to go on where the answer ends; 0 when the model ends there too.
    pub end: f64,
}

/// A miss up to this is two words that were almost equally likely, and computers
/// round differently.
const CLOSE: f64 = 2.0;
/// Of a hundred pieces, so many may be such misses, and a few more in a short answer.
const CLOSE_PER_HUNDRED: usize = 6;
const FEW: usize = 5;

/// Whether an answer came from the agreed model.
///
/// Not one clear miss is allowed: somebody could write a text that the model then goes
/// on repeating by itself, and one piece would be enough to start it.
pub fn genuine(found: &Recheck) -> bool {
    let close = |gap: f64| (0.0..=CLOSE).contains(&gap);
    let pieces = found.same as usize + found.misses.len();
    found.misses.iter().all(|(_, gap)| close(*gap))
        && found.misses.len() <= FEW + pieces * CLOSE_PER_HUNDRED / 100
        && close(found.end)
}
