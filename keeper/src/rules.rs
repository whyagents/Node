//! Rule 4: only checked work with a readable AI answer counts, and pay never
//! follows a number the worker wrote about itself.

use crate::audit_labor::NodeContribution;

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
    if !result.findings.is_empty()
        && result
            .findings
            .iter()
            .all(|finding| is_example(&finding.title))
    {
        return Some("the AI copied the example from its instructions");
    }
    None
}

/// Titles that stand in the app's own instructions, so not an answer.
fn is_example(title: &str) -> bool {
    let title = title.trim().to_ascii_lowercase();
    title.is_empty()
        || title == "vulnerability title"
        || title == "finding or security lead title"
        || title.contains("withdraw() skips fee accrual")
}
