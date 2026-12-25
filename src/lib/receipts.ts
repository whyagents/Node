import type { CampaignReportSnapshot } from "@/types";

// Mirrors is_reviewed_terminal_work_unit_status in src-tauri/src/store.rs.
const SETTLED = ["accepted", "rejected", "challenged", "revision_requested"];

export function settledWorkUnitIds(snapshot: Pick<CampaignReportSnapshot, "workUnits">) {
  return new Set(
    snapshot.workUnits.filter((unit) => SETTLED.includes(unit.status)).map((unit) => unit.workUnitId),
  );
}

/**
 * The receipts worth listing. An unchecked receipt is left out when another one has already settled
 * its work unit: it can never be checked, so it isn't waiting, and the ledger's counts skip it too.
 */
export function listedReceipts(
  snapshot: Pick<CampaignReportSnapshot, "contributions" | "verifications" | "workUnits">,
) {
  const checked = new Set(snapshot.verifications.map((item) => item.targetContributionId));
  const settled = settledWorkUnitIds(snapshot);
  return snapshot.contributions.filter(
    (item) => checked.has(item.contributionId) || !settled.has(item.workUnitId),
  );
}
